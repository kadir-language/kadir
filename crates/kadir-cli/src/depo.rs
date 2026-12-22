//! Aşama 9E: Sıkı HTTPS Paket Deposu İstemcisi (`reqwest` + `rustls`),
//! İmzalı İndeks İndirici, Arşiv İndirici ve 9C `PaketKatalogu` Adaptörü.
//!
//! Güvenlik kuralları:
//! * Yalnızca `https://` kabul edilir; `http://` ve tüm yönlendirmeler reddedilir.
//! * TLS sertifika ve hostname doğrulaması daima açıktır (`danger_accept_invalid_*` YOKTUR).
//! * İndirme sınırları gerçek indirilen baytlar üzerinden sayılır (`Content-Length`'e güvenilmez).
//! * İmzası ve replay durumu doğrulanmayan indeks kataloga alınmaz.

use crate::arsiv::MAX_SIKISTIRILMIS_BAYT;
use crate::cozucu::{KatalogPaketi, PaketKatalogu};
use crate::imza::{
    GuvenKoku, ImzaliIndeks, imzali_indeks_ayristir, imzali_indeks_kaydet, indeks_imzasini_dogrula,
    replay_durumunu_denetle_ve_guncelle,
};
use crate::manifest::{BagimlilikKaynagi, Manifest, ManifestHata, validate_paket_adi};
use crate::onbellek::{onbellek_dogrula, paketi_onbellege_kur_dogrulamali};
use reqwest::Client;
use reqwest::redirect::Policy;
use std::collections::{BTreeMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

pub const DEFAULT_MAX_INDEKS_BAYT: u64 = 2 * 1024 * 1024; // 2 MB
pub const DEFAULT_BAGLANTI_ZAMAN_ASIMI_SN: u64 = 10;
pub const DEFAULT_ISTEK_ZAMAN_ASIMI_SN: u64 = 30;

static INDIRME_SAYAC: AtomicU64 = AtomicU64::new(1);

struct TmpDosyaTemizleyici(Option<PathBuf>);

impl Drop for TmpDosyaTemizleyici {
    fn drop(&mut self) {
        if let Some(ref p) = self.0 {
            let _ = std::fs::remove_file(p);
        }
    }
}

#[derive(Clone, Debug)]
pub struct DepoYapilandirma {
    pub temel_url: String,
    pub guven_koku: GuvenKoku,
    pub onbellek_koku: PathBuf,
    pub replay_koku: PathBuf,
    pub baglanti_zaman_asimi_sn: u64,
    pub istek_zaman_asimi_sn: u64,
    pub max_indeks_bayt: u64,
    /// Yalnızca yerel TLS test sunucusu kök sertifikası içindir.
    pub ozel_test_ca_pem: Option<Vec<u8>>,
}

impl DepoYapilandirma {
    #[allow(dead_code)]
    pub fn yeni(
        temel_url: impl Into<String>,
        guven_koku: GuvenKoku,
        onbellek_koku: PathBuf,
        replay_koku: PathBuf,
    ) -> Self {
        Self {
            temel_url: temel_url.into(),
            guven_koku,
            onbellek_koku,
            replay_koku,
            baglanti_zaman_asimi_sn: DEFAULT_BAGLANTI_ZAMAN_ASIMI_SN,
            istek_zaman_asimi_sn: DEFAULT_ISTEK_ZAMAN_ASIMI_SN,
            max_indeks_bayt: DEFAULT_MAX_INDEKS_BAYT,
            ozel_test_ca_pem: None,
        }
    }
}

#[allow(dead_code)]
pub struct DepoIstemcisi {
    cfg: DepoYapilandirma,
    client: Client,
}

impl DepoIstemcisi {
    #[allow(dead_code)]
    pub fn yeni(cfg: DepoYapilandirma) -> Result<Self, ManifestHata> {
        let base = cfg.temel_url.trim().trim_end_matches('/').to_string();
        if !base.starts_with("https://") {
            return Err(ManifestHata::yeni(
                "K0466",
                None,
                format!(
                    "Güvenlik hatası: Depo adresi `https://` ile başlamalıdır (`{}` reddedildi).",
                    cfg.temel_url
                ),
            ));
        }
        let mut builder = Client::builder()
            .https_only(true)
            .redirect(Policy::none())
            .connect_timeout(Duration::from_secs(cfg.baglanti_zaman_asimi_sn))
            .timeout(Duration::from_secs(cfg.istek_zaman_asimi_sn));

        if let Some(ref pem) = cfg.ozel_test_ca_pem {
            let cert = reqwest::Certificate::from_pem(pem).map_err(|e| {
                ManifestHata::yeni("K0466", None, format!("Test CA sertifikası geçersiz: {e}"))
            })?;
            builder = builder.add_root_certificate(cert);
        }

        let client = builder.build().map_err(|e| {
            ManifestHata::yeni("K0466", None, format!("HTTPS istemcisi başlatılamadı: {e}"))
        })?;
        Ok(Self {
            cfg: DepoYapilandirma {
                temel_url: base,
                ..cfg
            },
            client,
        })
    }

    async fn https_bytes_indir(
        &self,
        url: &str,
        max_bayt: u64,
        tur_etiketi: &str,
    ) -> Result<Vec<u8>, ManifestHata> {
        let mut res = self.client.get(url).send().await.map_err(|e| {
            if e.is_timeout() {
                ManifestHata::yeni(
                    "K0467",
                    None,
                    format!("{tur_etiketi} indirilirken zaman aşımı oluştu (`{url}`): {e}"),
                )
            } else {
                ManifestHata::yeni(
                    "K0467",
                    None,
                    format!("{tur_etiketi} için HTTPS bağlantısı başarısız (`{url}`): {e:?}"),
                )
            }
        })?;

        let status = res.status();
        if status.is_redirection() {
            return Err(ManifestHata::yeni(
                "K0466",
                None,
                format!(
                    "Güvenlik hatası: `{url}` adresi HTTP yönlendirmesi ({}) döndürdü; yönlendirmeler reddedildi.",
                    status.as_u16()
                ),
            ));
        }
        if status == reqwest::StatusCode::NOT_FOUND {
            return Err(ManifestHata::yeni(
                "K0468",
                None,
                format!("{tur_etiketi} depoda bulunamadı (HTTP 404): `{url}`."),
            ));
        }
        if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
            return Err(ManifestHata::yeni(
                "K0468",
                None,
                "Depo istek sınırına ulaşıldı (HTTP 429); daha sonra tekrar dene.".to_string(),
            ));
        }
        if !status.is_success() {
            return Err(ManifestHata::yeni(
                "K0468",
                None,
                format!(
                    "{tur_etiketi} indirilemedi (HTTP {}): `{url}`.",
                    status.as_u16()
                ),
            ));
        }

        let mut buf = Vec::new();
        while let Some(chunk) = res.chunk().await.map_err(|e| {
            ManifestHata::yeni(
                "K0467",
                None,
                format!("{tur_etiketi} indirilirken bağlantı kesildi: {e}"),
            )
        })? {
            let yeni_boyut = (buf.len() as u64)
                .checked_add(chunk.len() as u64)
                .ok_or_else(|| ManifestHata::yeni("K0446", None, "İndirme boyutu taşması."))?;
            if yeni_boyut > max_bayt {
                return Err(ManifestHata::yeni(
                    "K0446",
                    None,
                    format!("{tur_etiketi} boyutu indirme sınırını ({max_bayt} bayt) aştı."),
                ));
            }
            buf.extend_from_slice(&chunk);
        }
        Ok(buf)
    }

    async fn https_dosyaya_indir(
        &self,
        url: &str,
        hedef_tmp: &Path,
        max_bayt: u64,
    ) -> Result<(), ManifestHata> {
        let mut res = self.client.get(url).send().await.map_err(|e| {
            if e.is_timeout() {
                ManifestHata::yeni(
                    "K0467",
                    None,
                    format!("Paket arşivi indirilirken zaman aşımı (`{url}`): {e}"),
                )
            } else {
                ManifestHata::yeni(
                    "K0467",
                    None,
                    format!("Paket arşivi için HTTPS bağlantısı başarısız (`{url}`): {e}"),
                )
            }
        })?;
        let status = res.status();
        if status.is_redirection() {
            return Err(ManifestHata::yeni(
                "K0466",
                None,
                format!(
                    "Güvenlik hatası: Arşiv adresi yönlendirme ({}) döndürdü.",
                    status.as_u16()
                ),
            ));
        }
        if status == reqwest::StatusCode::NOT_FOUND {
            return Err(ManifestHata::yeni(
                "K0468",
                None,
                format!("Paket arşivi depoda bulunamadı (HTTP 404): `{url}`."),
            ));
        }
        if !status.is_success() {
            return Err(ManifestHata::yeni(
                "K0468",
                None,
                format!("Paket arşivi indirilemedi (HTTP {}).", status.as_u16()),
            ));
        }

        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(hedef_tmp)
            .map_err(|e| {
                ManifestHata::yeni(
                    "K0467",
                    None,
                    format!("Geçici arşiv dosyası açılamadı: {e}"),
                )
            })?;
        let mut toplam = 0u64;
        while let Some(chunk) = res.chunk().await.map_err(|e| {
            ManifestHata::yeni(
                "K0467",
                None,
                format!("Arşiv indirilirken bağlantı kesildi: {e}"),
            )
        })? {
            toplam = toplam
                .checked_add(chunk.len() as u64)
                .ok_or_else(|| ManifestHata::yeni("K0446", None, "İndirme boyutu taşması."))?;
            if toplam > max_bayt {
                return Err(ManifestHata::yeni(
                    "K0446",
                    None,
                    format!("Arşiv indirme boyutu sınırı ({max_bayt} bayt) aşıldı."),
                ));
            }
            f.write_all(&chunk).map_err(|e| {
                ManifestHata::yeni("K0467", None, format!("Geçici arşive yazılamadı: {e}"))
            })?;
        }
        f.flush().map_err(|e| {
            ManifestHata::yeni("K0467", None, format!("Geçici arşiv flush hatası: {e}"))
        })?;
        Ok(())
    }

    #[allow(dead_code)]
    pub async fn indeks_getir_ve_dogrula(
        &self,
        paket_adi: &str,
        simdi_unix_sn: u64,
    ) -> Result<ImzaliIndeks, ManifestHata> {
        if self.cfg.guven_koku.anahtarlar.is_empty() {
            return Err(ManifestHata::yeni(
                "K0460",
                None,
                "Güvenilen depo Ed25519 açık anahtarı yapılandırılmamış; bağlantı güvenlik gerekçesiyle reddedildi.",
            ));
        }
        let ad = validate_paket_adi(paket_adi, None)?;
        let json_url = format!("{}/indeks/{ad}.json", self.cfg.temel_url);
        let sig_url = format!("{}/indeks/{ad}.json.sig", self.cfg.temel_url);

        let ham_json = self
            .https_bytes_indir(&json_url, self.cfg.max_indeks_bayt, "Paket indeksi")
            .await?;
        let ham_sig = self
            .https_bytes_indir(&sig_url, 4096, "İndeks imzası")
            .await?;

        indeks_imzasini_dogrula(&self.cfg.guven_koku, &ad, &ham_json, &ham_sig)?;
        let indeks = imzali_indeks_ayristir(&ad, &ham_json, simdi_unix_sn)?;
        replay_durumunu_denetle_ve_guncelle(
            &self.cfg.replay_koku,
            &self.cfg.guven_koku.depo_kimligi,
            &indeks,
        )?;
        let indeks_onbellek_koku = self
            .cfg
            .onbellek_koku
            .parent()
            .unwrap_or(&self.cfg.onbellek_koku)
            .join("indeks_onbellek");
        imzali_indeks_kaydet(
            &indeks_onbellek_koku,
            &self.cfg.guven_koku.depo_kimligi,
            &ad,
            &ham_json,
            &ham_sig,
        )?;
        Ok(indeks)
    }

    #[allow(dead_code)]
    pub async fn paketi_indir_ve_kur(
        &self,
        kayit: &KatalogPaketi,
    ) -> Result<PathBuf, ManifestHata> {
        // Önbellekte zaten varsa doğrulayıp yeniden indirmeyi atla
        if let Ok(mevcut) = onbellek_dogrula(
            &self.cfg.onbellek_koku,
            &kayit.kimlik,
            &kayit.surum,
            &kayit.agac_sha256,
        ) {
            return Ok(mevcut);
        }

        let ad = validate_paket_adi(&kayit.ad, None)?;
        let arsiv_url = format!(
            "{}/paketler/{ad}/{}.tar.gz",
            self.cfg.temel_url, kayit.surum
        );

        std::fs::create_dir_all(&self.cfg.onbellek_koku).map_err(|e| {
            ManifestHata::yeni("K0453", None, format!("Önbellek kökü oluşturulamadı: {e}"))
        })?;
        let seq = INDIRME_SAYAC.fetch_add(1, Ordering::Relaxed);
        let tmp_arsiv = self.cfg.onbellek_koku.join(format!(
            ".indir_{ad}_{}.{}.{seq}.tar.gz.tmp",
            kayit.surum,
            std::process::id()
        ));
        let _temiz = TmpDosyaTemizleyici(Some(tmp_arsiv.clone()));

        self.https_dosyaya_indir(&arsiv_url, &tmp_arsiv, MAX_SIKISTIRILMIS_BAYT)
            .await?;

        let kayit_klon = kayit.clone();
        let dogrulayici = move |acilan_kok: &Path| -> Result<(), ManifestHata> {
            manifest_ve_indeks_tutarliligini_dogrula(acilan_kok, &kayit_klon)
        };

        paketi_onbellege_kur_dogrulamali(
            &self.cfg.onbellek_koku,
            &tmp_arsiv,
            &kayit.kimlik,
            &kayit.surum,
            &kayit.arsiv_sha256,
            &kayit.agac_sha256,
            Some(&dogrulayici),
        )
    }
}

