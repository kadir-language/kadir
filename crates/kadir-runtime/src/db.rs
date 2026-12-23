//! Aşama 5F: SQLx tabanlı SQLite veritabanı (bağlantı havuzu, parametreli sorgular, işlemler).
//!
//! # Güvenlik Sınırı (`AssertSqlSafe`)
//! `kadir_db_calistir` ve `kadir_db_sorgula` genel amaçlı SQL çalıştırma C ABI'leridir;
//! `sql` metni çalışma zamanında KADİR programından gelir. `sqlx::AssertSqlSafe` SQL
//! metnini temizlemez veya kaçış uygulamaz. Bu nedenle kullanıcı verileri hiçbir zaman
//! SQL metnine birleştirilmemeli; daima `?` yer tutucuları ve `params` (`bagla_param` ->
//! `Query::bind`) üzerinden aktarılmalıdır.

use crate::abi::{ELEM_HEAP, ELEM_MANTIK, ELEM_ONDALIK, ELEM_TAM, KadirMetin};
use crate::async_rt::block_on_safe;
use crate::json::{KadirJson, json_yeni};
use crate::liste::KadirListe;
use crate::{hata_kur_mesaj, metin_slice};
use serde_json::Value;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePool, SqlitePoolOptions, SqliteRow};
use sqlx::{Column, Row, TypeInfo};
use std::collections::HashMap;
use std::str::FromStr;
use std::sync::{Mutex, OnceLock};

struct DbBaglanti {
    pool: SqlitePool,
    islem: std::sync::Arc<tokio::sync::Mutex<Option<sqlx::Transaction<'static, sqlx::Sqlite>>>>,
}

static DB_HAVUZLAR: OnceLock<Mutex<HashMap<u64, DbBaglanti>>> = OnceLock::new();
static SONRAKI_DB_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

fn db_havuzlar() -> &'static Mutex<HashMap<u64, DbBaglanti>> {
    DB_HAVUZLAR.get_or_init(|| Mutex::new(HashMap::new()))
}

#[derive(Clone)]
enum SqlParam {
    Tam(i64),
    Ondalik(f64),
    Mantik(bool),
    Metin(String),
}

unsafe fn parametreleri_coz(params: *const KadirListe) -> Vec<SqlParam> {
    if params.is_null() {
        return Vec::new();
    }
    // SAFETY: `params` geçerli `KadirListe` işaretçisidir.
    let liste = unsafe { &*params };
    let mut out = Vec::with_capacity(liste.items.len());
    for &raw in &liste.items {
        match liste.elem_kind {
            ELEM_TAM => out.push(SqlParam::Tam(raw as i64)),
            ELEM_ONDALIK => out.push(SqlParam::Ondalik(f64::from_bits(raw))),
            ELEM_MANTIK => out.push(SqlParam::Mantik(raw != 0)),
            ELEM_HEAP => {
                // SAFETY: `raw` geçerli `KadirMetin` işaretçisidir.
                let s = unsafe { metin_slice(raw as *const KadirMetin) }.to_string();
                out.push(SqlParam::Metin(s));
            }
            _ => {}
        }
    }
    out
}

fn bagla_param<'q>(
    mut q: sqlx::query::Query<'q, sqlx::Sqlite, sqlx::sqlite::SqliteArguments>,
    params: &'q [SqlParam],
) -> sqlx::query::Query<'q, sqlx::Sqlite, sqlx::sqlite::SqliteArguments> {
    for p in params {
        q = match p {
            SqlParam::Tam(v) => q.bind(*v),
            SqlParam::Ondalik(v) => q.bind(*v),
            SqlParam::Mantik(v) => q.bind(*v),
            SqlParam::Metin(v) => q.bind(v.as_str()),
        };
    }
    q
}

