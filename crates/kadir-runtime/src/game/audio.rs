//! Aşama 7F: Ses efektleri, müzik ve ses seviyesi yönetimi.

use crate::abi::KadirMetin;
use crate::metin_slice;
use std::sync::Mutex;

static SES_KAYITLARI: Mutex<Vec<String>> = Mutex::new(Vec::new());
static SES_SEVIYESI: Mutex<f64> = Mutex::new(1.0);

/// # Safety
/// `yol_veya_ad` geçerli `KadirMetin` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_oyun_ses_cal(yol_veya_ad: *const KadirMetin) {
    // SAFETY: `yol_veya_ad` geçerlidir.
    let s = unsafe { metin_slice(yol_veya_ad) }.to_string();
    SES_KAYITLARI.lock().unwrap().push(s);
}

#[unsafe(no_mangle)]
pub extern "C" fn kadir_oyun_ses_seviyesi(seviye: f64) {
    *SES_SEVIYESI.lock().unwrap() = seviye.clamp(0.0, 1.0);
}

pub fn calinan_sesler() -> Vec<String> {
    SES_KAYITLARI.lock().unwrap().clone()
}

pub fn sesleri_temizle() {
    SES_KAYITLARI.lock().unwrap().clear();
}
