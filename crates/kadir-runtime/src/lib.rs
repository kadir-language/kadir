//! KADİR Runtime (Aşama 1): konsol çıktısı, başlatma/bitirme ve çalışma zamanı hata raporu.
//!
//! * Sınırdaki her işlev `extern "C"`; Rust'a özgü türler (String, Vec, Option) sınırı geçmez.
//! * `#[unsafe(no_mangle)]`: Rust 2024'te `no_mangle` artık `unsafe` özniteliktir.
//! * Panik yok: yol boyunca `unwrap`/indeksleme kullanılmaz; ayrıca `panic = "abort"` (release).

pub mod abi;
pub mod async_rt;
#[cfg(feature = "db")]
pub mod db;
pub mod dosya;
pub mod durum;
pub mod game;
pub mod gui;
#[cfg(feature = "http-client")]
pub mod http_istemci;
#[cfg(feature = "http-server")]
pub mod http_sunucu;
#[cfg(feature = "json")]
pub mod json;
pub mod kapama;
pub mod kayit;
pub mod liste;
pub mod metin;
pub mod sozluk;
#[cfg(feature = "ws")]
pub mod ws;
pub mod zaman;

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::io::Write;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};

pub use abi::*;
use durum::{KadirDurum, durum_esit, durum_release_ic};
use kapama::{KadirKapama, kapama_release_ic};
use kayit::{KadirKayit, kayit_esit, kayit_release_ic};
use liste::{KadirListe, liste_esit, liste_release_ic};
use sozluk::{KadirSozluk, sozluk_esit, sozluk_release_ic};

static YAZMA_HATASI: AtomicBool = AtomicBool::new(false);
static CANLI_NESNELER: AtomicI64 = AtomicI64::new(0);

pub(crate) fn sayac_artir() {
    CANLI_NESNELER.fetch_add(1, Ordering::Relaxed);
}

pub(crate) fn sayac_azalt() {
    CANLI_NESNELER.fetch_sub(1, Ordering::Relaxed);
}

#[unsafe(no_mangle)]
pub extern "C" fn kadir_canli_nesne_sayisi() -> i64 {
    CANLI_NESNELER.load(Ordering::Relaxed)
}

/// # Safety
/// `m` geçerli bir `KadirMetin` olmalı.
pub(crate) unsafe fn metin_slice<'a>(m: *const KadirMetin) -> &'a str {
    if m.is_null() {
        return "";
    }
    // SAFETY: çağıran sözleşmesi: `m` geçerlidir.
    let r = unsafe { &*m };
    if r.veri.is_null() || r.uzunluk == 0 {
        return "";
    }
    // SAFETY: `veri` `uzunluk` bayt geçerli UTF-8 gösterir.
    let b = unsafe { std::slice::from_raw_parts(r.veri, r.uzunluk as usize) };
    std::str::from_utf8(b).unwrap_or("")
}

pub fn metin_yeni_rust(s: &str) -> *mut KadirMetin {
    let bytes = s.as_bytes().to_vec().into_boxed_slice();
    let len = bytes.len() as u64;
    let ptr = Box::into_raw(bytes) as *const u8;
    sayac_artir();
    Box::into_raw(Box::new(KadirMetin {
        rc: 1,
        tur: TUR_METIN,
        uzunluk: len,
        veri: ptr,
    }))
}

/// # Safety
/// `p` null veya geçerli bir heap nesnesi (`KadirBaslik` ile başlayan) olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_nesne_retain(p: *mut c_void) {
    if p.is_null() {
        return;
    }
    // SAFETY: tüm heap nesneleri `KadirBaslik` ile başlar.
    let hdr = unsafe { &mut *(p as *mut KadirBaslik) };
    if hdr.rc != RC_OLUMSUZ {
        hdr.rc += 1;
    }
}

