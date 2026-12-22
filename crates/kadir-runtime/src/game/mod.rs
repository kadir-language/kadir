//! Aşama 7B–7G: KADİR Game Runtime (`window`, `loop`, `graphics`, `input`, `physics`, `audio`, `godot`).

pub mod audio;
pub mod godot;
pub mod physics;
pub mod raylib_backend;

use crate::abi::KadirMetin;
use crate::{hata_al_rust, hata_temizle_ve_derinlik_sifirla, metin_slice};
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};
#[cfg(feature = "game-window")]
use std::time::Instant;

pub type OyunKareFn = extern "C" fn();

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Renk {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Renk {
    pub fn isimden(ad: &str) -> Self {
        match ad.trim().to_lowercase().as_str() {
            "siyah" => Self {
                r: 0,
                g: 0,
                b: 0,
                a: 255,
            },
            "beyaz" => Self {
                r: 255,
                g: 255,
                b: 255,
                a: 255,
            },
            "kırmızı" | "kirmizi" => Self {
                r: 220,
                g: 50,
                b: 50,
                a: 255,
            },
            "yeşil" | "yesil" => Self {
                r: 50,
                g: 200,
                b: 80,
                a: 255,
            },
            "mavi" => Self {
                r: 50,
                g: 130,
                b: 240,
                a: 255,
            },
            "sarı" | "sari" => Self {
                r: 245,
                g: 210,
                b: 40,
                a: 255,
            },
            "turuncu" => Self {
                r: 245,
                g: 140,
                b: 30,
                a: 255,
            },
            "koyu gri" | "koyu_gri" => Self {
                r: 35,
                g: 38,
                b: 46,
                a: 255,
            },
            "gri" => Self {
                r: 128,
                g: 128,
                b: 128,
                a: 255,
            },
            _ => Self {
                r: 200,
                g: 200,
                b: 200,
                a: 255,
            },
        }
    }
}

#[derive(Clone, Debug)]
pub enum CizimKomutu {
    Temizle(Renk),
    Dikdortgen {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        renk: Renk,
    },
    Daire {
        x: f64,
        y: f64,
        r: f64,
        renk: Renk,
    },
    Cizgi {
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
        renk: Renk,
    },
    Metin {
        x: f64,
        y: f64,
        metin: String,
        boyut: f64,
        renk: Renk,
    },
}

#[derive(Clone, Debug)]
pub struct OyunVarlik {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub renk: Renk,
}

pub struct OyunDurum {
    pub baslik: String,
    pub genislik: u32,
    pub yukseklik: u32,
    pub kare_fn: Option<OyunKareFn>,
    pub varliklar: HashMap<String, OyunVarlik>,
    pub cizimler: Vec<CizimKomutu>,
    pub basili_tuslar: HashSet<String>,
    pub yeni_basilan_tuslar: HashSet<String>,
    pub fare_x: f64,
    pub fare_y: f64,
    pub fare_sol_basili: bool,
    pub gecen_sure: f64,
    pub fps: f64,
    pub kare_sayisi: u64,
    pub bitti: bool,
    pub piksel_tampon: Vec<u8>,
}

impl Default for OyunDurum {
    fn default() -> Self {
        Self {
            baslik: "KADİR Oyunu".to_string(),
            genislik: 1280,
            yukseklik: 720,
            kare_fn: None,
            varliklar: HashMap::new(),
            cizimler: Vec::new(),
            basili_tuslar: HashSet::new(),
            yeni_basilan_tuslar: HashSet::new(),
            fare_x: 0.0,
            fare_y: 0.0,
            fare_sol_basili: false,
            gecen_sure: 1.0 / 60.0,
            fps: 60.0,
            kare_sayisi: 0,
            bitti: false,
            piksel_tampon: Vec::new(),
        }
    }
}

static OYUN: OnceLock<Mutex<OyunDurum>> = OnceLock::new();

pub fn oyun() -> &'static Mutex<OyunDurum> {
    OYUN.get_or_init(|| Mutex::new(OyunDurum::default()))
}

fn tus_normalize(s: &str) -> String {
    match s.trim().to_lowercase().as_str() {
        "sağ ok" | "sag ok" | "sağ" | "right" => "sag_ok".to_string(),
        "sol ok" | "sol" | "left" => "sol_ok".to_string(),
        "yukarı ok" | "yukari ok" | "yukarı" | "up" => "yukari_ok".to_string(),
        "aşağı ok" | "asagi ok" | "aşağı" | "down" => "asagi_ok".to_string(),
        "boşluk" | "bosluk" | "space" => "bosluk".to_string(),
        d => d.to_string(),
    }
}

