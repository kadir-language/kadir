//! Aşama 9D — Katman 1: Platformdan bağımsız Canonical Tree Hash (`kadir-tree-v1`).
//!
//! Aynı dosya ağacı Linux, Windows ve macOS üzerinde aynı `agac_sha256` özetini üretir:
//! * Dosya sahibi, UID/GID, inode, mtime/ctime ve izin bitleri hesaba KATILMAZ.
//! * Boş dizinler (`Directory`) dahil edilir.
//! * Göreli yollar Unicode NFC normalizasyonuna ve UTF-8 bayt sırasına göre sıralanır.
//! * Tarama sırasında beklenmeyen symlink veya özel dosya görülürse derhal hata verir.

use crate::manifest::{ManifestHata, Sha256};
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::Path;
use unicode_normalization::UnicodeNormalization;

pub const TREE_FORMAT_TAG: &[u8] = b"kadir-tree-v1\n";

#[derive(Clone, Debug, PartialEq, Eq)]
enum AgacGirdisi {
    Dizin(String),
    Dosya {
        yol: String,
        boyut: u64,
        icerik_sha256: [u8; 32],
    },
}

impl AgacGirdisi {
    fn yol(&self) -> &str {
        match self {
            AgacGirdisi::Dizin(y) => y,
            AgacGirdisi::Dosya { yol, .. } => yol,
        }
    }
}

type DosyaOkumaSonucu = (u64, [u8; 32], Option<Vec<u8>>);

fn dosya_sha256_akis(path: &Path, sakla_bayt: bool) -> Result<DosyaOkumaSonucu, ManifestHata> {
    let mut f = std::fs::File::open(path).map_err(|e| {
        ManifestHata::yeni(
            "K0450",
            None,
            format!("Önbellek dosyası açılamadı (`{}`): {e}", path.display()),
        )
    })?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 16 * 1024];
    let mut total = 0u64;
    let mut saklanan = if sakla_bayt { Some(Vec::new()) } else { None };
    loop {
        let n = f.read(&mut buf).map_err(|e| {
            ManifestHata::yeni(
                "K0450",
                None,
                format!("Önbellek dosyası okunamadı (`{}`): {e}", path.display()),
            )
        })?;
        if n == 0 {
            break;
        }
        total = total
            .checked_add(n as u64)
            .ok_or_else(|| ManifestHata::yeni("K0446", None, "Dosya boyutu taşması."))?;
        hasher.update(&buf[..n]);
        if let Some(ref mut v) = saklanan {
            v.extend_from_slice(&buf[..n]);
        }
    }
    Ok((total, hasher.finalize_bytes(), saklanan))
}

fn kaynak_dosyasi_mi(rel: &str) -> bool {
    rel == "kadir.toml" || rel.ends_with(".ak")
}