/// # Safety
/// `p` null veya geçerli bir heap nesnesi (`KadirBaslik` ile başlayan) olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_nesne_release(p: *mut c_void) {
    if p.is_null() {
        return;
    }
    // SAFETY: tüm heap nesneleri `KadirBaslik` ile başlar.
    let hdr = unsafe { &mut *(p as *mut KadirBaslik) };
    if hdr.rc == RC_OLUMSUZ {
        return;
    }
    match hdr.tur {
        TUR_METIN => {
            if hdr.rc > 1 {
                hdr.rc -= 1;
            } else {
                // SAFETY: `rc == 1` dinamik metin.
                let boxed = unsafe { Box::from_raw(p as *mut KadirMetin) };
                if !boxed.veri.is_null() {
                    // SAFETY: `metin_yeni_rust` ile `Box<[u8]>` olarak tahsis edildi.
                    let slice = unsafe {
                        std::slice::from_raw_parts_mut(
                            boxed.veri as *mut u8,
                            boxed.uzunluk as usize,
                        )
                    };
                    let _ = unsafe { Box::from_raw(slice as *mut [u8]) };
                }
                sayac_azalt();
            }
        }
        TUR_LISTE => {
            // SAFETY: `tur == TUR_LISTE`.
            unsafe { liste_release_ic(p as *mut KadirListe) };
        }
        TUR_SOZLUK => {
            // SAFETY: `tur == TUR_SOZLUK`.
            unsafe { sozluk_release_ic(p as *mut KadirSozluk) };
        }
        TUR_KAYIT => {
            // SAFETY: `tur == TUR_KAYIT`.
            unsafe { kayit_release_ic(p as *mut KadirKayit) };
        }
        TUR_DURUM => {
            // SAFETY: `tur == TUR_DURUM`.
            unsafe { durum_release_ic(p as *mut KadirDurum) };
        }
        TUR_KAPAMA => {
            // SAFETY: `tur == TUR_KAPAMA`.
            unsafe { kapama_release_ic(p as *mut KadirKapama) };
        }
        #[cfg(feature = "json")]
        crate::abi::TUR_JSON => {
            // SAFETY: `tur == TUR_JSON`.
            unsafe { json::json_release_ic(p as *mut json::KadirJson) };
        }
        #[cfg(feature = "http-client")]
        crate::abi::TUR_HTTP_CEVAP => {
            // SAFETY: `tur == TUR_HTTP_CEVAP`.
            unsafe { http_istemci::http_cevap_release_ic(p as *mut http_istemci::KadirHttpCevap) };
        }
        _ => {}
    }
}

/// # Safety
/// `a` ve `b` geçerli heap nesneleri olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_nesne_esit(a: *const c_void, b: *const c_void) -> u8 {
    if a == b {
        return 1;
    }
    if a.is_null() || b.is_null() {
        return 0;
    }
    // SAFETY: başlık okunabilir.
    let (ha, hb) = unsafe { (&*(a as *const KadirBaslik), &*(b as *const KadirBaslik)) };
    if ha.tur != hb.tur {
        return 0;
    }
    match ha.tur {
        TUR_METIN => {
            // SAFETY: her ikisi de `KadirMetin`.
            let sa = unsafe { metin_slice(a as *const KadirMetin) };
            let sb = unsafe { metin_slice(b as *const KadirMetin) };
            u8::from(sa == sb)
        }
        TUR_LISTE => {
            // SAFETY: her ikisi de `KadirListe`.
            u8::from(unsafe { liste_esit(a as *const KadirListe, b as *const KadirListe) })
        }
        TUR_SOZLUK => {
            // SAFETY: her ikisi de `KadirSozluk`.
            u8::from(unsafe { sozluk_esit(a as *const KadirSozluk, b as *const KadirSozluk) })
        }
        TUR_KAYIT => {
            // SAFETY: her ikisi de `KadirKayit`.
            u8::from(unsafe { kayit_esit(a as *const KadirKayit, b as *const KadirKayit) })
        }
        TUR_DURUM => {
            // SAFETY: her ikisi de `KadirDurum`.
            u8::from(unsafe { durum_esit(a as *const KadirDurum, b as *const KadirDurum) })
        }
        #[cfg(feature = "json")]
        crate::abi::TUR_JSON => {
            // SAFETY: her ikisi de `KadirJson`.
            u8::from(unsafe {
                json::json_esit(a as *const json::KadirJson, b as *const json::KadirJson)
            })
        }
        _ => 0,
    }
}

pub(crate) fn yaz_baytlar(b: &[u8]) {
    let mut out = std::io::stdout().lock();
    if out.write_all(b).is_err() {
        YAZMA_HATASI.store(true, Ordering::Relaxed);
    }
}

/// Ondalık sayının ekrandaki (Türkçe) gösterimi: ondalık ayracı virgül. (D-18)
pub fn ondalik_ekran_metni(x: f64) -> String {
    if x.is_nan() {
        return "sayı değil".to_string();
    }
    if x.is_infinite() {
        return if x > 0.0 {
            "sonsuz".to_string()
        } else {
            "eksi sonsuz".to_string()
        };
    }
    format!("{x:?}").replace('.', ",")
}