fn yazilim_kare_isle(d: &mut OyunDurum) {
    let w = d.genislik.min(1920) as usize;
    let h = d.yukseklik.min(1080) as usize;
    let len = w * h * 4;
    if d.piksel_tampon.len() != len {
        d.piksel_tampon.resize(len, 0);
    }
    for cmd in &d.cizimler {
        match cmd {
            CizimKomutu::Temizle(c) => {
                for px in d.piksel_tampon.as_chunks_mut::<4>().0 {
                    px[0] = c.r;
                    px[1] = c.g;
                    px[2] = c.b;
                    px[3] = c.a;
                }
            }
            CizimKomutu::Dikdortgen {
                x,
                y,
                w: rw,
                h: rh,
                renk,
            } => {
                let x0 = (*x).max(0.0) as usize;
                let y0 = (*y).max(0.0) as usize;
                let x1 = ((*x + *rw).max(0.0) as usize).min(w);
                let y1 = ((*y + *rh).max(0.0) as usize).min(h);
                for py in y0..y1 {
                    for px in x0..x1 {
                        let i = (py * w + px) * 4;
                        d.piksel_tampon[i..i + 4]
                            .copy_from_slice(&[renk.r, renk.g, renk.b, renk.a]);
                    }
                }
            }
            _ => {}
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn kadir_oyun_yeni() {
    let mut d = oyun().lock().unwrap();
    *d = OyunDurum::default();
    audio::sesleri_temizle();
}

/// # Safety
/// `baslik` geçerli `KadirMetin` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_oyun_pencere_ayarla(
    baslik: *const KadirMetin,
    genislik: i64,
    yukseklik: i64,
) {
    let mut d = oyun().lock().unwrap();
    if !baslik.is_null() {
        // SAFETY: `baslik` geçerlidir.
        d.baslik = unsafe { metin_slice(baslik) }.to_string();
    }
    if genislik > 0 {
        d.genislik = genislik as u32;
    }
    if yukseklik > 0 {
        d.yukseklik = yukseklik as u32;
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn kadir_oyun_kare_ayarla(cb: OyunKareFn) {
    oyun().lock().unwrap().kare_fn = Some(cb);
}

/// # Safety
/// `ad` ve `renk` geçerli `KadirMetin` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_oyun_varlik_olustur(
    ad: *const KadirMetin,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    renk: *const KadirMetin,
) {
    // SAFETY: işaretçiler geçerlidir.
    let ad_s = unsafe { metin_slice(ad) }.to_string();
    let r_s = unsafe { metin_slice(renk) };
    oyun().lock().unwrap().varliklar.insert(
        ad_s,
        OyunVarlik {
            x,
            y,
            w,
            h,
            renk: Renk::isimden(r_s),
        },
    );
}

/// # Safety
/// `ad` geçerli `KadirMetin` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_oyun_varlik_tasi(ad: *const KadirMetin, dx: f64, dy: f64) {
    // SAFETY: `ad` geçerlidir.
    let ad_s = unsafe { metin_slice(ad) };
    if let Some(v) = oyun().lock().unwrap().varliklar.get_mut(ad_s) {
        v.x += dx;
        v.y += dy;
    }
}

/// # Safety
/// `ad` geçerli `KadirMetin` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_oyun_varlik_ciz(ad: *const KadirMetin) {
    // SAFETY: `ad` geçerlidir.
    let ad_s = unsafe { metin_slice(ad) };
    let mut d = oyun().lock().unwrap();
    if let Some(v) = d.varliklar.get(ad_s).cloned() {
        d.cizimler.push(CizimKomutu::Dikdortgen {
            x: v.x,
            y: v.y,
            w: v.w,
            h: v.h,
            renk: v.renk,
        });
    }
}

/// # Safety
/// `a` ve `b` geçerli `KadirMetin` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_oyun_varlik_carpisiyor_mu(
    a: *const KadirMetin,
    b: *const KadirMetin,
) -> u8 {
    // SAFETY: işaretçiler geçerlidir.
    let sa = unsafe { metin_slice(a) };
    let sb = unsafe { metin_slice(b) };
    let d = oyun().lock().unwrap();
    let (Some(va), Some(vb)) = (d.varliklar.get(sa), d.varliklar.get(sb)) else {
        return 0;
    };
    physics::kadir_oyun_dikdortgen_carpisma(va.x, va.y, va.w, va.h, vb.x, vb.y, vb.w, vb.h)
}

