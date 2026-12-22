//! Aşama 6C & 6F: Masaüstü/Mobil GUI C ABI ve Yaşam Döngüsü Yöneticisi.
//! `gui` özelliği etkinse gerçek `eframe` (`egui`) penceresi açar;
//! konsol programlarında `gui` özelliği bağlanmaz. `KADIR_GUI_HEADLESS=1` ile
//! olaylar ve callback'ler deterministik olarak test edilebilir.

use crate::abi::KadirMetin;
use crate::{hata_al_rust, hata_temizle_ve_derinlik_sifirla, metin_slice, metin_yeni_rust};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

pub type GuiOlayFn = extern "C" fn();

#[derive(Clone)]
pub enum GuiBilesen {
    Etiket(String),
    Dugme {
        etiket: String,
        tikla_fn: Option<GuiOlayFn>,
    },
    MetinAlani {
        ad: String,
        ipucu: String,
        deger: String,
    },
    OnayKutusu {
        etiket: String,
        isaretli: bool,
    },
    Liste(Vec<String>),
}

#[derive(Default)]
pub struct GuiDurum {
    pub uygulama_adi: String,
    pub pencere_baslik: String,
    pub genislik: f32,
    pub yukseklik: f32,
    pub bilesenler: Vec<GuiBilesen>,
    pub mesaj_kutusu: Option<String>,
    pub acildiginda: Option<GuiOlayFn>,
    pub arka_plan: Option<GuiOlayFn>,
    pub geri_geldi: Option<GuiOlayFn>,
    pub kapatildi: Option<GuiOlayFn>,
    pub son_metin_alanlari: HashMap<String, String>,
}

static GUI_DURUM: OnceLock<Mutex<GuiDurum>> = OnceLock::new();

fn durum() -> &'static Mutex<GuiDurum> {
    GUI_DURUM.get_or_init(|| {
        Mutex::new(GuiDurum {
            uygulama_adi: "KADİR Uygulaması".to_string(),
            pencere_baslik: "KADİR".to_string(),
            genislik: 800.0,
            yukseklik: 600.0,
            ..Default::default()
        })
    })
}

fn guvenli_olay_cagir(f: GuiOlayFn) {
    hata_temizle_ve_derinlik_sifirla();
    f();
    if let Some(hata) = hata_al_rust() {
        eprintln!("Arayüz olayında çalışma zamanı hatası: {hata}");
    }
}

/// # Safety
/// `ad` geçerli `KadirMetin` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_gui_uygulama_baslat(ad: *const KadirMetin) {
    let s = if ad.is_null() {
        "KADİR Uygulaması".to_string()
    } else {
        // SAFETY: `ad` geçerlidir.
        unsafe { metin_slice(ad) }.to_string()
    };
    let mut d = durum().lock().unwrap();
    *d = GuiDurum {
        uygulama_adi: s.clone(),
        pencere_baslik: s,
        genislik: 800.0,
        yukseklik: 600.0,
        ..Default::default()
    };
}

/// # Safety
/// `baslik` geçerli `KadirMetin` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_gui_pencere_ayarla(
    baslik: *const KadirMetin,
    genislik: i64,
    yukseklik: i64,
) {
    let mut d = durum().lock().unwrap();
    if !baslik.is_null() {
        // SAFETY: `baslik` geçerlidir.
        d.pencere_baslik = unsafe { metin_slice(baslik) }.to_string();
    }
    if genislik > 0 {
        d.genislik = genislik as f32;
    }
    if yukseklik > 0 {
        d.yukseklik = yukseklik as f32;
    }
}

/// # Safety
/// `yazi` geçerli `KadirMetin` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_gui_yazi_ekle(yazi: *const KadirMetin) {
    // SAFETY: `yazi` geçerlidir.
    let s = unsafe { metin_slice(yazi) }.to_string();
    durum()
        .lock()
        .unwrap()
        .bilesenler
        .push(GuiBilesen::Etiket(s));
}

/// # Safety
/// `etiket` geçerli `KadirMetin` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_gui_dugme_ekle(
    etiket: *const KadirMetin,
    tikla_fn: Option<GuiOlayFn>,
) {
    // SAFETY: `etiket` geçerlidir.
    let s = unsafe { metin_slice(etiket) }.to_string();
    let mut d = durum().lock().unwrap();
    if tikla_fn.is_some() {
        for b in &mut d.bilesenler {
            if let GuiBilesen::Dugme {
                etiket: ex,
                tikla_fn: cb,
            } = b
                && *ex == s
            {
                *cb = tikla_fn;
                return;
            }
        }
    }
    d.bilesenler.push(GuiBilesen::Dugme {
        etiket: s,
        tikla_fn,
    });
}

