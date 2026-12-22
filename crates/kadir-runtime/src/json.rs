//! Aşama 5B: KADİR JSON türü (homojen Liste/Sözlük'ten ayrı, RC+COW yönetimli).

use crate::abi::{KadirBaslik, KadirMetin, TUR_JSON};
use crate::{
    hata_kur_mesaj, kadir_nesne_release, metin_slice, metin_yeni_rust, sayac_artir, sayac_azalt,
};
use serde_json::Value;
use std::ffi::c_void;

const MAX_JSON_BOYUT: usize = 16 * 1024 * 1024;
const MAX_JSON_DERINLIK: usize = 128;

#[repr(C)]
pub struct KadirJson {
    pub baslik: KadirBaslik,
    pub deger: Value,
}

/// # Safety
/// `p` geçerli `KadirJson` işaretçisi olmalı.
pub unsafe fn json_release_ic(p: *mut KadirJson) {
    // SAFETY: `p` geçerli `Box::into_raw` işaretçisidir.
    unsafe {
        if (*p).baslik.rc > 1 {
            (*p).baslik.rc -= 1;
            return;
        }
        drop(Box::from_raw(p));
    }
    sayac_azalt();
}

/// # Safety
/// `a` ve `b` geçerli `KadirJson` işaretçileri olmalı.
pub unsafe fn json_esit(a: *const KadirJson, b: *const KadirJson) -> bool {
    // SAFETY: `a` ve `b` geçerlidir.
    unsafe { (*a).deger == (*b).deger }
}

pub fn json_yeni(deger: Value) -> *mut KadirJson {
    sayac_artir();
    Box::into_raw(Box::new(KadirJson {
        baslik: KadirBaslik {
            rc: 1,
            tur: TUR_JSON,
        },
        deger,
    }))
}

fn derinlik_kontrol(v: &Value, derinlik: usize) -> bool {
    if derinlik > MAX_JSON_DERINLIK {
        return false;
    }
    match v {
        Value::Array(arr) => arr.iter().all(|x| derinlik_kontrol(x, derinlik + 1)),
        Value::Object(map) => map.values().all(|x| derinlik_kontrol(x, derinlik + 1)),
        _ => true,
    }
}

/// # Safety
/// `metin` geçerli `KadirMetin` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_json_coz(metin: *const KadirMetin, satir: u32) -> *mut KadirJson {
    // SAFETY: `metin` geçerlidir.
    let s = unsafe { metin_slice(metin) };
    if s.len() > MAX_JSON_BOYUT {
        hata_kur_mesaj(
            satir,
            format!(
                "JSON metni çok büyük ({} bayt); en fazla {} bayt olabilir.",
                s.len(),
                MAX_JSON_BOYUT
            ),
        );
        return std::ptr::null_mut();
    }
    match serde_json::from_str::<Value>(s) {
        Ok(v) => {
            if !derinlik_kontrol(&v, 0) {
                hata_kur_mesaj(
                    satir,
                    format!("JSON iç içe derinliği {MAX_JSON_DERINLIK} sınırını aşıyor."),
                );
                return std::ptr::null_mut();
            }
            json_yeni(v)
        }
        Err(e) => {
            hata_kur_mesaj(satir, format!("Geçersiz JSON metni: {e}"));
            std::ptr::null_mut()
        }
    }
}

/// # Safety
/// `metin` geçerli `KadirMetin` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_json_gecerli_mi(metin: *const KadirMetin) -> u8 {
    // SAFETY: `metin` geçerlidir.
    let s = unsafe { metin_slice(metin) };
    if s.len() > MAX_JSON_BOYUT {
        return 0;
    }
    match serde_json::from_str::<Value>(s) {
        Ok(v) => u8::from(derinlik_kontrol(&v, 0)),
        Err(_) => 0,
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn kadir_json_bos_nesne() -> *mut KadirJson {
    json_yeni(Value::Object(serde_json::Map::new()))
}

#[unsafe(no_mangle)]
pub extern "C" fn kadir_json_bos_dizi() -> *mut KadirJson {
    json_yeni(Value::Array(Vec::new()))
}

/// # Safety
/// `j` geçerli `KadirJson` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_json_metne(j: *const KadirJson) -> *mut KadirMetin {
    // SAFETY: `j` geçerlidir.
    let v = unsafe { &(*j).deger };
    metin_yeni_rust(&v.to_string())
}

pub fn json_gorunum(v: &Value) -> String {
    match v {
        Value::Null => "yok".to_string(),
        Value::Bool(b) => if *b { "doğru" } else { "yanlış" }.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => s.clone(),
        Value::Array(_) | Value::Object(_) => v.to_string(),
    }
}