/// # Safety
/// `renk` geçerli `KadirMetin` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_oyun_temizle(renk: *const KadirMetin) {
    // SAFETY: `renk` geçerlidir.
    let r = Renk::isimden(unsafe { metin_slice(renk) });
    oyun()
        .lock()
        .unwrap()
        .cizimler
        .push(CizimKomutu::Temizle(r));
}

/// # Safety
/// `renk` geçerli `KadirMetin` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_oyun_dikdortgen_ciz(
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    renk: *const KadirMetin,
) {
    // SAFETY: `renk` geçerlidir.
    let r = Renk::isimden(unsafe { metin_slice(renk) });
    oyun()
        .lock()
        .unwrap()
        .cizimler
        .push(CizimKomutu::Dikdortgen {
            x,
            y,
            w,
            h,
            renk: r,
        });
}

/// # Safety
/// `renk` geçerli `KadirMetin` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_oyun_daire_ciz(x: f64, y: f64, r: f64, renk: *const KadirMetin) {
    // SAFETY: `renk` geçerlidir.
    let c = Renk::isimden(unsafe { metin_slice(renk) });
    oyun()
        .lock()
        .unwrap()
        .cizimler
        .push(CizimKomutu::Daire { x, y, r, renk: c });
}

/// # Safety
/// `metin` ve `renk` geçerli `KadirMetin` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_oyun_metin_ciz(
    metin: *const KadirMetin,
    x: f64,
    y: f64,
    boyut: f64,
    renk: *const KadirMetin,
) {
    // SAFETY: işaretçiler geçerlidir.
    let m = unsafe { metin_slice(metin) }.to_string();
    let c = if renk.is_null() {
        Renk {
            r: 255,
            g: 255,
            b: 255,
            a: 255,
        }
    } else {
        Renk::isimden(unsafe { metin_slice(renk) })
    };
    oyun().lock().unwrap().cizimler.push(CizimKomutu::Metin {
        x,
        y,
        metin: m,
        boyut: if boyut > 0.0 { boyut } else { 20.0 },
        renk: c,
    });
}

/// # Safety
/// `tus` geçerli `KadirMetin` olmalı.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kadir_oyun_tus_basili_mi(tus: *const KadirMetin) -> u8 {
    // SAFETY: `tus` geçerlidir.
    let t = tus_normalize(unsafe { metin_slice(tus) });
    u8::from(oyun().lock().unwrap().basili_tuslar.contains(&t))
}

#[unsafe(no_mangle)]
pub extern "C" fn kadir_oyun_gecen_sure() -> f64 {
    oyun().lock().unwrap().gecen_sure
}

#[unsafe(no_mangle)]
pub extern "C" fn kadir_oyun_durdur() {
    oyun().lock().unwrap().bitti = true;
}

#[unsafe(no_mangle)]
pub extern "C" fn kadir_oyun_baslat() {
    let headless = std::env::var("KADIR_OYUN_HEADLESS").as_deref() == Ok("1");
    if headless || cfg!(not(feature = "game-window")) {
        let kareler: u64 = std::env::var("KADIR_OYUN_KARE")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(10);
        if let Ok(tuslar) = std::env::var("KADIR_OYUN_TUS") {
            let mut d = oyun().lock().unwrap();
            for t in tuslar
                .split(',')
                .map(tus_normalize)
                .filter(|s| !s.is_empty())
            {
                d.basili_tuslar.insert(t);
            }
        }
        let cb = oyun().lock().unwrap().kare_fn;
        for _ in 0..kareler {
            {
                let mut d = oyun().lock().unwrap();
                if d.bitti {
                    break;
                }
                d.cizimler.clear();
                d.gecen_sure = 1.0 / 60.0;
                d.kare_sayisi += 1;
            }
            if let Some(f) = cb {
                hata_temizle_ve_derinlik_sifirla();
                f();
                if let Some(err) = hata_al_rust() {
                    eprintln!("Oyun karesinde hata: {err}");
                    break;
                }
            }
            let mut d = oyun().lock().unwrap();
            yazilim_kare_isle(&mut d);
        }
    } else {
        #[cfg(feature = "game-window")]
        {
            let (baslik, gen_w, yuk) = {
                let d = oyun().lock().unwrap();
                (d.baslik.clone(), d.genislik as f32, d.yukseklik as f32)
            };
            let opts = eframe::NativeOptions {
                viewport: eframe::egui::ViewportBuilder::default().with_inner_size([gen_w, yuk]),
                ..Default::default()
            };
            let _ = eframe::run_native(
                &baslik,
                opts,
                Box::new(|_cc| {
                    Ok(Box::new(KadirOyunPencere {
                        son_zaman: Instant::now(),
                    }))
                }),
            );
        }
    }
}

