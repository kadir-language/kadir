//! Aşama 9F: Yerel Modül + Önbellekli Paket Modülü Bütünleşik Yükleyicisi.
//!
//! * Ağ bağlantısı KESİNLİKLE yapmaz (`kadir derle/çalıştır/denetle` tamamen çevrimdışıdır).
//! * Paket kullanılmadan önce `kadir.lock`, `onbellek_dogrula` (`agac_sha256`),
//!   çevrimdışı `Ed25519` imzalı indeks (`imzali_indeks_cevrimdisi_dogrula`),
//!   paket içi `kadir.toml` tutarlılığı ve `kadir_surumu` uyumluluğu doğrulanır.

use crate::imza::{GuvenKoku, imzali_indeks_cevrimdisi_dogrula};
use crate::kilit::{KilitDosyasi, KilitPaketi};
use crate::manifest::{BagimlilikKaynagi, Manifest, parse_semver};
use crate::onbellek::{onbellek_dogrula_ve_oku, onbellek_kok_dizini};
use kadir_sema::ImportedModule;
use kadir_syntax::ast::{Program, StmtKind};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

fn standart_kutuphane_adi_mi(key: &str) -> bool {
    matches!(
        key,
        "sistem"
            | "dosya"
            | "metin"
            | "zaman"
            | "liste"
            | "sozluk"
            | "sözlük"
            | "json"
            | "http"
            | "veritabani"
            | "veritabanı"
            | "oyun"
    )
}

#[derive(Clone)]
struct DogrulanmisPaket {
    kilit: KilitPaketi,
    dizin: PathBuf,
    manifest: Manifest,
    kaynaklar: HashMap<String, Vec<u8>>,
}

#[derive(Clone)]
enum Baglam {
    YerelProje {
        proje_dir: PathBuf,
        manifest: Option<Manifest>,
    },
    Paket {
        paket_kimlik: String,
        paket_surum: String,
        paket_dir: PathBuf,
        manifest: Manifest,
    },
}

impl Baglam {
    fn bagimlilik_kimlik_bul(
        &self,
        paket_adi: &str,
        paketler_ad_ile: &HashMap<String, Vec<String>>,
    ) -> Result<Option<String>, String> {
        let deps = match self {
            Baglam::YerelProje {
                manifest: Some(m), ..
            } => &m.bagimliliklar,
            Baglam::YerelProje { manifest: None, .. } => return Ok(None),
            Baglam::Paket { manifest, .. } => &manifest.bagimliliklar,
        };
        let Some(spec) = deps.get(paket_adi) else {
            return Ok(None);
        };
        if let Some(ref km) = spec.kimlik {
            return Ok(Some(km.clone()));
        }
        match &spec.kaynak {
            BagimlilikKaynagi::Merkezi(_) => {
                let adaylar = paketler_ad_ile
                    .get(paket_adi)
                    .map(Vec::as_slice)
                    .unwrap_or(&[]);
                match adaylar.len() {
                    0 => Err(format!(
                        "`{paket_adi}` paketi `kadir.lock` içinde bulunamadı. Kurmak için `kadir paket kur` çalıştır."
                    )),
                    1 => Ok(Some(adaylar[0].clone())),
                    _ => Err(format!(
                        "`{paket_adi}` adı birden fazla paket kimliğiyle eşleşiyor; `kadir.toml` içinde açık `kimlik` belirt."
                    )),
                }
            }
            BagimlilikKaynagi::YerelYol(_) => Err(format!(
                "`{paket_adi}` yerel klasör bağımlılığı henüz modül yükleyicide desteklenmiyor."
            )),
        }
    }

    fn kok_dizini(&self) -> &Path {
        match self {
            Baglam::YerelProje { proje_dir, .. } => proje_dir,
            Baglam::Paket { paket_dir, .. } => paket_dir,
        }
    }

