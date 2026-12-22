//! Aşama 9G: Manifest (`kadir.toml`) ve Kilit Dosyası (`kadir.lock`)
//! İşlem Günlüğü (Journal) ve Çökme Kurtarma Protokolü.

use crate::kilit::KilitDosyasi;
use crate::manifest::ManifestHata;
use std::io::Write;
use std::path::Path;

const ISLEM_DIZINI: &str = ".kadir_islem";
const GUNLUK_DOSYASI: &str = "gunluk.toml";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub enum IslemHataNoktasi {
    GunlukSonrasi,
    ManifestSonrasi,
}

fn sync_dosya_yaz(yol: &Path, icerik: &[u8]) -> Result<(), ManifestHata> {
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(yol)
        .map_err(|e| {
            ManifestHata::yeni(
                "K0480",
                None,
                format!("İşlem dosyası yazılamadı (`{}`): {e}", yol.display()),
            )
        })?;
    f.write_all(icerik).map_err(|e| {
        ManifestHata::yeni(
            "K0480",
            None,
            format!("İşlem dosyası yazılamadı (`{}`): {e}", yol.display()),
        )
    })?;
    f.flush().and_then(|()| f.sync_all()).map_err(|e| {
        ManifestHata::yeni(
            "K0480",
            None,
            format!(
                "İşlem dosyası diske eşitlenemedi (`{}`): {e}",
                yol.display()
            ),
        )
    })
}

fn dizin_esitle(dir: &Path) {
    if let Ok(d) = std::fs::File::open(dir) {
        let _ = d.sync_all();
    }
}

/// Önceki bir `kadir paket` işleminden yarım kalmış `.kadir_islem/gunluk.toml`
/// varsa güvenli yedeklerden geri yükleme yapar.
pub fn islem_kurtar(proje_dir: &Path) -> Result<Option<String>, ManifestHata> {
    let islem_dir = proje_dir.join(ISLEM_DIZINI);
    if !islem_dir.exists() {
        return Ok(None);
    }
    let gunluk_yolu = islem_dir.join(GUNLUK_DOSYASI);
    if !gunluk_yolu.is_file() {
        let _ = std::fs::remove_dir_all(&islem_dir);
        return Ok(None);
    }
    let gunluk_src = std::fs::read_to_string(&gunluk_yolu).map_err(|e| {
        ManifestHata::yeni(
            "K0481",
            None,
            format!("İşlem günlüğü okunamadı (`{}`): {e}", gunluk_yolu.display()),
        )
    })?;

    let mut durum = "";
    let mut kilit_vardi = false;
    for line in gunluk_src.lines() {
        let t = line.trim();
        if let Some(v) = t.strip_prefix("durum = ") {
            durum = v.trim_matches('"');
        } else if let Some(v) = t.strip_prefix("kilit_vardi = ") {
            kilit_vardi = v.trim() == "true";
        }
    }

    if durum == "tamamlandi" {
        let _ = std::fs::remove_dir_all(&islem_dir);
        return Ok(None);
    }

    // Yarım kalmış işlemi yedeklerden geri al (mevcut kadir.lock asla kaybolmaz)
    let man_yedek = islem_dir.join("kadir.toml.yedek");
    if man_yedek.is_file() {
        let bytes = std::fs::read(&man_yedek).map_err(|e| {
            ManifestHata::yeni("K0481", None, format!("Manifest yedeği okunamadı: {e}"))
        })?;
        let gecici = islem_dir.join("kadir.toml.geri");
        sync_dosya_yaz(&gecici, &bytes)?;
        std::fs::rename(&gecici, proje_dir.join("kadir.toml")).map_err(|e| {
            ManifestHata::yeni("K0481", None, format!("Manifest geri yüklenemedi: {e}"))
        })?;
    }

    let kilit_yolu = proje_dir.join("kadir.lock");
    let kilit_yedek = islem_dir.join("kadir.lock.yedek");
    if kilit_vardi {
        if !kilit_yedek.is_file() {
            return Err(ManifestHata::yeni(
                "K0481",
                None,
                "Yarım kalmış işlem kurtarılamadı: `kadir.lock.yedek` eksik.",
            ));
        }
        let bytes = std::fs::read(&kilit_yedek).map_err(|e| {
            ManifestHata::yeni("K0481", None, format!("Kilit yedeği okunamadı: {e}"))
        })?;
        let gecici = islem_dir.join("kadir.lock.geri");
        sync_dosya_yaz(&gecici, &bytes)?;
        std::fs::rename(&gecici, &kilit_yolu).map_err(|e| {
            ManifestHata::yeni(
                "K0481",
                None,
                format!("Kilit dosyası geri yüklenemedi: {e}"),
            )
        })?;
    } else if kilit_yolu.exists() {
        let _ = std::fs::remove_file(&kilit_yolu);
    }

    dizin_esitle(proje_dir);
    let _ = std::fs::remove_dir_all(&islem_dir);
    Ok(Some(
        "Yarım kalmış önceki paket işlemi tespit edildi; `kadir.toml` ve `kadir.lock` güvenli yedekten geri alındı.".into(),
    ))
}

