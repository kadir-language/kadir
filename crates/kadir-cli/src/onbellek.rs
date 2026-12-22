//! Aşama 9D — Katman 3: Yerel Paket Önbelleği, Atomik Kurulum ve Bütünlük Doğrulama API'si.
//!
//! Önbellek konumu: `$KADIR_HOME/önbellek/<kimlik>/<surum>/` (yoksa `$HOME/.kadir/önbellek/<kimlik>/<surum>/`).
//! Not: 9E imzalı indeks doğrulaması eklenene kadar beklenen `arsiv_sha256` ve `agac_sha256`
//! değerleri test kataloğu/kilit modelinden gelir; bu tek başına yayıncı kimliği kanıtı değildir.

use crate::agac_ozeti::{agac_sha256_hesapla, agac_sha256_ve_kaynaklari_hesapla};
use crate::arsiv::guvenli_targz_ac;
use crate::kilit::validate_sha256_hex;
use crate::manifest::{ManifestHata, SemVer, validate_paket_kimligi};
use std::fs::OpenOptions;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static GECICI_SAYAC: AtomicU64 = AtomicU64::new(1);

struct GeciciTemizleyici(Option<PathBuf>);

impl Drop for GeciciTemizleyici {
    fn drop(&mut self) {
        if let Some(ref p) = self.0 {
            let _ = std::fs::remove_dir_all(p);
        }
    }
}

struct KurulumKilidi(Option<PathBuf>);

impl Drop for KurulumKilidi {
    fn drop(&mut self) {
        if let Some(ref p) = self.0 {
            let _ = std::fs::remove_file(p);
        }
    }
}

#[allow(dead_code)]
pub fn onbellek_kok_dizini() -> Result<PathBuf, ManifestHata> {
    if let Ok(kh) = std::env::var("KADIR_HOME")
        && !kh.trim().is_empty()
    {
        return Ok(PathBuf::from(kh).join("önbellek"));
    }
    let home = std::env::var("HOME").map_err(|_| {
        ManifestHata::yeni(
            "K0453",
            None,
            "Önbellek dizini için `KADIR_HOME` veya `HOME` ortam değişkeni bulunamadı.",
        )
    })?;
    Ok(PathBuf::from(home).join(".kadir").join("önbellek"))
}

pub fn paket_onbellek_yolu(
    onbellek_koku: &Path,
    kimlik: &str,
    surum: &SemVer,
) -> Result<PathBuf, ManifestHata> {
    let gecerli_kimlik = validate_paket_kimligi(kimlik, None)?;
    let surum_str = surum.to_string();
    if surum_str.contains('/') || surum_str.contains('\\') || surum_str.contains("..") {
        return Err(ManifestHata::yeni(
            "K0453",
            None,
            format!("Geçersiz sürüm dizin adı (`{surum_str}`)."),
        ));
    }
    Ok(onbellek_koku.join(gecerli_kimlik).join(surum_str))
}

/// Önbellekteki bir paketin bütünlüğünü `kadir-tree-v1` `agac_sha256` ile doğrular
/// ve TOCTOU riskini önlemek için doğrulanmış kaynak baytlarını aynı geçişte döndürür.
pub fn onbellek_dogrula_ve_oku(
    onbellek_koku: &Path,
    kimlik: &str,
    surum: &SemVer,
    beklenen_agac_sha256: &str,
) -> Result<(PathBuf, std::collections::HashMap<String, Vec<u8>>), ManifestHata> {
    let beklenen = validate_sha256_hex(beklenen_agac_sha256, "agac_sha256", None)?;
    let hedef = paket_onbellek_yolu(onbellek_koku, kimlik, surum)?;
    if !hedef.exists() {
        return Err(ManifestHata::yeni(
            "K0454",
            None,
            format!(
                "`{kimlik} {surum}` paketi önbellekte bulunamadı (`{}`). Kurmak için `kadir paket kur` çalıştır.",
                hedef.display()
            ),
        ));
    }
    let (gercek, kaynaklar) = agac_sha256_ve_kaynaklari_hesapla(&hedef)?;
    if gercek != beklenen {
        return Err(ManifestHata::yeni(
            "K0452",
            None,
            format!(
                "`{kimlik} {surum}` paketinin önbellek bütünlüğü bozulmuş (beklenen `{beklenen}`, gerçek `{gercek}`). Paketi yeniden kurmak için `kadir paket kur` çalıştır."
            ),
        ));
    }
    Ok((hedef, kaynaklar))
}

/// Önbellekteki bir paketin bütünlüğünü `kadir-tree-v1` `agac_sha256` ile doğrular.
/// 9F'de derleyici paket modüllerini yüklemeden önce bağımsız olarak çağrılır.
#[allow(dead_code)]
pub fn onbellek_dogrula(
    onbellek_koku: &Path,
    kimlik: &str,
    surum: &SemVer,
    beklenen_agac_sha256: &str,
) -> Result<PathBuf, ManifestHata> {
    let beklenen = validate_sha256_hex(beklenen_agac_sha256, "agac_sha256", None)?;
    let hedef = paket_onbellek_yolu(onbellek_koku, kimlik, surum)?;
    if !hedef.exists() {
        return Err(ManifestHata::yeni(
            "K0454",
            None,
            format!(
                "`{kimlik} {surum}` paketi önbellekte bulunamadı (`{}`). Kurmak için `kadir paket kur` çalıştır.",
                hedef.display()
            ),
        ));
    }
    let gercek = agac_sha256_hesapla(&hedef)?;
    if gercek != beklenen {
        return Err(ManifestHata::yeni(
            "K0452",
            None,
            format!(
                "`{kimlik} {surum}` paketinin önbellek bütünlüğü bozulmuş (beklenen `{beklenen}`, gerçek `{gercek}`). Paketi yeniden kurmak için `kadir paket kur` çalıştır."
            ),
        ));
    }
    Ok(hedef)
}