/// # Safety
/// `j` geçerli `KadirJson` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_yaz_json(j: *const KadirJson) {
    // SAFETY: `j` geçerlidir.
    let v = unsafe { &(*j).deger };
    println!("{}", json_gorunum(v));
}

/// # Safety
/// `j` geçerli `KadirJson` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_yaz_parca_json(j: *const KadirJson) {
    // SAFETY: `j` geçerlidir.
    let v = unsafe { &(*j).deger };
    print!("{}", json_gorunum(v));
}

/// # Safety
/// `j` ve `anahtar` geçerli olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_json_alan_al(
    j: *const KadirJson,
    anahtar: *const KadirMetin,
    satir: u32,
) -> *mut KadirJson {
    // SAFETY: işaretçiler geçerlidir.
    let v = unsafe { &(*j).deger };
    let k = unsafe { metin_slice(anahtar) };
    match v {
        Value::Object(map) => match map.get(k) {
            Some(val) => json_yeni(val.clone()),
            None => {
                hata_kur_mesaj(satir, format!("JSON nesnesinde `{k}` alanı bulunamadı."));
                std::ptr::null_mut()
            }
        },
        _ => {
            hata_kur_mesaj(
                satir,
                format!("`{k}` alanı okunamadı; bu JSON değeri bir nesne değil."),
            );
            std::ptr::null_mut()
        }
    }
}

/// # Safety
/// `j` geçerli `KadirJson` olmalı. 1-tabanlı dizi erişimi.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_json_dizi_al(
    j: *const KadirJson,
    idx1: i64,
    satir: u32,
) -> *mut KadirJson {
    // SAFETY: `j` geçerlidir.
    let v = unsafe { &(*j).deger };
    match v {
        Value::Array(arr) => {
            if idx1 < 1 || (idx1 as usize) > arr.len() {
                hata_kur_mesaj(
                    satir,
                    format!("JSON dizisinde {idx1}. eleman yok; uzunluk {}.", arr.len()),
                );
                return std::ptr::null_mut();
            }
            json_yeni(arr[(idx1 - 1) as usize].clone())
        }
        _ => {
            hata_kur_mesaj(
                satir,
                "Sıra ile erişim yalnızca JSON dizisinde yapılır.".to_string(),
            );
            std::ptr::null_mut()
        }
    }
}

unsafe fn cow_mut(ptr_slot: *mut *mut KadirJson) -> &'static mut Value {
    // SAFETY: `ptr_slot` geçerli yerel değişken yuvasıdır.
    let cur = unsafe { *ptr_slot };
    // SAFETY: `cur` geçerli `KadirJson` işaretçisidir.
    if unsafe { (*cur).baslik.rc } > 1 {
        let cloned = json_yeni(unsafe { (*cur).deger.clone() });
        unsafe {
            kadir_nesne_release(cur as *mut c_void);
            *ptr_slot = cloned;
            &mut (*cloned).deger
        }
    } else {
        unsafe { &mut (*cur).deger }
    }
}

/// # Safety
/// `ptr_slot`, `anahtar` ve (türe göre) `deger_bits` geçerli olmalı.
/// `tur`: 0=Tam, 1=Ondalık, 2=Mantık, 3=Metin, 4=Json, 5=Null
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_json_alan_ayarla(
    ptr_slot: *mut *mut KadirJson,
    anahtar: *const KadirMetin,
    deger_bits: u64,
    tur: u8,
    satir: u32,
) {
    // SAFETY: `ptr_slot` ve `anahtar` geçerlidir.
    let v = unsafe { cow_mut(ptr_slot) };
    let k = unsafe { metin_slice(anahtar) }.to_string();
    let val = match tur {
        0 => Value::Number((deger_bits as i64).into()),
        1 => {
            let f = f64::from_bits(deger_bits);
            match serde_json::Number::from_f64(f) {
                Some(n) => Value::Number(n),
                None => {
                    hata_kur_mesaj(satir, "Sonsuz veya NaN sayı JSON'a yazılamaz.".to_string());
                    return;
                }
            }
        }
        2 => Value::Bool(deger_bits != 0),
        3 => {
            let s = unsafe { metin_slice(deger_bits as *const KadirMetin) }.to_string();
            Value::String(s)
        }
        4 => unsafe { (*(deger_bits as *const KadirJson)).deger.clone() },
        _ => Value::Null,
    };
    match v {
        Value::Object(map) => {
            map.insert(k, val);
        }
        _ => {
            hata_kur_mesaj(
                satir,
                "Alan yalnızca JSON nesnesine yazılabilir.".to_string(),
            );
        }
    }
}