/// Makine/dosya çıktısı için standart gösterim: nokta. (D-18; dosya yazma Aşama 4'te kullanır)
pub fn ondalik_makine_metni(x: f64) -> String {
    format!("{x:?}")
}

#[unsafe(no_mangle)]
pub extern "C" fn kadir_abi_surumu() -> u32 {
    ABI_SURUMU
}

#[unsafe(no_mangle)]
pub extern "C" fn kadir_baslat() {
    AKTIF_HATA.with(|h| *h.borrow_mut() = None);
    CAGRI_DERINLIGI.with(|d| d.set(0));
}

/// Çıktıyı boşaltır; program çıkış kodunu döndürür (0 = başarı).
#[unsafe(no_mangle)]
pub extern "C" fn kadir_bitir() -> i32 {
    if std::io::stdout().flush().is_err() {
        YAZMA_HATASI.store(true, Ordering::Relaxed);
    }
    if std::env::var_os("KADIR_LEAK_CHECK").is_some() {
        let canli = kadir_canli_nesne_sayisi();
        if canli != 0 {
            let mut err = std::io::stderr().lock();
            let _ = writeln!(
                err,
                "BELLEK SIZINTISI: program sonunda {canli} canlı nesne kaldı!"
            );
            return 99;
        }
    }
    if YAZMA_HATASI.load(Ordering::Relaxed) {
        1
    } else {
        0
    }
}

/// # Safety
/// `m` null olmamalı; `veri` en az `uzunluk` bayt okunabilir geçerli UTF-8 göstermeli
/// (derleyicinin ürettiği sabit metin tanımlayıcıları bunu sağlar).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_yaz_metin(m: *const KadirMetin) {
    if m.is_null() {
        return;
    }
    // SAFETY: çağıran sözleşmesi (yukarıda): `m` geçerli, hizalı bir KadirMetin'i gösterir.
    let m = unsafe { &*m };
    if m.veri.is_null() {
        yaz_baytlar(b"\n");
        return;
    }
    // SAFETY: sözleşme gereği `veri` `uzunluk` bayt okunabilir.
    let b = unsafe { std::slice::from_raw_parts(m.veri, m.uzunluk as usize) };
    let mut tam = Vec::with_capacity(b.len() + 1);
    tam.extend_from_slice(b);
    tam.push(b'\n');
    yaz_baytlar(&tam);
}

#[unsafe(no_mangle)]
pub extern "C" fn kadir_yaz_tam(v: i64) {
    yaz_baytlar(format!("{v}\n").as_bytes());
}

#[unsafe(no_mangle)]
pub extern "C" fn kadir_yaz_ondalik(v: f64) {
    yaz_baytlar(format!("{}\n", ondalik_ekran_metni(v)).as_bytes());
}

#[unsafe(no_mangle)]
pub extern "C" fn kadir_yaz_mantik(v: u8) {
    yaz_baytlar(if v != 0 {
        b"do\xc4\x9fru\n"
    } else {
        b"yanl\xc4\xb1\xc5\x9f\n"
    });
}

/// # Safety
/// `m` null olmamalı; `veri` en az `uzunluk` bayt okunabilir geçerli UTF-8 göstermeli.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_yaz_parca_metin(m: *const KadirMetin) {
    if m.is_null() {
        return;
    }
    // SAFETY: çağıran sözleşmesi: `m` geçerli bir KadirMetin gösterir.
    let m = unsafe { &*m };
    if m.veri.is_null() {
        return;
    }
    // SAFETY: `veri` `uzunluk` bayt okunabilir.
    let b = unsafe { std::slice::from_raw_parts(m.veri, m.uzunluk as usize) };
    yaz_baytlar(b);
}

#[unsafe(no_mangle)]
pub extern "C" fn kadir_yaz_parca_tam(v: i64) {
    yaz_baytlar(format!("{v}").as_bytes());
}

#[unsafe(no_mangle)]
pub extern "C" fn kadir_yaz_parca_ondalik(v: f64) {
    yaz_baytlar(ondalik_ekran_metni(v).as_bytes());
}