    fn etiket(&self) -> String {
        match self {
            Baglam::YerelProje { .. } => "ana proje".to_string(),
            Baglam::Paket {
                paket_kimlik,
                paket_surum,
                ..
            } => format!("`{paket_kimlik} {paket_surum}` paketi"),
        }
    }
}

pub fn proje_kokunu_bul(root_abs: &Path) -> PathBuf {
    let parent = root_abs.parent().unwrap_or(root_abs);
    if parent.join("kadir.toml").is_file() {
        return parent.to_path_buf();
    }
    if let Some(grand) = parent.parent()
        && grand.join("kadir.toml").is_file()
    {
        return grand.to_path_buf();
    }
    parent.to_path_buf()
}

pub fn yukle_proje_modulleri(
    root_path: &Path,
    root_prog: &Program,
    guven_koku: &GuvenKoku,
) -> Result<(Vec<ImportedModule>, HashMap<String, String>), String> {
    let root_abs = std::fs::canonicalize(root_path)
        .map_err(|e| format!("`{}` açılamadı: {e}", root_path.display()))?;
    let proje_dir = proje_kokunu_bul(&root_abs);
    let derleyici_surum = parse_semver(crate::SURUM, None).map_err(|e| e.to_string())?;

    let manifest_yolu = proje_dir.join("kadir.toml");
    let kilit_yolu = proje_dir.join("kadir.lock");

    let mut kok_manifest: Option<Manifest> = None;
    let mut dogrulanmis_paketler: HashMap<String, DogrulanmisPaket> = HashMap::new();
    let mut paketler_ad_ile: HashMap<String, Vec<String>> = HashMap::new();

    if manifest_yolu.is_file() {
        let m_src = std::fs::read_to_string(&manifest_yolu)
            .map_err(|e| format!("`kadir.toml` okunamadı: {e}"))?;
        let man =
            Manifest::parse_and_validate(&m_src, Some(&proje_dir)).map_err(|e| e.to_string())?;

        if !man.bagimliliklar.is_empty() || kilit_yolu.is_file() {
            if !kilit_yolu.is_file() {
                return Err(
                    "Bağımlılıklar tanımlı ancak `kadir.lock` bulunamadı. İnternet üzerinden otomatik indirme yapılmadı; paketin kurulması için `kadir paket kur` komutunu kullanmalısın."
                        .to_string(),
                );
            }
            let l_src = std::fs::read_to_string(&kilit_yolu)
                .map_err(|e| format!("`kadir.lock` okunamadı: {e}"))?;
            let kilit = KilitDosyasi::parse_and_validate(&l_src, Some(&man.manifest_sha256))
                .map_err(|e| e.to_string())?;

            let onbellek_koku = onbellek_kok_dizini().map_err(|e| e.to_string())?;
            let indeks_koku = onbellek_koku
                .parent()
                .unwrap_or(&onbellek_koku)
                .join("indeks_onbellek");

            for kp in &kilit.paketler {
                // 1. Önbellek agac_sha256 doğrulaması ve TOCTOU-güvenli tek geçişli kaynak okuma
                let (pkg_dir, kaynaklar) =
                    onbellek_dogrula_ve_oku(&onbellek_koku, &kp.kimlik, &kp.surum, &kp.agac_sha256)
                        .map_err(|e| e.to_string())?;

                // 2. Kalıcı Ed25519 imzalı indeks metaverisinin çevrimdışı kriptografik yeniden doğrulaması
                let imzali =
                    imzali_indeks_cevrimdisi_dogrula(&indeks_koku, guven_koku, &kp.ad, &kp.kimlik)
                        .map_err(|e| e.to_string())?;

                let Some(idx_surum) = imzali
                    .surumler
                    .iter()
                    .find(|s| s.surum.cmp_precedence(&kp.surum) == std::cmp::Ordering::Equal)
                else {
                    return Err(format!(
                        "`{}` paketi `{}` sürümü imzalı depo indeksinde bulunamadı.",
                        kp.kimlik, kp.surum
                    ));
                };
                if idx_surum.arsiv_sha256 != kp.arsiv_sha256
                    || idx_surum.agac_sha256 != kp.agac_sha256
                {
                    return Err(format!(
                        "Güvenlik hatası: `{}` paketi (`{}`) için `kadir.lock` özetleri imzalı depo metaverisiyle uyuşmuyor.",
                        kp.kimlik, kp.surum
                    ));
                }

                // 3. Paket içi kadir.toml okuma (doğrulanmış bellek kopyasından) ve uyumluluk kontrolü
                let p_toml_bytes = kaynaklar.get("kadir.toml").ok_or_else(|| {
                    format!(
                        "`{} {}` paketinde `kadir.toml` bulunamadı.",
                        kp.kimlik, kp.surum
                    )
                })?;
                let p_toml_src = std::str::from_utf8(p_toml_bytes).map_err(|e| {
                    format!(
                        "`{} {}` paketinin `kadir.toml` dosyası geçerli UTF-8 değil: {e}",
                        kp.kimlik, kp.surum
                    )
                })?;
                let p_man = Manifest::parse_and_validate(p_toml_src, Some(&pkg_dir))
                    .map_err(|e| e.to_string())?;
                if p_man.ad != kp.ad || p_man.kimlik.as_deref() != Some(kp.kimlik.as_str()) {
                    return Err(format!(
                        "`{} {}` paket manifestindeki ad/kimlik imzalı kilit kaydıyla uyuşmuyor.",
                        kp.kimlik, kp.surum
                    ));
                }
                if let Some(ref ks) = p_man.kadir_surumu
                    && !ks.eslesir(&derleyici_surum)
                {
                    return Err(format!(
                        "`{} {}` paketi KADİR `{}` sürümünü gerektiriyor (mevcut sürüm: `{}`).",
                        kp.kimlik, kp.surum, ks.ham, derleyici_surum
                    ));
                }

                paketler_ad_ile
                    .entry(kp.ad.clone())
                    .or_default()
                    .push(kp.kimlik.clone());
                dogrulanmis_paketler.insert(
                    kp.kimlik.clone(),
                    DogrulanmisPaket {
                        kilit: kp.clone(),
                        dizin: pkg_dir,
                        manifest: p_man,
                        kaynaklar,
                    },
                );
            }
        }
        kok_manifest = Some(man);
    }

    let kok_baglam = Baglam::YerelProje {
        proje_dir: proje_dir.clone(),
        manifest: kok_manifest,
    };

    let mut out: Vec<ImportedModule> = Vec::new();
    let mut visited: HashSet<String> = HashSet::new();
    let mut visiting: Vec<(String, String)> = vec![(
        format!("yerel:{}", root_abs.display()),
        root_abs
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("ana.ak")
            .to_string(),
    )];
    let mut parsed_cache: HashMap<String, Program> = HashMap::new();

    #[allow(clippy::too_many_arguments)]
    fn visit_program(
        prog: &Program,
        baglam: &Baglam,
        dogrulanmis_paketler: &HashMap<String, DogrulanmisPaket>,
        paketler_ad_ile: &HashMap<String, Vec<String>>,
        visiting: &mut Vec<(String, String)>,
        visited: &mut HashSet<String>,
        parsed_cache: &mut HashMap<String, Program>,
        out: &mut Vec<ImportedModule>,
    ) -> Result<HashMap<String, String>, String> {
        let mut visible_imports: HashMap<String, String> = HashMap::new();
        let mut alias_unit_map: HashMap<String, String> = HashMap::new();

        for s in &prog.stmts {
            let StmtKind::ModuleUse {
                path: mod_path,
                name,
                quoted,
            } = &s.kind
            else {
                continue;
            };

            if standart_kutuphane_adi_mi(&name.key) {
                return Err(format!(
                    "`{}` adı KADİR standart kütüphanesi için ayrılmıştır; modül veya takma ad olarak kullanılamaz.",
                    name.text
                ));
            }
            if mod_path.starts_with('/')
                || mod_path.starts_with('\\')
                || mod_path.contains('\\')
                || mod_path.split('/').any(|seg| seg == ".." || seg == ".")
            {
                return Err(format!(
                    "Güvenlik hatası: `{mod_path}` modül yolu klasör sınırının dışına çıkamaz."
                ));
            }

            // Hedef birim: paket veya yerel modül
            let (paket_adi, alt_modul) = match mod_path.split_once('/') {
                Some((p, m)) => (p, Some(m)),
                None => (mod_path.as_str(), None),
            };
            let paket_kimlik_opt = baglam.bagimlilik_kimlik_bul(paket_adi, paketler_ad_ile)?;

            let yerel_aday = baglam.kok_dizini().join(format!("{mod_path}.ak"));
            let yerel_var = !*quoted && yerel_aday.is_file();

            if yerel_var && paket_kimlik_opt.is_some() {
                return Err(format!(
                    "`{mod_path}` adı hem yerel bir modül hem de harici bir paket tarafından kullanılıyor. Hangi kütüphaneyi kullanacağını netleştirmek için paketine `\"...\" kütüphanesini takma_ad olarak kullan.` biçiminde takma ad ver."
                ));
            }

            let (unit_id, hedef_dosya, dogrulanmis_kaynak, yeni_baglam, gosterim_adi) =
                if let Some(ref p_km) = paket_kimlik_opt {
                    let dp = dogrulanmis_paketler.get(p_km).ok_or_else(|| {
                    format!(
                        "`{p_km}` paketi doğrulanmış önbellekte bulunamadı; `kadir paket kur` çalıştır."
                    )
                })?;
                    let goreli_ak = if let Some(alt) = alt_modul {
                        dp.manifest.moduller.get(alt).cloned().ok_or_else(|| {
                        format!(
                            "`{}` ({}) paketinde `{alt}` alt modülü tanımlı değil veya dışarıya açılmamış.",
                            dp.kilit.ad, dp.kilit.kimlik
                        )
                    })?
                    } else {
                        dp.manifest.giris.clone()
                    };
                    let tam_yol = dp.dizin.join(&goreli_ak);
                    let canon_pkg = std::fs::canonicalize(&dp.dizin)
                        .map_err(|e| format!("Paket dizini okunamadı: {e}"))?;
                    let canon_file = std::fs::canonicalize(&tam_yol).map_err(|e| {
                        format!(
                            "`{} {}` paketindeki `{goreli_ak}` modülü okunamadı: {e}",
                            dp.kilit.kimlik, dp.kilit.surum
                        )
                    })?;
                    if !canon_file.starts_with(&canon_pkg) {
                        return Err(format!(
                            "Güvenlik hatası: `{}` paketindeki `{goreli_ak}` modülü paket kökü dışına çıkıyor.",
                            dp.kilit.kimlik
                        ));
                    }
                    let dogrulanmis_metin = dp
                    .kaynaklar
                    .get(&goreli_ak)
                    .ok_or_else(|| {
                        format!(
                            "`{} {}` paketindeki `{goreli_ak}` modülü doğrulanmış dosya ağacında bulunamadı.",
                            dp.kilit.kimlik, dp.kilit.surum
                        )
                    })
                    .and_then(|bytes| {
                        std::str::from_utf8(bytes).map(|s| s.to_string()).map_err(|e| {
                            format!(
                                "`{} {}` paketindeki `{goreli_ak}` geçerli UTF-8 değil: {e}",
                                dp.kilit.kimlik, dp.kilit.surum
                            )
                        })
                    })?;
                    let uid = format!("paket:{}@{}:{}", dp.kilit.kimlik, dp.kilit.surum, goreli_ak);
                    let nb = Baglam::Paket {
                        paket_kimlik: dp.kilit.kimlik.clone(),
                        paket_surum: dp.kilit.surum.to_string(),
                        paket_dir: dp.dizin.clone(),
                        manifest: dp.manifest.clone(),
                    };
                    (
                        uid,
                        canon_file,
                        Some(dogrulanmis_metin),
                        nb,
                        format!("{} ({goreli_ak})", dp.kilit.kimlik),
                    )
                } else if yerel_var {
                    let canon_root = std::fs::canonicalize(baglam.kok_dizini())
                        .map_err(|e| format!("Klasör çözümlenemedi: {e}"))?;
                    let canon_file = std::fs::canonicalize(&yerel_aday)
                        .map_err(|e| format!("`{}` okunamadı: {e}", yerel_aday.display()))?;
                    if !canon_file.starts_with(&canon_root) {
                        return Err(format!(
                            "Güvenlik hatası: `{mod_path}` modülü klasör sınırının dışına işaret ediyor."
                        ));
                    }
                    let uid = format!("yerel:{}", canon_file.display());
                    (
                        uid,
                        canon_file,
                        None,
                        baglam.clone(),
                        format!("{mod_path}.ak"),
                    )
                } else if *quoted {
                    return Err(format!(
                        "`{paket_adi}` paketi {} `kadir.toml` [bagimliliklar] içinde tanımlı değil.",
                        baglam.etiket()
                    ));
                } else {
                    return Err(format!(
                        "`{mod_path}` kütüphanesi için `{}` dosyası veya `kadir.toml` bağımlılığı bulunamadı.",
                        yerel_aday.display()
                    ));
                };

            if let Some(prev_uid) = alias_unit_map.get(&name.key)
                && prev_uid != &unit_id
            {
                return Err(format!(
                    "Modül adı çakışması: `{}` adı birden fazla farklı modül/paket için kullanılıyor.",
                    name.text
                ));
            }
            alias_unit_map.insert(name.key.clone(), unit_id.clone());
            visible_imports.insert(name.key.clone(), unit_id.clone());

            if let Some(pos) = visiting.iter().position(|(id, _)| id == &unit_id) {
                let mut chain: Vec<String> =
                    visiting[pos..].iter().map(|(_, n)| n.clone()).collect();
                chain.push(gosterim_adi);
                return Err(format!(
                    "Döngüsel modül bağımlılığı tespit edildi: {}",
                    chain.join(" -> ")
                ));
            }
            if visited.contains(&unit_id) {
                continue;
            }

            let mod_prog = if let Some(cached) = parsed_cache.get(&unit_id) {
                cached.clone()
            } else {
                let sm = if let Some(ref text) = dogrulanmis_kaynak {
                    kadir_diagnostics::SourceMap::new(
                        hedef_dosya.display().to_string(),
                        text.clone(),
                    )
                } else {
                    crate::read_source(&hedef_dosya)?
                };
                let parsed = kadir_syntax::parse(&sm.text);
                if crate::print_diags(&sm, &parsed.diagnostics) {
                    return Err(format!("`{gosterim_adi}` modülünde söz dizimi hatası var."));
                }
                parsed_cache.insert(unit_id.clone(), parsed.program.clone());
                parsed.program
            };

            visiting.push((unit_id.clone(), gosterim_adi.clone()));
            let child_visible = visit_program(
                &mod_prog,
                &yeni_baglam,
                dogrulanmis_paketler,
                paketler_ad_ile,
                visiting,
                visited,
                parsed_cache,
                out,
            )?;
            visiting.pop();
            visited.insert(unit_id.clone());

            out.push(ImportedModule {
                unit_id,
                alias_key: name.key.clone(),
                display_name: name.text.clone(),
                program: mod_prog,
                visible_imports: child_visible,
            });
        }
        Ok(visible_imports)
    }

    let root_visible = visit_program(
        root_prog,
        &kok_baglam,
        &dogrulanmis_paketler,
        &paketler_ad_ile,
        &mut visiting,
        &mut visited,
        &mut parsed_cache,
        &mut out,
    )?;

    Ok((out, root_visible))
}