/// # Safety
/// `ptr_slot` geçerli olmalı. `tur`: 0=Tam, 1=Ondalık, 2=Mantık, 3=Metin, 4=Json, 5=Null
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_json_dizi_ekle(
    ptr_slot: *mut *mut KadirJson,
    deger_bits: u64,
    tur: u8,
    satir: u32,
) {
    // SAFETY: `ptr_slot` geçerlidir.
    let v = unsafe { cow_mut(ptr_slot) };
    let val = match tur {
        0 => Value::Number((deger_bits as i64).into()),
        1 => {
            let f = f64::from_bits(deger_bits);
            match serde_json::Number::from_f64(f) {
                Some(n) => Value::Number(n),
                None => {
                    hata_kur_mesaj(satir, "Sonsuz veya NaN sayı JSON'a eklenemez.".to_string());
                    return;
                }
            }
        }
        2 => Value::Bool(deger_bits != 0),
        3 => {
            let s = unsafe { metin_slice(deger_bits as *const KadirMetin) }.to_string();
            Value::String(s)
        }
        4 => unsafe { (*(deger_bits as *const KadirJson)).deger.clone() },
        _ => Value::Null,
    };
    match v {
        Value::Array(arr) => arr.push(val),
        _ => {
            hata_kur_mesaj(
                satir,
                "Eleman yalnızca JSON dizisine eklenebilir.".to_string(),
            );
        }
    }
}

/// # Safety
/// `ptr_slot` ve `anahtar` geçerli olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_json_alan_cikar(
    ptr_slot: *mut *mut KadirJson,
    anahtar: *const KadirMetin,
    satir: u32,
) {
    // SAFETY: `ptr_slot` ve `anahtar` geçerlidir.
    let v = unsafe { cow_mut(ptr_slot) };
    let k = unsafe { metin_slice(anahtar) };
    match v {
        Value::Object(map) => {
            if map.remove(k).is_none() {
                hata_kur_mesaj(satir, format!("JSON nesnesinde `{k}` alanı bulunamadı."));
            }
        }
        _ => {
            hata_kur_mesaj(
                satir,
                "Alan yalnızca JSON nesnesinden çıkarılabilir.".to_string(),
            );
        }
    }
}

/// # Safety
/// `j` geçerli `KadirJson` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_json_uzunluk(j: *const KadirJson) -> i64 {
    // SAFETY: `j` geçerlidir.
    let v = unsafe { &(*j).deger };
    match v {
        Value::Array(a) => a.len() as i64,
        Value::Object(m) => m.len() as i64,
        _ => 0,
    }
}

/// # Safety
/// `j` ve `anahtar` geçerli olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_json_var_mi(j: *const KadirJson, anahtar: *const KadirMetin) -> u8 {
    // SAFETY: `j` ve `anahtar` geçerlidir.
    let v = unsafe { &(*j).deger };
    let k = unsafe { metin_slice(anahtar) };
    match v {
        Value::Object(m) => u8::from(m.contains_key(k)),
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_coz_cow_ve_sizinti_yok() {
        let _g = crate::rc_cow_tests::TEST_LOCK.lock().unwrap();
        let raw = metin_yeni_rust(r#"{"isim":"Kadir","yaş":25,"notlar":[1,2]}"#);
        unsafe {
            let mut j1 = kadir_json_coz(raw, 1);
            assert!(!j1.is_null());
            let j2 = j1;
            crate::kadir_nesne_retain(j2 as *mut c_void);

            let key = metin_yeni_rust("isim");
            let v_isim = kadir_json_alan_al(j1, key, 1);
            assert_eq!(json_gorunum(&(*v_isim).deger), "Kadir");

            let yeni_isim = metin_yeni_rust("Ali");
            kadir_json_alan_ayarla(&mut j1, key, yeni_isim as u64, 3, 1);
            let v1 = kadir_json_alan_al(j1, key, 1);
            let v2 = kadir_json_alan_al(j2, key, 1);
            assert_eq!(json_gorunum(&(*v1).deger), "Ali");
            assert_eq!(json_gorunum(&(*v2).deger), "Kadir");

            kadir_nesne_release(v1 as *mut c_void);
            kadir_nesne_release(v2 as *mut c_void);
            kadir_nesne_release(v_isim as *mut c_void);
            kadir_nesne_release(yeni_isim as *mut c_void);
            kadir_nesne_release(key as *mut c_void);
            kadir_nesne_release(j1 as *mut c_void);
            kadir_nesne_release(j2 as *mut c_void);
            kadir_nesne_release(raw as *mut c_void);
        }
        assert_eq!(crate::kadir_canli_nesne_sayisi(), 0);
    }
}