/// Açılmış arşiv içindeki `kadir.toml` ile imzalı indeksteki metadata'nın birebir eşleştiğini doğrular.
pub fn manifest_ve_indeks_tutarliligini_dogrula(
    acilan_kok: &Path,
    kayit: &KatalogPaketi,
) -> Result<(), ManifestHata> {
    let man_yolu = acilan_kok.join("kadir.toml");
    let man_src = std::fs::read_to_string(&man_yolu).map_err(|e| {
        ManifestHata::yeni(
            "K0470",
            None,
            format!("Arşiv içinde geçerli `kadir.toml` okunamadı: {e}"),
        )
    })?;
    let man = Manifest::parse_and_validate(&man_src, Some(acilan_kok))?;
    if man.ad != kayit.ad {
        return Err(ManifestHata::yeni(
            "K0470",
            None,
            format!(
                "Manifest paket adı (`{}`) imzalı indeksteki adla (`{}`) uyuşmuyor.",
                man.ad, kayit.ad
            ),
        ));
    }
    if man.kimlik.as_deref() != Some(kayit.kimlik.as_str()) {
        return Err(ManifestHata::yeni(
            "K0470",
            None,
            format!(
                "Manifest paket kimliği (`{:?}`) imzalı indeksteki kimlikle (`{}`) uyuşmuyor.",
                man.kimlik, kayit.kimlik
            ),
        ));
    }
    if man.surum.cmp_precedence(&kayit.surum) != std::cmp::Ordering::Equal
        || man.surum.build != kayit.surum.build
    {
        return Err(ManifestHata::yeni(
            "K0470",
            None,
            format!(
                "Manifest sürümü (`{}`) imzalı indeksteki sürümle (`{}`) uyuşmuyor.",
                man.surum, kayit.surum
            ),
        ));
    }
    let idx_ks = kayit.kadir_surumu.as_ref().map(|k| k.ham.as_str());
    let man_ks = man.kadir_surumu.as_ref().map(|k| k.ham.as_str());
    if idx_ks != man_ks {
        return Err(ManifestHata::yeni(
            "K0470",
            None,
            format!(
                "Manifest `kadir_surumu` (`{man_ks:?}`) imzalı indekstekiyle (`{idx_ks:?}`) uyuşmuyor."
            ),
        ));
    }

    let mut man_deps: Vec<(String, String, String)> = Vec::new();
    for (da, spec) in &man.bagimliliklar {
        let BagimlilikKaynagi::Merkezi(ref ar) = spec.kaynak else {
            return Err(ManifestHata::yeni(
                "K0470",
                None,
                "Yayımlanmış paket arşivinde yerel `yol` bağımlılığı bulunamaz.",
            ));
        };
        man_deps.push((
            da.clone(),
            spec.kimlik.clone().unwrap_or_default(),
            ar.ham.clone(),
        ));
    }
    man_deps.sort();

    let mut idx_deps: Vec<(String, String, String)> = kayit
        .bagimliliklar
        .iter()
        .map(|d| {
            let dk = if man
                .bagimliliklar
                .get(&d.ad)
                .and_then(|s| s.kimlik.as_ref())
                .is_some()
            {
                d.kimlik.clone()
            } else {
                String::new()
            };
            (d.ad.clone(), dk, d.aralik.ham.clone())
        })
        .collect();
    idx_deps.sort();

    if man_deps != idx_deps {
        return Err(ManifestHata::yeni(
            "K0470",
            None,
            "Arşivdeki `kadir.toml` bağımlılıkları imzalı indeksteki bağımlılıklarla uyuşmuyor.",
        ));
    }
    Ok(())
}