#[cfg(feature = "game-window")]
struct KadirOyunPencere {
    son_zaman: Instant,
}

#[cfg(feature = "game-window")]
impl eframe::App for KadirOyunPencere {
    fn update(&mut self, ctx: &eframe::egui::Context, _frame: &mut eframe::Frame) {
        let now = Instant::now();
        let dt = now
            .duration_since(self.son_zaman)
            .as_secs_f64()
            .clamp(0.0001, 0.1);
        self.son_zaman = now;

        let cb = {
            let mut d = oyun().lock().unwrap();
            d.gecen_sure = dt;
            d.fps = 1.0 / dt;
            d.kare_sayisi += 1;
            d.cizimler.clear();
            d.basili_tuslar.clear();
            ctx.input(|i| {
                if i.key_down(eframe::egui::Key::ArrowRight) {
                    d.basili_tuslar.insert("sag_ok".to_string());
                }
                if i.key_down(eframe::egui::Key::ArrowLeft) {
                    d.basili_tuslar.insert("sol_ok".to_string());
                }
                if i.key_down(eframe::egui::Key::ArrowUp) {
                    d.basili_tuslar.insert("yukari_ok".to_string());
                }
                if i.key_down(eframe::egui::Key::ArrowDown) {
                    d.basili_tuslar.insert("asagi_ok".to_string());
                }
                if i.key_down(eframe::egui::Key::Space) {
                    d.basili_tuslar.insert("bosluk".to_string());
                }
            });
            if let Ok(tuslar) = std::env::var("KADIR_OYUN_TUS") {
                for t in tuslar
                    .split(',')
                    .map(tus_normalize)
                    .filter(|s| !s.is_empty())
                {
                    d.basili_tuslar.insert(t);
                }
            }
            let pencere_siniri = std::env::var("KADIR_OYUN_PENCERE_KARE")
                .ok()
                .and_then(|s| s.parse::<u64>().ok())
                .is_some_and(|n| d.kare_sayisi >= n);
            if d.bitti || pencere_siniri {
                ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Close);
                None
            } else {
                d.kare_fn
            }
        };

        if let Some(f) = cb {
            hata_temizle_ve_derinlik_sifirla();
            f();
            if let Some(err) = hata_al_rust() {
                eprintln!("Oyun karesinde hata: {err}");
                oyun().lock().unwrap().bitti = true;
            }
        }

        let cmds = oyun().lock().unwrap().cizimler.clone();
        eframe::egui::CentralPanel::default().show(ctx, |ui| {
            let painter = ui.painter();
            let origin = ui.min_rect().min;
            for cmd in &cmds {
                match cmd {
                    CizimKomutu::Temizle(c) => {
                        painter.rect_filled(
                            ui.max_rect(),
                            0.0,
                            eframe::egui::Color32::from_rgba_unmultiplied(c.r, c.g, c.b, c.a),
                        );
                    }
                    CizimKomutu::Dikdortgen { x, y, w, h, renk } => {
                        let rect = eframe::egui::Rect::from_min_size(
                            origin + eframe::egui::vec2(*x as f32, *y as f32),
                            eframe::egui::vec2(*w as f32, *h as f32),
                        );
                        painter.rect_filled(
                            rect,
                            0.0,
                            eframe::egui::Color32::from_rgba_unmultiplied(
                                renk.r, renk.g, renk.b, renk.a,
                            ),
                        );
                    }
                    CizimKomutu::Daire { x, y, r, renk } => {
                        painter.circle_filled(
                            origin + eframe::egui::vec2(*x as f32, *y as f32),
                            *r as f32,
                            eframe::egui::Color32::from_rgba_unmultiplied(
                                renk.r, renk.g, renk.b, renk.a,
                            ),
                        );
                    }
                    CizimKomutu::Cizgi {
                        x1,
                        y1,
                        x2,
                        y2,
                        renk,
                    } => {
                        painter.line_segment(
                            [
                                origin + eframe::egui::vec2(*x1 as f32, *y1 as f32),
                                origin + eframe::egui::vec2(*x2 as f32, *y2 as f32),
                            ],
                            eframe::egui::Stroke::new(
                                2.0_f32,
                                eframe::egui::Color32::from_rgba_unmultiplied(
                                    renk.r, renk.g, renk.b, renk.a,
                                ),
                            ),
                        );
                    }
                    CizimKomutu::Metin {
                        x,
                        y,
                        metin,
                        boyut,
                        renk,
                    } => {
                        painter.text(
                            origin + eframe::egui::vec2(*x as f32, *y as f32),
                            eframe::egui::Align2::LEFT_TOP,
                            metin,
                            eframe::egui::FontId::proportional(*boyut as f32),
                            eframe::egui::Color32::from_rgba_unmultiplied(
                                renk.r, renk.g, renk.b, renk.a,
                            ),
                        );
                    }
                }
            }
        });
        ctx.request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    extern "C" fn test_kare() {
        let m_oyuncu = crate::metin_yeni_rust("oyuncu");
        let m_renk = crate::metin_yeni_rust("siyah");
        let m_tus = crate::metin_yeni_rust("sağ ok");
        unsafe {
            kadir_oyun_temizle(m_renk);
            if kadir_oyun_tus_basili_mi(m_tus) != 0 {
                kadir_oyun_varlik_tasi(m_oyuncu, 60.0 * kadir_oyun_gecen_sure(), 0.0);
            }
            kadir_oyun_varlik_ciz(m_oyuncu);
            crate::kadir_nesne_release(m_oyuncu as *mut std::ffi::c_void);
            crate::kadir_nesne_release(m_renk as *mut std::ffi::c_void);
            crate::kadir_nesne_release(m_tus as *mut std::ffi::c_void);
        }
    }

