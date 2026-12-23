//! Aşama 5C: Reqwest tabanlı HTTPS/HTTP istemcisi (TLS doğrulama varsayılan açık).

use crate::abi::{KadirBaslik, KadirMetin, TUR_HTTP_CEVAP};
use crate::async_rt::block_on_safe;
use crate::{hata_kur_mesaj, metin_slice, metin_yeni_rust, sayac_artir, sayac_azalt};
use reqwest::Method;
use std::collections::HashMap;
use std::sync::OnceLock;
use std::time::Duration;

const MAX_HTTP_GOVDE: usize = 16 * 1024 * 1024;
const HTTP_ZAMAN_ASIMI_SN: u64 = 30;

static HTTP_ISTEMCI: OnceLock<reqwest::Client> = OnceLock::new();

fn istemci() -> &'static reqwest::Client {
    HTTP_ISTEMCI.get_or_init(|| {
        reqwest::Client::builder()
            .timeout(Duration::from_secs(HTTP_ZAMAN_ASIMI_SN))
            .redirect(reqwest::redirect::Policy::limited(10))
            .build()
            .expect("HTTP istemcisi oluşturulamadı")
    })
}

#[repr(C)]
pub struct KadirHttpCevap {
    pub baslik: KadirBaslik,
    pub durum: i64,
    pub icerik: String,
    pub basliklar: HashMap<String, String>,
}

/// # Safety
/// `p` geçerli `KadirHttpCevap` işaretçisi olmalı.
pub unsafe fn http_cevap_release_ic(p: *mut KadirHttpCevap) {
    // SAFETY: `p` geçerlidir.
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
/// `yontem` ve `url` geçerli `KadirMetin` olmalı; `govde` ve `icerik_turu` null olabilir.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_http_istek(
    yontem: *const KadirMetin,
    url: *const KadirMetin,
    govde: *const KadirMetin,
    icerik_turu: *const KadirMetin,
    satir: u32,
) -> *mut KadirHttpCevap {
    // SAFETY: işaretçiler geçerlidir.
    let m_str = unsafe { metin_slice(yontem) };
    let u_str = unsafe { metin_slice(url) }.to_string();
    let body_opt = if govde.is_null() {
        None
    } else {
        Some(unsafe { metin_slice(govde) }.to_string())
    };
    let ct_opt = if icerik_turu.is_null() {
        None
    } else {
        Some(unsafe { metin_slice(icerik_turu) }.to_string())
    };

    let Ok(method) = Method::from_bytes(m_str.as_bytes()) else {
        hata_kur_mesaj(satir, format!("Geçersiz HTTP yöntemi: `{m_str}`."));
        return std::ptr::null_mut();
    };

    let res: Result<(i64, String, HashMap<String, String>), String> = block_on_safe(async move {
        let mut req = istemci().request(method, &u_str);
        if let Some(ct) = ct_opt {
            req = req.header(reqwest::header::CONTENT_TYPE, ct);
        }
        if let Some(b) = body_opt {
            req = req.body(b);
        }
        let resp = req
            .send()
            .await
            .map_err(|e| format!("HTTP isteği başarısız oldu: {e}"))?;
        let durum = i64::from(resp.status().as_u16());
        let mut basliklar = HashMap::new();
        for (k, v) in resp.headers() {
            if let Ok(vs) = v.to_str() {
                basliklar.insert(k.as_str().to_ascii_lowercase(), vs.to_string());
            }
        }
        if let Some(len) = resp.content_length()
            && len as usize > MAX_HTTP_GOVDE
        {
            return Err(format!(
                "HTTP yanıtı çok büyük ({len} bayt); sınır {MAX_HTTP_GOVDE} bayt."
            ));
        }
        let bytes = resp
            .bytes()
            .await
            .map_err(|e| format!("HTTP yanıtı okunamadı: {e}"))?;
        if bytes.len() > MAX_HTTP_GOVDE {
            return Err(format!(
                "HTTP yanıtı çok büyük ({} bayt); sınır {MAX_HTTP_GOVDE} bayt.",
                bytes.len()
            ));
        }
        let icerik = String::from_utf8(bytes.to_vec())
            .map_err(|_| "HTTP yanıtı geçerli UTF-8 metni değil.".to_string())?;
        Ok((durum, icerik, basliklar))
    });

    match res {
        Ok((durum, icerik, basliklar)) => {
            sayac_artir();
            Box::into_raw(Box::new(KadirHttpCevap {
                baslik: KadirBaslik {
                    rc: 1,
                    tur: TUR_HTTP_CEVAP,
                },
                durum,
                icerik,
                basliklar,
            }))
        }
        Err(msg) => {
            hata_kur_mesaj(satir, msg);
            std::ptr::null_mut()
        }
    }
}

/// # Safety
/// `c` geçerli `KadirHttpCevap` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_http_durum(c: *const KadirHttpCevap) -> i64 {
    if c.is_null() {
        return 0;
    }
    // SAFETY: `c` geçerlidir.
    unsafe { (*c).durum }
}

/// # Safety
/// `c` geçerli `KadirHttpCevap` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_http_icerik(c: *const KadirHttpCevap) -> *mut KadirMetin {
    if c.is_null() {
        return metin_yeni_rust("");
    }
    // SAFETY: `c` geçerlidir.
    metin_yeni_rust(unsafe { &(*c).icerik })
}

/// # Safety
/// `c` ve `ad` geçerli olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_http_baslik(
    c: *const KadirHttpCevap,
    ad: *const KadirMetin,
) -> *mut KadirMetin {
    if c.is_null() {
        return metin_yeni_rust("");
    }
    // SAFETY: `c` ve `ad` geçerlidir.
    let key = unsafe { metin_slice(ad) }.to_ascii_lowercase();
    let val = unsafe { (*c).basliklar.get(&key) }
        .map(String::as_str)
        .unwrap_or("");
    metin_yeni_rust(val)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{kadir_hata_al_ve_temizle, kadir_hata_var_mi, kadir_nesne_release};

    #[test]
    fn c_abi_null_isaretci_guvenlik_testi() {
        let _g = crate::rc_cow_tests::TEST_LOCK.lock().unwrap();
        let baslangic = crate::kadir_canli_nesne_sayisi();
        unsafe {
            assert_eq!(kadir_http_durum(std::ptr::null()), 0);
            let bos1 = kadir_http_icerik(std::ptr::null());
            assert!(!bos1.is_null());
            kadir_nesne_release(bos1.cast());

            let bos2 = kadir_http_baslik(std::ptr::null(), std::ptr::null());
            assert!(!bos2.is_null());
            kadir_nesne_release(bos2.cast());

            kadir_nesne_release(kadir_hata_al_ve_temizle().cast());
            let err_c = kadir_http_istek(
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                1,
            );
            assert!(err_c.is_null());
            assert_eq!(kadir_hata_var_mi(), 1);
            kadir_nesne_release(kadir_hata_al_ve_temizle().cast());
        }
        assert_eq!(crate::kadir_canli_nesne_sayisi(), baslangic);
    }
}