#[unsafe(no_mangle)]
pub extern "C" fn kadir_yaz_parca_mantik(v: u8) {
    yaz_baytlar(if v != 0 {
        b"do\xc4\x9fru"
    } else {
        b"yanl\xc4\xb1\xc5\x9f"
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn kadir_yaz_satir_sonu() {
    yaz_baytlar(b"\n");
}

struct HataKaydi {
    satir: u32,
    mesaj: String,
}

thread_local! {
    static AKTIF_HATA: RefCell<Option<HataKaydi>> = const { RefCell::new(None) };
    static CAGRI_DERINLIGI: Cell<u32> = const { Cell::new(0) };
}

pub(crate) fn hata_kur_mesaj(satir: u32, mesaj: impl Into<String>) {
    let mesaj = mesaj.into();
    AKTIF_HATA.with(|h| {
        let mut slot = h.borrow_mut();
        if slot.is_none() {
            *slot = Some(HataKaydi { satir, mesaj });
        }
    });
}

/// Çalışma zamanı hatasını TLS'e kaydeder; çağıran üretilmiş kod `kadir_hata_var_mi` ile dallanır.
#[unsafe(no_mangle)]
pub extern "C" fn kadir_hata(kod: i32, satir: u32) {
    hata_kur_mesaj(satir, hata_mesaji(kod));
}

#[unsafe(no_mangle)]
pub extern "C" fn kadir_hata_var_mi() -> u8 {
    AKTIF_HATA.with(|h| u8::from(h.borrow().is_some()))
}

#[unsafe(no_mangle)]
pub extern "C" fn kadir_hata_al_ve_temizle() -> *mut KadirMetin {
    let rec = AKTIF_HATA.with(|h| h.borrow_mut().take());
    match rec {
        Some(r) => metin_yeni_rust(&format!("{}. satırda: {}", r.satir, r.mesaj)),
        None => metin_yeni_rust("bilinmeyen hata"),
    }
}

pub fn hata_temizle_ve_derinlik_sifirla() {
    AKTIF_HATA.with(|h| *h.borrow_mut() = None);
    CAGRI_DERINLIGI.with(|d| d.set(0));
}

pub fn hata_al_rust() -> Option<String> {
    AKTIF_HATA.with(|h| h.borrow_mut().take().map(|r| r.mesaj))
}

#[unsafe(no_mangle)]
pub extern "C" fn kadir_hata_yazdir_ve_cik() -> ! {
    let _ = std::io::stdout().flush();
    let rec = AKTIF_HATA.with(|h| h.borrow_mut().take());
    let mut err = std::io::stderr().lock();
    match rec {
        Some(r) => {
            let _ = writeln!(
                err,
                "Program çalışırken bir hata oluştu ({}. satır): {}",
                r.satir, r.mesaj
            );
        }
        None => {
            let _ = writeln!(err, "Program çalışırken bilinmeyen bir hata oluştu.");
        }
    }
    std::process::exit(1);
}

#[unsafe(no_mangle)]
pub extern "C" fn kadir_derinlik_artir(satir: u32) {
    CAGRI_DERINLIGI.with(|d| {
        let cur = d.get();
        if cur >= 500 {
            kadir_hata(KOD_YIGIN_TASMASI, satir);
        } else {
            d.set(cur + 1);
        }
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn kadir_derinlik_azalt() {
    CAGRI_DERINLIGI.with(|d| {
        let cur = d.get();
        if cur > 0 {
            d.set(cur - 1);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn abi_yerlesimi_sabit() {
        assert_eq!(std::mem::size_of::<KadirMetin>(), 24);
        assert_eq!(std::mem::align_of::<KadirMetin>(), 8);
        assert_eq!(std::mem::offset_of!(KadirMetin, rc), 0);
        assert_eq!(std::mem::offset_of!(KadirMetin, tur), 4);
        assert_eq!(std::mem::offset_of!(KadirMetin, uzunluk), 8);
        assert_eq!(std::mem::offset_of!(KadirMetin, veri), 16);
    }

    #[test]
    fn ondalik_gosterim() {
        assert_eq!(ondalik_ekran_metni(1.5), "1,5");
        assert_eq!(ondalik_ekran_metni(3.5), "3,5");
        assert_eq!(ondalik_ekran_metni(4.0), "4,0");
        assert_eq!(ondalik_ekran_metni(-0.25), "-0,25");
        assert_eq!(ondalik_makine_metni(1.5), "1.5");
        assert_eq!(ondalik_makine_metni(3.5), "3.5");
    }

    #[test]
    fn hata_mesajlari_turkce() {
        assert_eq!(hata_mesaji(KOD_SIFIRA_BOLME), "Sıfıra bölemem.");
        assert!(hata_mesaji(KOD_TASMA).contains("büyüdü"));
        assert!(hata_mesaji(999).contains("bilinmeyen"));
    }
}

#[cfg(test)]
mod rc_cow_tests {
    use super::*;
    use crate::liste::*;
    use crate::sozluk::*;
    use std::sync::Mutex;

    pub(crate) static TEST_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn liste_cow_ve_sizinti_yok() {
        let _g = TEST_LOCK.lock().unwrap();
        let baslangic = kadir_canli_nesne_sayisi();
        let mut l1 = kadir_liste_yeni(ELEM_HEAP);
        let elma = metin_yeni_rust("elma");
        let armut = metin_yeni_rust("armut");

        unsafe {
            kadir_liste_ekle(&mut l1, elma as u64);
            // Kopya: l2 = l1 (retain)
            let l2 = l1;
            kadir_nesne_retain(l2 as *mut c_void);

            // l1'e armut ekle → COW tetiklenir, l2 etkilenmez!
            kadir_liste_ekle(&mut l1, armut as u64);
            assert_eq!(kadir_liste_uzunluk(l1), 2);
            assert_eq!(kadir_liste_uzunluk(l2), 1);
            assert_ne!(l1, l2);

            kadir_nesne_release(elma as *mut c_void);
            kadir_nesne_release(armut as *mut c_void);
            kadir_nesne_release(l1 as *mut c_void);
            kadir_nesne_release(l2 as *mut c_void);
        }
        assert_eq!(kadir_canli_nesne_sayisi(), baslangic);
    }

    #[test]
    fn turkce_alfabe_siralamasi() {
        let _g = TEST_LOCK.lock().unwrap();
        let baslangic = kadir_canli_nesne_sayisi();
        let mut l = kadir_liste_yeni(ELEM_HEAP);
        let kelimeler = [
            "zeytin", "çam", "elma", "ışık", "incir", "şeftali", "üzüm", "armut",
        ];
        unsafe {
            for w in kelimeler {
                let m = metin_yeni_rust(w);
                kadir_liste_ekle(&mut l, m as u64);
                kadir_nesne_release(m as *mut c_void);
            }
            kadir_liste_sirala(&mut l, 3, 0);
            let sirali: Vec<&str> = (1..=8)
                .map(|i| {
                    let p = kadir_liste_al(l, i, 1) as *mut KadirMetin;
                    let s = metin_slice(p);
                    kadir_nesne_release(p as *mut c_void);
                    s
                })
                .collect();
            assert_eq!(
                sirali,
                vec![
                    "armut", "çam", "elma", "ışık", "incir", "şeftali", "üzüm", "zeytin"
                ]
            );
            kadir_nesne_release(l as *mut c_void);
        }
        assert_eq!(kadir_canli_nesne_sayisi(), baslangic);
    }

    #[test]
    fn yogun_liste_ve_sozluk_cow_sizinti_yok() {
        let _g = TEST_LOCK.lock().unwrap();
        let bas = kadir_canli_nesne_sayisi();
        unsafe {
            let mut d = kadir_sozluk_yeni(ELEM_HEAP, ELEM_HEAP, 3, 4);
            for i in 0..200 {
                let mut l = kadir_liste_yeni_bicimli(ELEM_TAM, 0);
                kadir_liste_ekle(&mut l, i as u64);
                kadir_liste_ekle(&mut l, (i * 2) as u64);
                let mut l_yedek = l;
                kadir_nesne_retain(l_yedek as *mut c_void);
                kadir_liste_ekle(&mut l_yedek, 999);
                let k = metin_yeni_rust(&format!("anahtar_{i}"));
                kadir_sozluk_ayarla(&mut d, k as u64, l as u64);
                kadir_nesne_release(k as *mut c_void);
                kadir_nesne_release(l as *mut c_void);
                kadir_nesne_release(l_yedek as *mut c_void);
            }
            assert_eq!(kadir_sozluk_uzunluk(d), 200);
            kadir_nesne_release(d as *mut c_void);
        }
        assert_eq!(kadir_canli_nesne_sayisi(), bas);
    }
}

fn oku_satir_prompt(prompt: *const KadirMetin, satir: u32) -> String {
    if !prompt.is_null() {
        // SAFETY: `prompt` geçerli bir `KadirMetin` gösterir.
        let s = unsafe { metin_slice(prompt) };
        yaz_baytlar(s.as_bytes());
        if !s.ends_with(' ') && !s.ends_with('\n') {
            yaz_baytlar(b" ");
        }
    }
    let _ = std::io::stdout().flush();
    let mut buf = Vec::new();
    let mut stdin = std::io::stdin().lock();
    use std::io::BufRead;
    match stdin.read_until(b'\n', &mut buf) {
        Ok(0) => {
            kadir_hata(KOD_GIRDI_SONU, satir);
            String::new()
        }
        Ok(_) => {
            while matches!(buf.last(), Some(b'\n' | b'\r')) {
                buf.pop();
            }
            match String::from_utf8(buf) {
                Ok(s) => s,
                Err(_) => {
                    kadir_hata(KOD_GECERSIZ_UTF8, satir);
                    String::new()
                }
            }
        }
        Err(_) => {
            kadir_hata(KOD_GIRDI_SONU, satir);
            String::new()
        }
    }
}

fn girdiyi_hatayla_kur(
    var_ad: *const KadirMetin,
    beklenen: &str,
    yazilan: &str,
    ipucu: &str,
    satir: u32,
) {
    // SAFETY: `var_ad` geçerli bir `KadirMetin` gösterir.
    let ad = unsafe { metin_slice(var_ad) };
    hata_kur_mesaj(
        satir,
        format!("{ad} için {beklenen} bekliyordum ama \"{yazilan}\" yazdın. {ipucu}"),
    );
}

/// # Safety
/// `prompt` geçerli `KadirMetin` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_sor_metin(prompt: *const KadirMetin, satir: u32) -> *mut KadirMetin {
    let s = oku_satir_prompt(prompt, satir);
    if kadir_hata_var_mi() != 0 {
        return std::ptr::null_mut();
    }
    metin_yeni_rust(&s)
}

/// # Safety
/// `prompt` ve `var_ad` geçerli `KadirMetin` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_sor_tam(
    prompt: *const KadirMetin,
    var_ad: *const KadirMetin,
    satir: u32,
) -> i64 {
    let s = oku_satir_prompt(prompt, satir);
    if kadir_hata_var_mi() != 0 {
        return 0;
    }
    let trimmed = s.trim();
    match trimmed.parse::<i64>() {
        Ok(v) => v,
        Err(_) => {
            girdiyi_hatayla_kur(var_ad, "tam sayı", trimmed, "Lütfen rakamlarla yaz.", satir);
            0
        }
    }
}

/// # Safety
/// `prompt` ve `var_ad` geçerli `KadirMetin` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_sor_ondalik(
    prompt: *const KadirMetin,
    var_ad: *const KadirMetin,
    satir: u32,
) -> f64 {
    let s = oku_satir_prompt(prompt, satir);
    if kadir_hata_var_mi() != 0 {
        return 0.0;
    }
    let trimmed = s.trim();
    // Hem `3,5` hem `3.5` kabul edilir (yalnızca tek ayraç varsa).
    let normalized = if trimmed.contains(',') && !trimmed.contains('.') {
        trimmed.replacen(',', ".", 1)
    } else {
        trimmed.to_string()
    };
    match normalized.parse::<f64>().ok().filter(|v| v.is_finite()) {
        Some(v) => v,
        None => {
            girdiyi_hatayla_kur(
                var_ad,
                "ondalıklı sayı",
                trimmed,
                "Örneğin `3,5` veya `3.5` gibi yaz.",
                satir,
            );
            0.0
        }
    }
}

/// # Safety
/// `prompt` ve `var_ad` geçerli `KadirMetin` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_sor_mantik(
    prompt: *const KadirMetin,
    var_ad: *const KadirMetin,
    satir: u32,
) -> u8 {
    let s = oku_satir_prompt(prompt, satir);
    if kadir_hata_var_mi() != 0 {
        return 0;
    }
    let trimmed = s.trim();
    match trimmed.to_lowercase().as_str() {
        "doğru" | "evet" => 1,
        "yanlış" | "hayır" => 0,
        _ => {
            girdiyi_hatayla_kur(
                var_ad,
                "doğru veya yanlış değeri",
                trimmed,
                "`doğru` ya da `yanlış` yazabilirsin.",
                satir,
            );
            0
        }
    }
}