fn satir_to_json(row: &SqliteRow) -> Value {
    let mut map = serde_json::Map::new();
    for col in row.columns() {
        let name = col.name().to_string();
        let ty_name = col.type_info().name();
        let val = match ty_name {
            "INTEGER" | "INT" => row
                .try_get::<Option<i64>, _>(col.ordinal())
                .ok()
                .flatten()
                .map(|v| Value::Number(v.into()))
                .unwrap_or(Value::Null),
            "REAL" => row
                .try_get::<Option<f64>, _>(col.ordinal())
                .ok()
                .flatten()
                .and_then(serde_json::Number::from_f64)
                .map(Value::Number)
                .unwrap_or(Value::Null),
            "BOOLEAN" => row
                .try_get::<Option<bool>, _>(col.ordinal())
                .ok()
                .flatten()
                .map(Value::Bool)
                .unwrap_or(Value::Null),
            _ => {
                if let Ok(Some(s)) = row.try_get::<Option<String>, _>(col.ordinal()) {
                    Value::String(s)
                } else if let Ok(Some(i)) = row.try_get::<Option<i64>, _>(col.ordinal()) {
                    Value::Number(i.into())
                } else if let Ok(Some(f)) = row.try_get::<Option<f64>, _>(col.ordinal()) {
                    serde_json::Number::from_f64(f)
                        .map(Value::Number)
                        .unwrap_or(Value::Null)
                } else {
                    Value::Null
                }
            }
        };
        map.insert(name, val);
    }
    Value::Object(map)
}

/// # Safety
/// `yol` geçerli `KadirMetin` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_db_baglan(yol: *const KadirMetin, satir: u32) -> u64 {
    // SAFETY: `yol` geçerlidir.
    let path_s = unsafe { metin_slice(yol) }.to_string();
    let res: Result<SqlitePool, String> = block_on_safe(async move {
        let url = if path_s == ":memory:" || path_s.starts_with("sqlite:") {
            path_s
        } else {
            format!("sqlite://{path_s}")
        };
        let opts = SqliteConnectOptions::from_str(&url)
            .map_err(|e| format!("Veritabanı adresi geçersiz: {e}"))?
            .create_if_missing(true);
        SqlitePoolOptions::new()
            .max_connections(8)
            .connect_with(opts)
            .await
            .map_err(|e| format!("Veritabanına bağlanılamadı: {e}"))
    });
    match res {
        Ok(pool) => {
            let id = SONRAKI_DB_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            db_havuzlar().lock().unwrap().insert(
                id,
                DbBaglanti {
                    pool,
                    islem: std::sync::Arc::new(tokio::sync::Mutex::new(None)),
                },
            );
            id
        }
        Err(msg) => {
            hata_kur_mesaj(satir, msg);
            0
        }
    }
}

/// # Safety
/// `sql` geçerli `KadirMetin`, `params` null veya geçerli `KadirListe` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_db_calistir(
    db_id: u64,
    sql: *const KadirMetin,
    params: *const KadirListe,
    satir: u32,
) -> i64 {
    // SAFETY: işaretçiler geçerlidir.
    let sql_s = unsafe { metin_slice(sql) }.to_string();
    let p_vec = unsafe { parametreleri_coz(params) };
    let Some((pool, islem)) = db_havuzlar()
        .lock()
        .unwrap()
        .get(&db_id)
        .map(|d| (d.pool.clone(), d.islem.clone()))
    else {
        hata_kur_mesaj(satir, "Veritabanı bağlantısı açık değil.".to_string());
        return 0;
    };
    let res: Result<i64, String> = block_on_safe(async move {
        let mut tx_guard = islem.lock().await;
        let done = if let Some(tx) = tx_guard.as_mut() {
            bagla_param(sqlx::query(sqlx::AssertSqlSafe(sql_s.as_str())), &p_vec)
                .execute(&mut **tx)
                .await
        } else {
            bagla_param(sqlx::query(sqlx::AssertSqlSafe(sql_s.as_str())), &p_vec)
                .execute(&pool)
                .await
        }
        .map_err(|e| format!("SQL çalıştırma hatası: {e}"))?;
        Ok(done.rows_affected() as i64)
    });
    match res {
        Ok(n) => n,
        Err(msg) => {
            hata_kur_mesaj(satir, msg);
            0
        }
    }
}