/// Yeni `kadir.toml` ve `kadir.lock` dosyalarını işlem günlüğü ve yedekleme ile uygular.
pub fn islem_uygula(
    proje_dir: &Path,
    yeni_manifest: Option<&str>,
    yeni_kilit: &KilitDosyasi,
    test_hata_noktasi: Option<IslemHataNoktasi>,
) -> Result<Option<String>, ManifestHata> {
    let kurtarma_notu = islem_kurtar(proje_dir)?;

    let islem_dir = proje_dir.join(ISLEM_DIZINI);
    std::fs::create_dir_all(&islem_dir).map_err(|e| {
        ManifestHata::yeni(
            "K0480",
            None,
            format!(
                "İşlem dizini oluşturulamadı (`{}`): {e}",
                islem_dir.display()
            ),
        )
    })?;

    let toml_yolu = proje_dir.join("kadir.toml");
    let toml_yedek_bayt = std::fs::read(&toml_yolu).map_err(|e| {
        ManifestHata::yeni(
            "K0480",
            None,
            format!("`kadir.toml` okunamadı (`{}`): {e}", toml_yolu.display()),
        )
    })?;
    sync_dosya_yaz(&islem_dir.join("kadir.toml.yedek"), &toml_yedek_bayt)?;

    let kilit_yolu = proje_dir.join("kadir.lock");
    let kilit_vardi = kilit_yolu.is_file();
    if kilit_vardi {
        let kilit_yedek_bayt = std::fs::read(&kilit_yolu).map_err(|e| {
            ManifestHata::yeni(
                "K0480",
                None,
                format!("`kadir.lock` okunamadı (`{}`): {e}", kilit_yolu.display()),
            )
        })?;
        sync_dosya_yaz(&islem_dir.join("kadir.lock.yedek"), &kilit_yedek_bayt)?;
    }

    if let Some(m_str) = yeni_manifest {
        sync_dosya_yaz(&islem_dir.join("kadir.toml.yeni"), m_str.as_bytes())?;
    }
    let kilit_icerik = yeni_kilit.to_deterministic_string();
    sync_dosya_yaz(&islem_dir.join("kadir.lock.yeni"), kilit_icerik.as_bytes())?;

    let gunluk = format!("durum = \"uygulaniyor\"\nkilit_vardi = {kilit_vardi}\n");
    sync_dosya_yaz(&islem_dir.join(GUNLUK_DOSYASI), gunluk.as_bytes())?;
    dizin_esitle(&islem_dir);

    if matches!(test_hata_noktasi, Some(IslemHataNoktasi::GunlukSonrasi)) {
        return Err(ManifestHata::yeni(
            "K0482",
            None,
            "Simüle edilmiş işlem kesintisi (günlük yazımı sonrası).",
        ));
    }

    if yeni_manifest.is_some()
        && let Err(e) = std::fs::rename(islem_dir.join("kadir.toml.yeni"), &toml_yolu)
    {
        let _ = islem_kurtar(proje_dir);
        return Err(ManifestHata::yeni(
            "K0480",
            None,
            format!("`kadir.toml` güncellenemedi: {e}"),
        ));
    }

    if matches!(test_hata_noktasi, Some(IslemHataNoktasi::ManifestSonrasi)) {
        return Err(ManifestHata::yeni(
            "K0482",
            None,
            "Simüle edilmiş işlem kesintisi (`kadir.toml` sonrası, `kadir.lock` öncesi).",
        ));
    }

    if let Err(e) = std::fs::rename(islem_dir.join("kadir.lock.yeni"), &kilit_yolu) {
        let _ = islem_kurtar(proje_dir);
        return Err(ManifestHata::yeni(
            "K0480",
            None,
            format!("`kadir.lock` güncellenemedi: {e}"),
        ));
    }

    dizin_esitle(proje_dir);
    let _ = sync_dosya_yaz(
        &islem_dir.join(GUNLUK_DOSYASI),
        format!("durum = \"tamamlandi\"\nkilit_vardi = {kilit_vardi}\n").as_bytes(),
    );
    let _ = std::fs::remove_dir_all(&islem_dir);

    Ok(kurtarma_notu)
}