    #[test]
    fn headless_oyun_dongusu_piksel_carpisma_ses_ve_godot() {
        let _g = crate::rc_cow_tests::TEST_LOCK.lock().unwrap();
        kadir_oyun_yeni();
        let bas = crate::metin_yeni_rust("Test Oyunu");
        let ad = crate::metin_yeni_rust("oyuncu");
        let mavi = crate::metin_yeni_rust("mavi");
        let ses = crate::metin_yeni_rust("puan.wav");
        unsafe {
            kadir_oyun_pencere_ayarla(bas, 320, 240);
            kadir_oyun_varlik_olustur(ad, 10.0, 10.0, 20.0, 20.0, mavi);
            kadir_oyun_kare_ayarla(test_kare);
            audio::kadir_oyun_ses_cal(ses);
            std::env::set_var("KADIR_OYUN_HEADLESS", "1");
            std::env::set_var("KADIR_OYUN_KARE", "5");
            std::env::set_var("KADIR_OYUN_TUS", "sağ ok");
            kadir_oyun_baslat();
            std::env::remove_var("KADIR_OYUN_TUS");
            std::env::remove_var("KADIR_OYUN_KARE");
            std::env::remove_var("KADIR_OYUN_HEADLESS");
            crate::kadir_nesne_release(bas as *mut std::ffi::c_void);
            crate::kadir_nesne_release(ad as *mut std::ffi::c_void);
            crate::kadir_nesne_release(mavi as *mut std::ffi::c_void);
            crate::kadir_nesne_release(ses as *mut std::ffi::c_void);
        }
        let d = oyun().lock().unwrap();
        assert_eq!(d.kare_sayisi, 5);
        assert!(d.varliklar["oyuncu"].x > 10.0);
        // Piksel tamponunda (15, 15) noktası mavi olmalı
        let px_idx = (15 * 320 + 15) * 4;
        assert_eq!(&d.piksel_tampon[px_idx..px_idx + 4], &[50, 130, 240, 255]);
        drop(d);
        assert_eq!(audio::calinan_sesler(), vec!["puan.wav".to_string()]);
        assert_eq!(
            physics::kadir_oyun_dikdortgen_carpisma(0.0, 0.0, 10.0, 10.0, 5.0, 5.0, 10.0, 10.0),
            1
        );
        let mut gd_init = godot::GDExtensionInitialization {
            minimum_initialization_level: 0,
            userdata: std::ptr::null_mut(),
            initialize: None,
            deinitialize: None,
        };
        assert_eq!(
            unsafe { godot::kadir_godot_baslat(std::ptr::null(), std::ptr::null(), &mut gd_init) },
            1
        );
        assert!(gd_init.initialize.is_some());
        assert!(gd_init.deinitialize.is_some());
        assert!(godot::godot_manifest_olustur("kadir_oyun").contains("kadir_godot_baslat"));
        assert_eq!(crate::kadir_canli_nesne_sayisi(), 0);
    }
}