/// 9C `PaketKatalogu` trait'ini yalnızca doğrulanmış imzalı indekslerle uygulayan katalog adaptörü.
#[allow(dead_code)]
#[derive(Default)]
pub struct ImzaliDepoKatalogu {
    paketler: BTreeMap<String, Vec<KatalogPaketi>>,
    ad_indeksi: BTreeMap<String, String>,
    gorulen_indeksler: HashSet<String>,
}

#[allow(dead_code)]
impl ImzaliDepoKatalogu {
    pub fn imzali_indeks_ekle(
        &mut self,
        indeks: &ImzaliIndeks,
        kaynak: &str,
    ) -> Result<(), ManifestHata> {
        if let Some(prev) = self.ad_indeksi.get(&indeks.ad)
            && prev != &indeks.kimlik
        {
            return Err(ManifestHata::yeni(
                "K0436",
                None,
                format!(
                    "`{}` paket adı hem `{prev}` hem `{}` kimlikleriyle eşleşemez.",
                    indeks.ad, indeks.kimlik
                ),
            ));
        }
        self.ad_indeksi
            .insert(indeks.ad.clone(), indeks.kimlik.clone());
        self.gorulen_indeksler.insert(indeks.kimlik.clone());
        self.paketler.insert(
            indeks.kimlik.clone(),
            indeks.katalog_paketlerine_donustur(kaynak),
        );
        Ok(())
    }
}

impl PaketKatalogu for ImzaliDepoKatalogu {
    fn adaylari_getir(&self, kimlik: &str) -> Result<Vec<KatalogPaketi>, ManifestHata> {
        Ok(self.paketler.get(kimlik).cloned().unwrap_or_default())
    }

    fn ad_ile_kimlik_bul(&self, ad: &str) -> Result<Option<String>, ManifestHata> {
        Ok(self.ad_indeksi.get(ad).cloned())
    }
}