/// # Safety
/// `ad` ve `ipucu` geçerli `KadirMetin` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_gui_metin_alani_ekle(
    ad: *const KadirMetin,
    ipucu: *const KadirMetin,
) {
    // SAFETY: işaretçiler geçerlidir.
    let ad_s = unsafe { metin_slice(ad) }.to_string();
    let ip_s = if ipucu.is_null() {
        String::new()
    } else {
        unsafe { metin_slice(ipucu) }.to_string()
    };
    let mut d = durum().lock().unwrap();
    d.son_metin_alanlari.entry(ad_s.clone()).or_default();
    d.bilesenler.push(GuiBilesen::MetinAlani {
        ad: ad_s,
        ipucu: ip_s,
        deger: String::new(),
    });
}

/// # Safety
/// `ad` geçerli `KadirMetin` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_gui_metin_alani_oku(ad: *const KadirMetin) -> *mut KadirMetin {
    // SAFETY: `ad` geçerlidir.
    let ad_s = unsafe { metin_slice(ad) };
    let d = durum().lock().unwrap();
    let val = d
        .son_metin_alanlari
        .get(ad_s)
        .map(String::as_str)
        .unwrap_or("");
    metin_yeni_rust(val)
}

/// # Safety
/// `etiket` geçerli `KadirMetin` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_gui_onay_kutusu_ekle(etiket: *const KadirMetin) {
    // SAFETY: `etiket` geçerlidir.
    let s = unsafe { metin_slice(etiket) }.to_string();
    durum()
        .lock()
        .unwrap()
        .bilesenler
        .push(GuiBilesen::OnayKutusu {
            etiket: s,
            isaretli: false,
        });
}

/// # Safety
/// `mesaj` geçerli `KadirMetin` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_gui_mesaj_goster(mesaj: *const KadirMetin) {
    // SAFETY: `mesaj` geçerlidir.
    let s = unsafe { metin_slice(mesaj) }.to_string();
    println!("[MESAJ] {s}");
    durum().lock().unwrap().mesaj_kutusu = Some(s);
}