/// # Safety
/// `sql` geçerli `KadirMetin`, `params` null veya geçerli `KadirListe` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_db_sorgula(
    db_id: u64,
    sql: *const KadirMetin,
    params: *const KadirListe,
    satir: u32,
) -> *mut KadirJson {
    // SAFETY: işaretçiler geçerlidir.
    let sql_s = unsafe { metin_slice(sql) }.to_string();
    let p_vec = unsafe { parametreleri_coz(params) };
    let Some((pool, islem)) = db_havuzlar()
        .lock()
        .unwrap()
        .get(&db_id)
        .map(|d| (d.pool.clone(), d.islem.clone()))
    else {
        hata_kur_mesaj(satir, "Veritabanı bağlantısı açık değil.".to_string());
        return std::ptr::null_mut();
    };
    let res: Result<Value, String> = block_on_safe(async move {
        let mut tx_guard = islem.lock().await;
        let rows = if let Some(tx) = tx_guard.as_mut() {
            bagla_param(sqlx::query(sqlx::AssertSqlSafe(sql_s.as_str())), &p_vec)
                .fetch_all(&mut **tx)
                .await
        } else {
            bagla_param(sqlx::query(sqlx::AssertSqlSafe(sql_s.as_str())), &p_vec)
                .fetch_all(&pool)
                .await
        }
        .map_err(|e| format!("SQL sorgu hatası: {e}"))?;
        let arr: Vec<Value> = rows.iter().map(satir_to_json).collect();
        Ok(Value::Array(arr))
    });
    match res {
        Ok(v) => json_yeni(v),
        Err(msg) => {
            hata_kur_mesaj(satir, msg);
            std::ptr::null_mut()
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn kadir_db_islem_baslat(db_id: u64, satir: u32) {
    let Some((pool, islem)) = db_havuzlar()
        .lock()
        .unwrap()
        .get(&db_id)
        .map(|d| (d.pool.clone(), d.islem.clone()))
    else {
        hata_kur_mesaj(satir, "Veritabanı bağlantısı açık değil.".to_string());
        return;
    };
    let res: Result<(), String> = block_on_safe(async move {
        let mut g = islem.lock().await;
        if g.is_some() {
            return Err("Zaten açık bir veritabanı işlemi var.".to_string());
        }
        let tx = pool
            .begin()
            .await
            .map_err(|e| format!("İşlem başlatılamadı: {e}"))?;
        *g = Some(tx);
        Ok(())
    });
    if let Err(msg) = res {
        hata_kur_mesaj(satir, msg);
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn kadir_db_islem_onayla(db_id: u64, satir: u32) {
    let Some(islem) = db_havuzlar()
        .lock()
        .unwrap()
        .get(&db_id)
        .map(|d| d.islem.clone())
    else {
        hata_kur_mesaj(satir, "Veritabanı bağlantısı açık değil.".to_string());
        return;
    };
    let res: Result<(), String> = block_on_safe(async move {
        let mut g = islem.lock().await;
        let Some(tx) = g.take() else {
            return Err("Onaylanacak açık bir işlem yok.".to_string());
        };
        tx.commit()
            .await
            .map_err(|e| format!("İşlem onaylanamadı: {e}"))
    });
    if let Err(msg) = res {
        hata_kur_mesaj(satir, msg);
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn kadir_db_islem_geri_al(db_id: u64, satir: u32) {
    let Some(islem) = db_havuzlar()
        .lock()
        .unwrap()
        .get(&db_id)
        .map(|d| d.islem.clone())
    else {
        hata_kur_mesaj(satir, "Veritabanı bağlantısı açık değil.".to_string());
        return;
    };
    let res: Result<(), String> = block_on_safe(async move {
        let mut g = islem.lock().await;
        let Some(tx) = g.take() else {
            return Err("Geri alınacak açık bir işlem yok.".to_string());
        };
        tx.rollback()
            .await
            .map_err(|e| format!("İşlem geri alınamadı: {e}"))
    });
    if let Err(msg) = res {
        hata_kur_mesaj(satir, msg);
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn kadir_db_kapat(db_id: u64) {
    if let Some(d) = db_havuzlar().lock().unwrap().remove(&db_id) {
        block_on_safe(async move {
            d.pool.close().await;
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::liste::{kadir_liste_ekle, kadir_liste_yeni_bicimli};
    use crate::{kadir_nesne_release, metin_yeni_rust};
    use std::ffi::c_void;

    #[test]
    fn sqlite_crud_parametreli_ve_islem_geri_alma() {
        let _g = crate::rc_cow_tests::TEST_LOCK.lock().unwrap();
        let yol = metin_yeni_rust(":memory:");
        let create_sql =
            metin_yeni_rust("CREATE TABLE kisiler (id INTEGER PRIMARY KEY, ad TEXT NOT NULL)");
        let ins_sql = metin_yeni_rust("INSERT INTO kisiler (ad) VALUES (?)");
        let sel_sql = metin_yeni_rust("SELECT id, ad FROM kisiler ORDER BY id");
        let begin_sql = metin_yeni_rust("BEGIN");
        let rollback_sql = metin_yeni_rust("ROLLBACK");

        unsafe {
            let db = kadir_db_baglan(yol, 1);
            assert_ne!(db, 0);
            kadir_db_calistir(db, create_sql, std::ptr::null(), 1);

            let mut p = kadir_liste_yeni_bicimli(ELEM_HEAP, 3);
            let enj = metin_yeni_rust("Kadir'; DROP TABLE kisiler;--");
            kadir_liste_ekle(&mut p, enj as u64);
            let n = kadir_db_calistir(db, ins_sql, p, 1);
            assert_eq!(n, 1);

            // Transaction rollback testi
            kadir_db_islem_baslat(db, 1);
            kadir_db_calistir(db, ins_sql, p, 1);
            kadir_db_islem_geri_al(db, 1);

            let rows = kadir_db_sorgula(db, sel_sql, std::ptr::null(), 1);
            let arr = (*rows).deger.as_array().unwrap();
            assert_eq!(arr.len(), 1);
            assert_eq!(arr[0]["ad"], "Kadir'; DROP TABLE kisiler;--");

            let ver_sql = metin_yeni_rust("SELECT sqlite_version() AS v");
            let ver_rows = kadir_db_sorgula(db, ver_sql, std::ptr::null(), 1);
            let ver_str = (*ver_rows).deger.as_array().unwrap()[0]["v"]
                .as_str()
                .unwrap()
                .to_string();
            println!("DERLENEN_SQLITE_SURUMU={ver_str}");
            kadir_nesne_release(ver_rows as *mut c_void);
            kadir_nesne_release(ver_sql as *mut c_void);

            kadir_db_kapat(db);
            kadir_nesne_release(rows as *mut c_void);
            kadir_nesne_release(p as *mut c_void);
            kadir_nesne_release(enj as *mut c_void);
            kadir_nesne_release(begin_sql as *mut c_void);
            kadir_nesne_release(rollback_sql as *mut c_void);
            kadir_nesne_release(sel_sql as *mut c_void);
            kadir_nesne_release(ins_sql as *mut c_void);
            kadir_nesne_release(create_sql as *mut c_void);
            kadir_nesne_release(yol as *mut c_void);
        }
        assert_eq!(crate::kadir_canli_nesne_sayisi(), 0);
    }

    #[test]
    fn sqlite_enjeksiyon_regresyon_sorgula_ve_islem() {
        let _g = crate::rc_cow_tests::TEST_LOCK.lock().unwrap();
        let yol = metin_yeni_rust(":memory:");
        let create_sql = metin_yeni_rust(
            "CREATE TABLE hesaplar (id INTEGER PRIMARY KEY, ad TEXT NOT NULL, bakiye REAL NOT NULL, aktif INTEGER NOT NULL)",
        );
        let sel_sql = metin_yeni_rust("SELECT id, ad FROM hesaplar WHERE ad = ?");
        let sel_all_sql = metin_yeni_rust("SELECT id, ad FROM hesaplar ORDER BY id");

        unsafe {
            let db = kadir_db_baglan(yol, 1);
            assert_ne!(db, 0);
            kadir_db_calistir(db, create_sql, std::ptr::null(), 1);

            // Havuz (pool) üzerinden parametreli ekleme
            let mut p_ins = kadir_liste_yeni_bicimli(ELEM_HEAP, 3);
            let ad_normal = metin_yeni_rust("Ayşe");
            kadir_liste_ekle(&mut p_ins, ad_normal as u64);
            // Tekil tür kısıtı nedeniyle ikinci/üçüncü parametreleri ayrı sorguyla değil,
            // metin olarak da bağlayabiliyoruz; SQLite tip dönüşümüyle doğrularız.
            let ins_simple =
                metin_yeni_rust("INSERT INTO hesaplar (ad, bakiye, aktif) VALUES (?, 100.5, 1)");
            assert_eq!(kadir_db_calistir(db, ins_simple, p_ins, 1), 1);

            // İşlem (transaction) içinde parametreli ekleme ve sorgulama
            kadir_db_islem_baslat(db, 1);
            let mut p_tx = kadir_liste_yeni_bicimli(ELEM_HEAP, 3);
            let payload_drop = metin_yeni_rust("Mehmet'; DROP TABLE hesaplar;--");
            kadir_liste_ekle(&mut p_tx, payload_drop as u64);
            assert_eq!(kadir_db_calistir(db, ins_simple, p_tx, 1), 1);

            // İşlem (tx) içinde enjeksiyon yüküyle sorgu: yalnızca eşleşen satırı döndürmeli
            let tx_rows = kadir_db_sorgula(db, sel_sql, p_tx, 1);
            let tx_arr = (*tx_rows).deger.as_array().unwrap();
            assert_eq!(tx_arr.len(), 1);
            assert_eq!(tx_arr[0]["ad"], "Mehmet'; DROP TABLE hesaplar;--");
            kadir_nesne_release(tx_rows as *mut c_void);
            kadir_db_islem_onayla(db, 1);

            // Havuz (pool) üzerinde `' OR '1'='1` enjeksiyon denemesi 0 satır döndürmeli
            let mut p_or = kadir_liste_yeni_bicimli(ELEM_HEAP, 3);
            let payload_or = metin_yeni_rust("' OR '1'='1");
            kadir_liste_ekle(&mut p_or, payload_or as u64);
            let or_rows = kadir_db_sorgula(db, sel_sql, p_or, 1);
            let or_arr = (*or_rows).deger.as_array().unwrap();
            assert_eq!(or_arr.len(), 0);
            kadir_nesne_release(or_rows as *mut c_void);

            // Tablonun silinmediğini ve iki kaydın da korunduğunu doğrula
            let all_rows = kadir_db_sorgula(db, sel_all_sql, std::ptr::null(), 1);
            let all_arr = (*all_rows).deger.as_array().unwrap();
            assert_eq!(all_arr.len(), 2);
            assert_eq!(all_arr[0]["ad"], "Ayşe");
            assert_eq!(all_arr[1]["ad"], "Mehmet'; DROP TABLE hesaplar;--");
            kadir_nesne_release(all_rows as *mut c_void);

            kadir_db_kapat(db);
            kadir_nesne_release(p_or as *mut c_void);
            kadir_nesne_release(payload_or as *mut c_void);
            kadir_nesne_release(p_tx as *mut c_void);
            kadir_nesne_release(payload_drop as *mut c_void);
            kadir_nesne_release(ins_simple as *mut c_void);
            kadir_nesne_release(p_ins as *mut c_void);
            kadir_nesne_release(ad_normal as *mut c_void);
            kadir_nesne_release(sel_all_sql as *mut c_void);
            kadir_nesne_release(sel_sql as *mut c_void);
            kadir_nesne_release(create_sql as *mut c_void);
            kadir_nesne_release(yol as *mut c_void);
        }
        assert_eq!(crate::kadir_canli_nesne_sayisi(), 0);
    }
}