fn dizini_tara(
    kok: &Path,
    gecerli: &Path,
    goreli_onek: &str,
    girdiler: &mut Vec<AgacGirdisi>,
    gorulen_kucuk: &mut HashSet<String>,
    mut kaynaklar: Option<&mut HashMap<String, Vec<u8>>>,
) -> Result<(), ManifestHata> {
    let rd = std::fs::read_dir(gecerli).map_err(|e| {
        ManifestHata::yeni(
            "K0450",
            None,
            format!("Dizin okunamadı (`{}`): {e}", gecerli.display()),
        )
    })?;
    let mut adlar: Vec<String> = Vec::new();
    for entry in rd {
        let ent = entry.map_err(|e| {
            ManifestHata::yeni("K0450", None, format!("Dizin girdisi okunamadı: {e}"))
        })?;
        let os_name = ent.file_name();
        let Some(name_str) = os_name.to_str() else {
            return Err(ManifestHata::yeni(
                "K0450",
                None,
                "Önbellekte geçersiz UTF-8 dosya adı tespit edildi.",
            ));
        };
        adlar.push(name_str.to_string());
    }
    adlar.sort();

    for ad in adlar {
        let tam = gecerli.join(&ad);
        let meta = std::fs::symlink_metadata(&tam).map_err(|e| {
            ManifestHata::yeni(
                "K0450",
                None,
                format!("Dosya bilgisi okunamadı (`{}`): {e}", tam.display()),
            )
        })?;
        let ft = meta.file_type();
        if ft.is_symlink() {
            return Err(ManifestHata::yeni(
                "K0451",
                None,
                format!(
                    "Güvenlik hatası: Paket önbelleğinde beklenmeyen sembolik bağlantı tespit edildi (`{}`).",
                    tam.display()
                ),
            ));
        }
        let nfc_ad: String = ad.nfc().collect();
        let rel = if goreli_onek.is_empty() {
            nfc_ad
        } else {
            format!("{goreli_onek}/{nfc_ad}")
        };
        let lower_key = rel.to_lowercase();
        if !gorulen_kucuk.insert(lower_key) {
            return Err(ManifestHata::yeni(
                "K0451",
                None,
                format!(
                    "Paket önbelleğinde büyük/küçük harf yol çakışması tespit edildi (`{rel}`)."
                ),
            ));
        }
        if ft.is_dir() {
            girdiler.push(AgacGirdisi::Dizin(rel.clone()));
            dizini_tara(
                kok,
                &tam,
                &rel,
                girdiler,
                gorulen_kucuk,
                kaynaklar.as_deref_mut(),
            )?;
        } else if ft.is_file() {
            let sakla = kaynaklar.is_some() && kaynak_dosyasi_mi(&rel);
            let (boyut, icerik_sha256, baytlar) = dosya_sha256_akis(&tam, sakla)?;
            if let (Some(map), Some(b)) = (kaynaklar.as_deref_mut(), baytlar) {
                map.insert(rel.clone(), b);
            }
            girdiler.push(AgacGirdisi::Dosya {
                yol: rel,
                boyut,
                icerik_sha256,
            });
        } else {
            return Err(ManifestHata::yeni(
                "K0451",
                None,
                format!(
                    "Güvenlik hatası: Paket önbelleğinde beklenmeyen özel dosya türü tespit edildi (`{}`).",
                    tam.display()
                ),
            ));
        }
    }
    let _ = kok;
    Ok(())
}

/// Bir paket klasörünün deterministik `kadir-tree-v1` SHA-256 özetini hesaplar.
#[allow(dead_code)]
pub fn agac_sha256_hesapla(kok: &Path) -> Result<String, ManifestHata> {
    agac_sha256_ic(kok, None)
}

/// TOCTOU penceresini kapatmak için `kadir-tree-v1` SHA-256 özetini hesaplarken
/// aynı tek okuma geçişinde `kadir.toml` ve `*.ak` kaynak baytlarını döndürür.
pub fn agac_sha256_ve_kaynaklari_hesapla(
    kok: &Path,
) -> Result<(String, HashMap<String, Vec<u8>>), ManifestHata> {
    let mut kaynaklar = HashMap::new();
    let ozet = agac_sha256_ic(kok, Some(&mut kaynaklar))?;
    Ok((ozet, kaynaklar))
}

fn agac_sha256_ic(
    kok: &Path,
    kaynaklar: Option<&mut HashMap<String, Vec<u8>>>,
) -> Result<String, ManifestHata> {
    let meta = std::fs::symlink_metadata(kok).map_err(|e| {
        ManifestHata::yeni(
            "K0450",
            None,
            format!("Paket klasörü okunamadı (`{}`): {e}", kok.display()),
        )
    })?;
    if meta.file_type().is_symlink() || !meta.file_type().is_dir() {
        return Err(ManifestHata::yeni(
            "K0451",
            None,
            format!("Paket kökü geçerli bir dizin değil (`{}`).", kok.display()),
        ));
    }

    let mut girdiler = Vec::new();
    let mut gorulen_kucuk = HashSet::new();
    dizini_tara(kok, kok, "", &mut girdiler, &mut gorulen_kucuk, kaynaklar)?;
    girdiler.sort_by(|a, b| a.yol().as_bytes().cmp(b.yol().as_bytes()));

    let mut hasher = Sha256::new();
    hasher.update(TREE_FORMAT_TAG);
    for g in &girdiler {
        match g {
            AgacGirdisi::Dizin(yol) => {
                hasher.update(b"D ");
                let yb = yol.as_bytes();
                hasher.update(&(yb.len() as u32).to_be_bytes());
                hasher.update(yb);
                hasher.update(b"\n");
            }
            AgacGirdisi::Dosya {
                yol,
                boyut,
                icerik_sha256,
            } => {
                hasher.update(b"F ");
                let yb = yol.as_bytes();
                hasher.update(&(yb.len() as u32).to_be_bytes());
                hasher.update(yb);
                hasher.update(&boyut.to_be_bytes());
                hasher.update(icerik_sha256);
                hasher.update(b"\n");
            }
        }
    }
    Ok(hasher.finalize_hex())
}