/// `tur`: 0=açıldığında, 1=arka_plana, 2=geri_geldiğinde, 3=kapatıldığında
#[unsafe(no_mangle)]
pub extern "C" fn kadir_gui_yasam_dongusu(tur: u8, cb: GuiOlayFn) {
    let mut d = durum().lock().unwrap();
    match tur {
        0 => d.acildiginda = Some(cb),
        1 => d.arka_plan = Some(cb),
        2 => d.geri_geldi = Some(cb),
        3 => d.kapatildi = Some(cb),
        _ => {}
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn kadir_gui_goster() {
    let headless = std::env::var("KADIR_GUI_HEADLESS").as_deref() == Ok("1");
    if headless || cfg!(not(feature = "gui")) {
        let (ac, arka, geri, kap, dugmeler) = {
            let mut d = durum().lock().unwrap();
            if let Ok(girdi) = std::env::var("KADIR_GUI_METIN") {
                let mut guncel = Vec::new();
                for b in &mut d.bilesenler {
                    if let GuiBilesen::MetinAlani { ad, deger, .. } = b {
                        *deger = girdi.clone();
                        guncel.push((ad.clone(), girdi.clone()));
                    }
                }
                for (k, v) in guncel {
                    d.son_metin_alanlari.insert(k, v);
                }
            }
            let dugmeler: Vec<(String, Option<GuiOlayFn>)> = d
                .bilesenler
                .iter()
                .filter_map(|b| match b {
                    GuiBilesen::Dugme { etiket, tikla_fn } => Some((etiket.clone(), *tikla_fn)),
                    _ => None,
                })
                .collect();
            (
                d.acildiginda,
                d.arka_plan,
                d.geri_geldi,
                d.kapatildi,
                dugmeler,
            )
        };
        if let Some(f) = ac {
            guvenli_olay_cagir(f);
        }
        if let Ok(tiklar) = std::env::var("KADIR_GUI_TIKLA") {
            for hedef in tiklar.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                for (etiket, cb) in &dugmeler {
                    if etiket == hedef
                        && let Some(f) = cb
                    {
                        guvenli_olay_cagir(*f);
                    }
                }
            }
        }
        if std::env::var("KADIR_GUI_YASAM_TEST").as_deref() == Ok("1") {
            if let Some(f) = arka {
                guvenli_olay_cagir(f);
            }
            if let Some(f) = geri {
                guvenli_olay_cagir(f);
            }
        }
        if let Some(f) = kap {
            guvenli_olay_cagir(f);
        }
    } else {
        #[cfg(feature = "gui")]
        {
            let (baslik, gen_w, yuk, ac) = {
                let d = durum().lock().unwrap();
                (
                    d.pencere_baslik.clone(),
                    d.genislik,
                    d.yukseklik,
                    d.acildiginda,
                )
            };
            if let Some(f) = ac {
                guvenli_olay_cagir(f);
            }
            let opts = eframe::NativeOptions {
                viewport: eframe::egui::ViewportBuilder::default().with_inner_size([gen_w, yuk]),
                ..Default::default()
            };
            let _ = eframe::run_native(&baslik, opts, Box::new(|_cc| Ok(Box::new(KadirEframeApp))));
            let kap = durum().lock().unwrap().kapatildi;
            if let Some(f) = kap {
                guvenli_olay_cagir(f);
            }
        }
    }
}

#[cfg(feature = "gui")]
struct KadirEframeApp;

#[cfg(feature = "gui")]
impl eframe::App for KadirEframeApp {
    fn update(&mut self, ctx: &eframe::egui::Context, _frame: &mut eframe::Frame) {
        let mut tiklanacak: Vec<GuiOlayFn> = Vec::new();
        eframe::egui::CentralPanel::default().show(ctx, |ui| {
            let mut d = durum().lock().unwrap();
            let mut guncel_alanlar = Vec::new();
            for b in &mut d.bilesenler {
                match b {
                    GuiBilesen::Etiket(t) => {
                        ui.label(t.as_str());
                    }
                    GuiBilesen::Dugme { etiket, tikla_fn } => {
                        if ui.button(etiket.as_str()).clicked()
                            && let Some(f) = *tikla_fn
                        {
                            tiklanacak.push(f);
                        }
                    }
                    GuiBilesen::MetinAlani { ad, ipucu, deger } => {
                        let resp = ui.add(
                            eframe::egui::TextEdit::singleline(deger).hint_text(ipucu.as_str()),
                        );
                        if resp.changed() {
                            guncel_alanlar.push((ad.clone(), deger.clone()));
                        }
                    }
                    GuiBilesen::OnayKutusu { etiket, isaretli } => {
                        ui.checkbox(isaretli, etiket.as_str());
                    }
                    GuiBilesen::Liste(ogeler) => {
                        for o in ogeler.iter() {
                            ui.label(format!("• {o}"));
                        }
                    }
                }
            }
            for (k, v) in guncel_alanlar {
                d.son_metin_alanlari.insert(k, v);
            }
            if let Some(m) = d.mesaj_kutusu.clone() {
                ui.separator();
                ui.label(format!("Bilgi: {m}"));
            }
        });
        for f in tiklanacak {
            guvenli_olay_cagir(f);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static SAYAC: AtomicUsize = AtomicUsize::new(0);

    extern "C" fn test_tikla() {
        SAYAC.fetch_add(1, Ordering::Relaxed);
    }

    extern "C" fn test_ac() {
        SAYAC.fetch_add(10, Ordering::Relaxed);
    }

    #[test]
    fn headless_gui_dugme_ve_yasam_dongusu_testi() {
        let _g = crate::rc_cow_tests::TEST_LOCK.lock().unwrap();
        SAYAC.store(0, Ordering::Relaxed);
        let ad = metin_yeni_rust("Notlar");
        let dugme = metin_yeni_rust("Kaydet");
        unsafe {
            kadir_gui_uygulama_baslat(ad);
            kadir_gui_pencere_ayarla(ad, 640, 480);
            kadir_gui_dugme_ekle(dugme, Some(test_tikla));
            kadir_gui_yasam_dongusu(0, test_ac);
            // SAFETY: test ortamında ortam değişkeni ayarlanıyor.
            std::env::set_var("KADIR_GUI_HEADLESS", "1");
            std::env::set_var("KADIR_GUI_TIKLA", "Kaydet");
            kadir_gui_goster();
            std::env::remove_var("KADIR_GUI_TIKLA");
            std::env::remove_var("KADIR_GUI_HEADLESS");
            crate::kadir_nesne_release(ad as *mut std::ffi::c_void);
            crate::kadir_nesne_release(dugme as *mut std::ffi::c_void);
        }
        assert_eq!(SAYAC.load(Ordering::Relaxed), 11);
        assert_eq!(crate::kadir_canli_nesne_sayisi(), 0);
    }
}