/// `.tar.gz` paketini güvenli geçici dizinde açar, `arsiv_sha256`, `agac_sha256` ve isteğe bağlı
/// içerik doğrulayıcıyı (örn. manifest-indeks tutarlılığı) çalıştırdıktan sonra atomik önbelleğe taşır.
#[allow(dead_code)]
pub fn paketi_onbellege_kur(
    onbellek_koku: &Path,
    arsiv_yolu: &Path,
    kimlik: &str,
    surum: &SemVer,
    beklenen_arsiv_sha256: &str,
    beklenen_agac_sha256: &str,
) -> Result<PathBuf, ManifestHata> {
    paketi_onbellege_kur_dogrulamali(
        onbellek_koku,
        arsiv_yolu,
        kimlik,
        surum,
        beklenen_arsiv_sha256,
        beklenen_agac_sha256,
        None,
    )
}

pub type IcerikDogrulayici<'a> = &'a dyn Fn(&Path) -> Result<(), ManifestHata>;

#[allow(dead_code)]
pub fn paketi_onbellege_kur_dogrulamali(
    onbellek_koku: &Path,
    arsiv_yolu: &Path,
    kimlik: &str,
    surum: &SemVer,
    beklenen_arsiv_sha256: &str,
    beklenen_agac_sha256: &str,
    icerik_dogrulayici: Option<IcerikDogrulayici<'_>>,
) -> Result<PathBuf, ManifestHata> {
    let beklenen_agac = validate_sha256_hex(beklenen_agac_sha256, "agac_sha256", None)?;
    let hedef = paket_onbellek_yolu(onbellek_koku, kimlik, surum)?;
    let ust_dizin = hedef
        .parent()
        .ok_or_else(|| ManifestHata::yeni("K0453", None, "Geçersiz önbellek hedefi."))?;
    std::fs::create_dir_all(ust_dizin).map_err(|e| {
        ManifestHata::yeni(
            "K0453",
            None,
            format!("Önbellek üst dizini oluşturulamadı: {e}"),
        )
    })?;

    // Eşzamanlı kurulum kilidi (atomik create_new)
    let kilit_yolu = ust_dizin.join(format!(".{surum}.kurulum.kilit"));
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&kilit_yolu)
        .map_err(|e| {
            ManifestHata::yeni(
                "K0455",
                None,
                format!(
                    "`{kimlik} {surum}` için başka bir kurulum işlemi sürüyor olabilir (`{}`): {e}",
                    kilit_yolu.display()
                ),
            )
        })?;
    let _kilit = KurulumKilidi(Some(kilit_yolu));

    // Hedefte zaten varsa doğrula (sağlamsa gereksiz kopya yapma; bozuksa hata ver!)
    if hedef.exists() {
        return onbellek_dogrula(onbellek_koku, kimlik, surum, &beklenen_agac);
    }

    // Aynı dosya sisteminde tahmin edilemez geçici açma klasörü
    let seq = GECICI_SAYAC.fetch_add(1, Ordering::Relaxed);
    let gecici_dir = ust_dizin.join(format!(".tmp.{surum}.{}.{seq}", std::process::id()));
    std::fs::create_dir(&gecici_dir).map_err(|e| {
        ManifestHata::yeni(
            "K0453",
            None,
            format!("Geçici açma dizini oluşturulamadı: {e}"),
        )
    })?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&gecici_dir, std::fs::Permissions::from_mode(0o700));
    }
    let mut temizleyici = GeciciTemizleyici(Some(gecici_dir.clone()));

    guvenli_targz_ac(arsiv_yolu, beklenen_arsiv_sha256, &gecici_dir)?;

    let gercek_agac = agac_sha256_hesapla(&gecici_dir)?;
    if gercek_agac != beklenen_agac {
        return Err(ManifestHata::yeni(
            "K0449",
            None,
            format!(
                "Paket dosya ağacı SHA-256 doğrulaması başarısız (beklenen `{beklenen_agac}`, gerçek `{gercek_agac}`)."
            ),
        ));
    }

    if let Some(dogrula_fn) = icerik_dogrulayici {
        dogrula_fn(&gecici_dir)?;
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&gecici_dir, std::fs::Permissions::from_mode(0o755));
    }

    std::fs::rename(&gecici_dir, &hedef).map_err(|e| {
        ManifestHata::yeni(
            "K0453",
            None,
            format!(
                "Doğrulanmış paket önbelleğe taşınamadı (`{}`): {e}",
                hedef.display()
            ),
        )
    })?;
    temizleyici.0 = None;
    Ok(hedef)
}
