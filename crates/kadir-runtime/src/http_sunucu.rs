//! Aşama 5D: Axum + Hyper tabanlı HTTP sunucusu (kontrollü kapanma, gövde/zaman/eşzamanlılık sınırı).

use crate::abi::KadirMetin;
use crate::async_rt::{block_on_safe, runtime};
use crate::{hata_kur_mesaj, hata_temizle_ve_derinlik_sifirla, metin_slice, metin_yeni_rust};
use axum::Router;
use axum::body::Bytes;
use axum::extract::DefaultBodyLimit;
use axum::http::{HeaderMap, Method, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use tokio::sync::{Semaphore, watch};

const MAX_ISTEK_GOVDE: usize = 4 * 1024 * 1024;
const MAX_ESZAMANLI_ISTEK: usize = 1024;
const ISTEK_ZAMAN_ASIMI_SN: u64 = 30;

pub type RotaIsleyiciFn = extern "C" fn(*mut KadirHttpIstek);

#[repr(C)]
pub struct KadirHttpIstek {
    pub yontem: String,
    pub yol: String,
    pub govde: String,
    pub basliklar: HashMap<String, String>,
    pub yanit_durum: u16,
    pub yanit_govde: String,
    pub yanit_icerik_turu: String,
}

struct RotaKaydi {
    yontem: Method,
    yol: String,
    isleyici: RotaIsleyiciFn,
}

struct SunucuYapisi {
    rotalar: Vec<RotaKaydi>,
    durdur_tx: Option<watch::Sender<bool>>,
    gorev: Option<tokio::task::JoinHandle<()>>,
    baglanan_port: u16,
}

static SUNUCULAR: OnceLock<Mutex<HashMap<u64, SunucuYapisi>>> = OnceLock::new();
static SONRAKI_SUNUCU_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

fn sunucular() -> &'static Mutex<HashMap<u64, SunucuYapisi>> {
    SUNUCULAR.get_or_init(|| Mutex::new(HashMap::new()))
}

#[unsafe(no_mangle)]
pub extern "C" fn kadir_sunucu_yeni() -> u64 {
    let id = SONRAKI_SUNUCU_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    sunucular().lock().unwrap().insert(
        id,
        SunucuYapisi {
            rotalar: Vec::new(),
            durdur_tx: None,
            gorev: None,
            baglanan_port: 0,
        },
    );
    id
}

/// # Safety
/// `yontem` ve `yol` geçerli `KadirMetin` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_sunucu_rota_ekle(
    sunucu_id: u64,
    yontem: *const KadirMetin,
    yol: *const KadirMetin,
    isleyici: RotaIsleyiciFn,
) {
    // SAFETY: işaretçiler geçerlidir.
    let m_s = unsafe { metin_slice(yontem) };
    let y_s = unsafe { metin_slice(yol) }.to_string();
    let method = Method::from_bytes(m_s.as_bytes()).unwrap_or(Method::GET);
    if let Some(s) = sunucular().lock().unwrap().get_mut(&sunucu_id) {
        s.rotalar.push(RotaKaydi {
            yontem: method,
            yol: y_s,
            isleyici,
        });
    }
}

/// # Safety
/// `istek` geçerli `KadirHttpIstek` ve `govde` geçerli `KadirMetin` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_istek_yanit_gonder(
    istek: *mut KadirHttpIstek,
    durum: i64,
    govde: *const KadirMetin,
    icerik_turu: *const KadirMetin,
) {
    // SAFETY: işaretçiler geçerlidir.
    let req = unsafe { &mut *istek };
    req.yanit_durum = u16::try_from(durum).unwrap_or(200);
    req.yanit_govde = unsafe { metin_slice(govde) }.to_string();
    req.yanit_icerik_turu = if icerik_turu.is_null() {
        "text/plain; charset=utf-8".to_string()
    } else {
        unsafe { metin_slice(icerik_turu) }.to_string()
    };
}

/// # Safety
/// `istek` geçerli `KadirHttpIstek` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_istek_govde(istek: *const KadirHttpIstek) -> *mut KadirMetin {
    // SAFETY: `istek` geçerlidir.
    metin_yeni_rust(unsafe { &(*istek).govde })
}

/// # Safety
/// `istek` geçerli `KadirHttpIstek` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_istek_yol(istek: *const KadirHttpIstek) -> *mut KadirMetin {
    // SAFETY: `istek` geçerlidir.
    metin_yeni_rust(unsafe { &(*istek).yol })
}

async fn istek_yonlendir(
    rotalar: Arc<Vec<(Method, String, RotaIsleyiciFn)>>,
    sema: Arc<Semaphore>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let Ok(_permit) = sema.try_acquire() else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            "Sunucu yoğun; lütfen tekrar deneyin.",
        )
            .into_response();
    };
    let path = uri.path().to_string();
    let Some(handler) = rotalar
        .iter()
        .find(|(m, p, _)| *m == method && *p == path)
        .map(|(_, _, h)| *h)
    else {
        return (StatusCode::NOT_FOUND, "Sayfa bulunamadı.").into_response();
    };

    let mut hdr_map = HashMap::new();
    for (k, v) in &headers {
        if let Ok(vs) = v.to_str() {
            hdr_map.insert(k.as_str().to_ascii_lowercase(), vs.to_string());
        }
    }
    let body_str = match String::from_utf8(body.to_vec()) {
        Ok(s) => s,
        Err(_) => {
            return (
                StatusCode::BAD_REQUEST,
                "İstek gövdesi geçerli UTF-8 değil.",
            )
                .into_response();
        }
    };

    let fut = tokio::task::spawn_blocking(move || {
        hata_temizle_ve_derinlik_sifirla();
        let mut req = Box::new(KadirHttpIstek {
            yontem: method.as_str().to_string(),
            yol: path,
            govde: body_str,
            basliklar: hdr_map,
            yanit_durum: 200,
            yanit_govde: String::new(),
            yanit_icerik_turu: "text/plain; charset=utf-8".to_string(),
        });
        handler(&mut *req);
        let err = crate::hata_al_rust();
        (req.yanit_durum, req.yanit_icerik_turu, req.yanit_govde, err)
    });

    match tokio::time::timeout(Duration::from_secs(ISTEK_ZAMAN_ASIMI_SN), fut).await {
        Ok(Ok((durum, ct, yanit_g, None))) => {
            let status = StatusCode::from_u16(durum).unwrap_or(StatusCode::OK);
            (status, [(axum::http::header::CONTENT_TYPE, ct)], yanit_g).into_response()
        }
        Ok(Ok((_, _, _, Some(hata_msg)))) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Sunucu hatası: {hata_msg}"),
        )
            .into_response(),
        Ok(Err(_)) => (StatusCode::INTERNAL_SERVER_ERROR, "İstek işleyici hatası.").into_response(),
        Err(_) => (StatusCode::REQUEST_TIMEOUT, "İstek zaman aşımına uğradı.").into_response(),
    }
}

/// Sunucuyu arka planda başlatır ve bağlanan gerçek portu döndürür (`port == 0` desteklenir).
#[unsafe(no_mangle)]
pub extern "C" fn kadir_sunucu_baslat_arka_plan(sunucu_id: u64, port: i64, satir: u32) -> i64 {
    let mut map = sunucular().lock().unwrap();
    let Some(s) = map.get_mut(&sunucu_id) else {
        hata_kur_mesaj(satir, "Geçersiz web sunucusu tutamacı.".to_string());
        return 0;
    };
    let rotalar: Arc<Vec<(Method, String, RotaIsleyiciFn)>> = Arc::new(
        s.rotalar
            .iter()
            .map(|r| (r.yontem.clone(), r.yol.clone(), r.isleyici))
            .collect(),
    );
    let sema = Arc::new(Semaphore::new(MAX_ESZAMANLI_ISTEK));
    let (tx, mut rx) = watch::channel(false);

    let bind_res: Result<(tokio::net::TcpListener, u16), String> = block_on_safe(async move {
        let addr = format!("127.0.0.1:{port}");
        let listener = tokio::net::TcpListener::bind(&addr)
            .await
            .map_err(|e| format!("`{addr}` adresinde sunucu başlatılamadı: {e}"))?;
        let bound_port = listener.local_addr().map(|a| a.port()).unwrap_or(0);
        Ok((listener, bound_port))
    });

    let (listener, bound_port) = match bind_res {
        Ok(x) => x,
        Err(msg) => {
            hata_kur_mesaj(satir, msg);
            return 0;
        }
    };

    let app = Router::new()
        .fallback(
            move |method: Method, uri: Uri, headers: HeaderMap, body: Bytes| {
                let r = Arc::clone(&rotalar);
                let sm = Arc::clone(&sema);
                istek_yonlendir(r, sm, method, uri, headers, body)
            },
        )
        .layer(DefaultBodyLimit::max(MAX_ISTEK_GOVDE));

    let handle = runtime().spawn(async move {
        let _ = axum::serve(listener, app)
            .with_graceful_shutdown(async move {
                while !*rx.borrow() {
                    if rx.changed().await.is_err() {
                        break;
                    }
                }
            })
            .await;
    });

    s.durdur_tx = Some(tx);
    s.gorev = Some(handle);
    s.baglanan_port = bound_port;
    i64::from(bound_port)
}

/// Sunucuyu kontrollü biçimde durdurur ve bekler (graceful shutdown).
#[unsafe(no_mangle)]
pub extern "C" fn kadir_sunucu_durdur(sunucu_id: u64) {
    let entry = sunucular().lock().unwrap().remove(&sunucu_id);
    if let Some(mut s) = entry {
        if let Some(tx) = s.durdur_tx.take() {
            let _ = tx.send(true);
        }
        if let Some(h) = s.gorev.take() {
            block_on_safe(async move {
                let _ = h.await;
            });
        }
    }
}

/// Sunucuyu başlatır ve kapatılana kadar bloklar (Ctrl+C ile kontrollü kapanma).
#[unsafe(no_mangle)]
pub extern "C" fn kadir_sunucu_baslat_ve_bekle(sunucu_id: u64, port: i64, satir: u32) {
    let bound = kadir_sunucu_baslat_arka_plan(sunucu_id, port, satir);
    if bound == 0 {
        return;
    }
    block_on_safe(async {
        let _ = tokio::signal::ctrl_c().await;
    });
    kadir_sunucu_durdur(sunucu_id);
}
