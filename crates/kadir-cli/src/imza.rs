//! Aşama 9E: Ed25519 İmzalı Depo İndeksi Doğrulama, Güven Kökü, Katı JSON Şeması ve Replay Koruması.

use crate::arsiv::MAX_SIKISTIRILMIS_BAYT;
use crate::cozucu::{KatalogBagimliligi, KatalogPaketi};
use crate::kilit::validate_sha256_hex;
use crate::manifest::{
    ManifestHata, SemVer, SurumAraligi, parse_semver, parse_surum_araligi, sha256_hex,
    validate_paket_adi, validate_paket_kimligi,
};
use ring::signature::{ED25519, UnparsedPublicKey};
use std::collections::{BTreeMap, HashSet};
use std::io::Write;
use std::path::Path;

pub const INDEKS_BICIM_SURUMU: u32 = 1;
pub const SAAT_TOLERANSI_SN: u64 = 300;

#[derive(Clone, Debug)]
pub struct DepoAnahtari {
    #[allow(dead_code)]
    pub kid: String,
    pub acik_anahtar: [u8; 32],
    pub iptal_edildi: bool,
}

#[derive(Clone, Debug)]
pub struct GuvenKoku {
    pub depo_kimligi: String,
    pub anahtarlar: BTreeMap<String, DepoAnahtari>,
}

impl GuvenKoku {
    /// Üretim güven kökü: gerçek depo anahtarı belirlenene kadar boş döner (fail-closed).
    #[allow(dead_code)]
    pub fn uretim_varsayilani() -> Self {
        Self {
            depo_kimligi: "merkezi".into(),
            anahtarlar: BTreeMap::new(),
        }
    }

    #[allow(dead_code)]
    pub fn yeni(depo_kimligi: impl Into<String>) -> Self {
        Self {
            depo_kimligi: depo_kimligi.into(),
            anahtarlar: BTreeMap::new(),
        }
    }

    #[allow(dead_code)]
    pub fn anahtar_ekle(
        &mut self,
        kid: impl Into<String>,
        acik_anahtar: [u8; 32],
        iptal_edildi: bool,
    ) {
        let k = kid.into();
        self.anahtarlar.insert(
            k.clone(),
            DepoAnahtari {
                kid: k,
                acik_anahtar,
                iptal_edildi,
            },
        );
    }
}

#[derive(Clone, Debug)]
pub struct ImzaZarfi {
    pub kid: String,
    pub imza_baytlari: [u8; 64],
}

#[derive(Clone, Debug)]
pub struct IndeksSurumKaydi {
    pub surum: SemVer,
    pub kaldirildi: bool,
    pub kadir_surumu: Option<SurumAraligi>,
    pub arsiv_sha256: String,
    pub agac_sha256: String,
    #[allow(dead_code)]
    pub arsiv_boyutu: u64,
    pub bagimliliklar: Vec<KatalogBagimliligi>,
}

#[derive(Clone, Debug)]
pub struct ImzaliIndeks {
    #[allow(dead_code)]
    pub bicim_surumu: u32,
    pub ad: String,
    pub kimlik: String,
    pub indeks_surumu: u64,
    #[allow(dead_code)]
    pub olusturulma_zamani: u64,
    #[allow(dead_code)]
    pub gecerlilik_sonu: u64,
    pub surumler: Vec<IndeksSurumKaydi>,
    pub indeks_sha256: String,
}

impl ImzaliIndeks {
    pub fn katalog_paketlerine_donustur(&self, kaynak: &str) -> Vec<KatalogPaketi> {
        self.surumler
            .iter()
            .map(|s| KatalogPaketi {
                ad: self.ad.clone(),
                kimlik: self.kimlik.clone(),
                surum: s.surum.clone(),
                kaynak: kaynak.to_string(),
                kadir_surumu: s.kadir_surumu.clone(),
                kaldirildi: s.kaldirildi,
                arsiv_sha256: s.arsiv_sha256.clone(),
                agac_sha256: s.agac_sha256.clone(),
                bagimliliklar: s.bagimliliklar.clone(),
            })
            .collect()
    }
}

/// Alan bağlama (domain separation) ile imzalanacak tam mesaj baytlarını üretir.
pub fn imza_mesaji_olustur(depo_kimligi: &str, paket_adi: &str, ham_json: &[u8]) -> Vec<u8> {
    let mut msg = Vec::with_capacity(32 + depo_kimligi.len() + paket_adi.len() + ham_json.len());
    msg.extend_from_slice(b"kadir-indeks-imza-v1\0");
    msg.extend_from_slice(depo_kimligi.as_bytes());
    msg.push(0);
    msg.extend_from_slice(paket_adi.as_bytes());
    msg.push(0);
    msg.extend_from_slice(ham_json);
    msg
}

pub fn hex_decode_fixed<const N: usize>(hex: &str, alan: &str) -> Result<[u8; N], ManifestHata> {
    let t = hex.trim();
    if t.len() != N * 2 {
        return Err(ManifestHata::yeni(
            "K0462",
            None,
            format!(
                "`{alan}` uzunluğu geçersiz (beklenen {} hex karakter, gelen {}).",
                N * 2,
                t.len()
            ),
        ));
    }
    let mut out = [0u8; N];
    for i in 0..N {
        let byte_str = &t[i * 2..i * 2 + 2];
        out[i] = u8::from_str_radix(byte_str, 16).map_err(|_| {
            ManifestHata::yeni(
                "K0462",
                None,
                format!("`{alan}` geçersiz hexadecimal karakter içeriyor."),
            )
        })?;
    }
    Ok(out)
}

pub fn imza_zarfi_ayristir(ham_sig: &[u8]) -> Result<ImzaZarfi, ManifestHata> {
    let v: serde_json::Value = serde_json::from_slice(ham_sig)
        .map_err(|e| ManifestHata::yeni("K0462", None, format!("İmza dosyası bozuk JSON: {e}")))?;
    let Some(obj) = v.as_object() else {
        return Err(ManifestHata::yeni(
            "K0462",
            None,
            "İmza dosyası JSON nesnesi olmalıdır.",
        ));
    };
    let kid = obj
        .get("kid")
        .and_then(|x| x.as_str())
        .ok_or_else(|| ManifestHata::yeni("K0462", None, "İmza dosyasında `kid` alanı eksik."))?
        .trim()
        .to_string();
    let imza_hex = obj
        .get("imza_hex")
        .and_then(|x| x.as_str())
        .ok_or_else(|| {
            ManifestHata::yeni("K0462", None, "İmza dosyasında `imza_hex` alanı eksik.")
        })?;
    let imza_baytlari = hex_decode_fixed::<64>(imza_hex, "imza_hex")?;
    Ok(ImzaZarfi { kid, imza_baytlari })
}

/// Ham indeks baytlarını yeniden serileştirmeden doğrudan Ed25519 ile doğrular.
pub fn indeks_imzasini_dogrula(
    guven_koku: &GuvenKoku,
    paket_adi: &str,
    ham_json: &[u8],
    ham_sig: &[u8],
) -> Result<(), ManifestHata> {
    if guven_koku.anahtarlar.is_empty() {
        return Err(ManifestHata::yeni(
            "K0460",
            None,
            "Güvenilen depo Ed25519 açık anahtarı yapılandırılmamış; bağlantı güvenlik gerekçesiyle reddedildi.",
        ));
    }
    let zarf = imza_zarfi_ayristir(ham_sig)?;
    let Some(anahtar) = guven_koku.anahtarlar.get(&zarf.kid) else {
        return Err(ManifestHata::yeni(
            "K0461",
            None,
            format!("Bilinmeyen depo imza anahtarı (`kid`: `{}`).", zarf.kid),
        ));
    };
    if anahtar.iptal_edildi {
        return Err(ManifestHata::yeni(
            "K0461",
            None,
            format!("İptal edilmiş depo imza anahtarı (`kid`: `{}`).", zarf.kid),
        ));
    }
    let msg = imza_mesaji_olustur(&guven_koku.depo_kimligi, paket_adi, ham_json);
    let pk = UnparsedPublicKey::new(&ED25519, &anahtar.acik_anahtar);
    pk.verify(&msg, &zarf.imza_baytlari).map_err(|_| {
        ManifestHata::yeni(
            "K0463",
            None,
            format!("`{paket_adi}` paketi için Ed25519 indeks imzası doğrulanamadı."),
        )
    })
}

/// `serde_json` yinelenen anahtarları sessizce ezdiği için ham JSON içinde aynı nesne düzeyinde
/// yinelenen anahtar olup olmadığını doğrular.
fn json_yinelenen_anahtar_denetle(raw: &str) -> Result<(), ManifestHata> {
    let bytes = raw.as_bytes();
    let mut i = 0usize;
    enum JsonScope {
        Obj(HashSet<String>, bool),
        Arr,
    }
    let mut stack: Vec<JsonScope> = Vec::new();

    let parse_str = |pos: &mut usize| -> Result<String, ManifestHata> {
        *pos += 1; // skip '"'
        let mut s = String::new();
        while *pos < bytes.len() {
            let b = bytes[*pos];
            if b == b'\\' {
                *pos += 1;
                if *pos >= bytes.len() {
                    return Err(ManifestHata::yeni("K0465", None, "Bozuk JSON metni."));
                }
                s.push(bytes[*pos] as char);
                *pos += 1;
                continue;
            }
            if b == b'"' {
                *pos += 1;
                return Ok(s);
            }
            s.push(b as char);
            *pos += 1;
        }
        Err(ManifestHata::yeni("K0465", None, "Kapanmamış JSON metni."))
    };

    while i < bytes.len() {
        match bytes[i] {
            b' ' | b'\t' | b'\r' | b'\n' => i += 1,
            b'{' => {
                stack.push(JsonScope::Obj(HashSet::new(), true));
                i += 1;
            }
            b'}' => {
                stack.pop();
                i += 1;
            }
            b'[' => {
                stack.push(JsonScope::Arr);
                i += 1;
            }
            b']' => {
                stack.pop();
                i += 1;
            }
            b',' => {
                if let Some(JsonScope::Obj(_, expect_k)) = stack.last_mut() {
                    *expect_k = true;
                }
                i += 1;
            }
            b':' => {
                if let Some(JsonScope::Obj(_, expect_k)) = stack.last_mut() {
                    *expect_k = false;
                }
                i += 1;
            }
            b'"' => {
                let is_key = matches!(stack.last(), Some(JsonScope::Obj(_, true)));
                let s = parse_str(&mut i)?;
                if is_key
                    && let Some(JsonScope::Obj(keys, _)) = stack.last_mut()
                    && !keys.insert(s.clone())
                {
                    return Err(ManifestHata::yeni(
                        "K0465",
                        None,
                        format!("İndeks JSON içinde yinelenen anahtar: `{s}`."),
                    ));
                }
            }
            _ => i += 1,
        }
    }
    Ok(())
}

/// İmzası doğrulanmış ham indeks JSON'unu katı şemayla ayrıştırır.
pub fn imzali_indeks_ayristir(
    beklenen_paket_adi: &str,
    ham_json: &[u8],
    simdi_unix_sn: u64,
) -> Result<ImzaliIndeks, ManifestHata> {
    let raw_str = std::str::from_utf8(ham_json)
        .map_err(|_| ManifestHata::yeni("K0465", None, "İndeks geçerli UTF-8 değil."))?;
    json_yinelenen_anahtar_denetle(raw_str)?;

    let v: serde_json::Value = serde_json::from_str(raw_str)
        .map_err(|e| ManifestHata::yeni("K0465", None, format!("Bozuk indeks JSON: {e}")))?;
    let obj = v
        .as_object()
        .ok_or_else(|| ManifestHata::yeni("K0465", None, "İndeks kökü JSON nesnesi olmalıdır."))?;

    for k in obj.keys() {
        if !matches!(
            k.as_str(),
            "bicim_surumu"
                | "ad"
                | "kimlik"
                | "indeks_surumu"
                | "olusturulma_zamani"
                | "gecerlilik_sonu"
                | "surumler"
        ) {
            return Err(ManifestHata::yeni(
                "K0465",
                None,
                format!("İndeks JSON içinde bilinmeyen alan: `{k}`."),
            ));
        }
    }

    let bicim_surumu = obj
        .get("bicim_surumu")
        .and_then(|x| x.as_u64())
        .ok_or_else(|| ManifestHata::yeni("K0465", None, "`bicim_surumu` eksik."))?
        as u32;
    if bicim_surumu != INDEKS_BICIM_SURUMU {
        return Err(ManifestHata::yeni(
            "K0465",
            None,
            format!("Desteklenmeyen indeks biçim sürümü: {bicim_surumu}."),
        ));
    }

    let ad_raw = obj
        .get("ad")
        .and_then(|x| x.as_str())
        .ok_or_else(|| ManifestHata::yeni("K0465", None, "İndekste `ad` eksik."))?;
    let ad = validate_paket_adi(ad_raw, None)?;
    if ad != beklenen_paket_adi {
        return Err(ManifestHata::yeni(
            "K0465",
            None,
            format!("İndeks paket adı uyuşmazlığı: beklenen `{beklenen_paket_adi}`, gelen `{ad}`."),
        ));
    }
    let kimlik_raw = obj
        .get("kimlik")
        .and_then(|x| x.as_str())
        .ok_or_else(|| ManifestHata::yeni("K0465", None, "İndekste `kimlik` eksik."))?;
    let kimlik = validate_paket_kimligi(kimlik_raw, None)?;

    let indeks_surumu = obj
        .get("indeks_surumu")
        .and_then(|x| x.as_u64())
        .ok_or_else(|| ManifestHata::yeni("K0465", None, "`indeks_surumu` eksik veya negatif."))?;
    let olusturulma_zamani = obj
        .get("olusturulma_zamani")
        .and_then(|x| x.as_u64())
        .ok_or_else(|| {
            ManifestHata::yeni("K0465", None, "`olusturulma_zamani` eksik veya geçersiz.")
        })?;
    let gecerlilik_sonu = obj
        .get("gecerlilik_sonu")
        .and_then(|x| x.as_u64())
        .ok_or_else(|| {
            ManifestHata::yeni("K0465", None, "`gecerlilik_sonu` eksik veya geçersiz.")
        })?;

    if gecerlilik_sonu < olusturulma_zamani {
        return Err(ManifestHata::yeni(
            "K0465",
            None,
            "İndeks `gecerlilik_sonu`, `olusturulma_zamani`'ndan küçük olamaz.",
        ));
    }
    if simdi_unix_sn > gecerlilik_sonu {
        return Err(ManifestHata::yeni(
            "K0465",
            None,
            format!("`{ad}` paket indeksinin geçerlilik süresi dolmuş."),
        ));
    }
    if olusturulma_zamani > simdi_unix_sn.saturating_add(SAAT_TOLERANSI_SN) {
        return Err(ManifestHata::yeni(
            "K0465",
            None,
            format!("`{ad}` paket indeksi gelecek bir zaman damgası taşıyor."),
        ));
    }

    let surumler_arr = obj
        .get("surumler")
        .and_then(|x| x.as_array())
        .ok_or_else(|| ManifestHata::yeni("K0465", None, "`surumler` dizisi eksik."))?;

    let mut surumler = Vec::with_capacity(surumler_arr.len());
    let mut gorulen_surumler: Vec<SemVer> = Vec::new();
    for item in surumler_arr {
        let so = item.as_object().ok_or_else(|| {
            ManifestHata::yeni("K0465", None, "Sürüm kaydı JSON nesnesi olmalıdır.")
        })?;
        for k in so.keys() {
            if !matches!(
                k.as_str(),
                "surum"
                    | "kaldirildi"
                    | "kadir_surumu"
                    | "arsiv_sha256"
                    | "agac_sha256"
                    | "arsiv_boyutu"
                    | "bagimliliklar"
            ) {
                return Err(ManifestHata::yeni(
                    "K0465",
                    None,
                    format!("Sürüm kaydında bilinmeyen alan: `{k}`."),
                ));
            }
        }
        let s_raw = so
            .get("surum")
            .and_then(|x| x.as_str())
            .ok_or_else(|| ManifestHata::yeni("K0465", None, "Sürüm kaydında `surum` eksik."))?;
        let surum = parse_semver(s_raw, None)?;
        if gorulen_surumler
            .iter()
            .any(|g| g.cmp_precedence(&surum) == std::cmp::Ordering::Equal)
        {
            return Err(ManifestHata::yeni(
                "K0465",
                None,
                format!("İndekste aynı SemVer önceliğine sahip yinelenen sürüm: `{surum}`."),
            ));
        }
        gorulen_surumler.push(surum.clone());

        let kaldirildi = so
            .get("kaldirildi")
            .and_then(|x| x.as_bool())
            .ok_or_else(|| ManifestHata::yeni("K0465", None, "`kaldirildi` bool olmalıdır."))?;
        let kadir_surumu = match so.get("kadir_surumu") {
            Some(serde_json::Value::Null) | None => None,
            Some(serde_json::Value::String(ks)) => Some(parse_surum_araligi(ks, None)?),
            Some(_) => {
                return Err(ManifestHata::yeni(
                    "K0465",
                    None,
                    "`kadir_surumu` metin veya null olmalıdır.",
                ));
            }
        };
        let arsiv_sha256 = validate_sha256_hex(
            so.get("arsiv_sha256")
                .and_then(|x| x.as_str())
                .ok_or_else(|| ManifestHata::yeni("K0465", None, "`arsiv_sha256` eksik."))?,
            "arsiv_sha256",
            None,
        )?;
        let agac_sha256 = validate_sha256_hex(
            so.get("agac_sha256")
                .and_then(|x| x.as_str())
                .ok_or_else(|| ManifestHata::yeni("K0465", None, "`agac_sha256` eksik."))?,
            "agac_sha256",
            None,
        )?;
        let arsiv_boyutu = so
            .get("arsiv_boyutu")
            .and_then(|x| x.as_u64())
            .ok_or_else(|| {
                ManifestHata::yeni(
                    "K0465",
                    None,
                    "`arsiv_boyutu` negatif olmayan tam sayı olmalı.",
                )
            })?;
        if arsiv_boyutu > MAX_SIKISTIRILMIS_BAYT {
            return Err(ManifestHata::yeni(
                "K0446",
                None,
                format!(
                    "İndeksteki arşiv boyutu ({arsiv_boyutu}) sınırı ({MAX_SIKISTIRILMIS_BAYT}) aşıyor."
                ),
            ));
        }

        let deps_arr = so
            .get("bagimliliklar")
            .and_then(|x| x.as_array())
            .ok_or_else(|| ManifestHata::yeni("K0465", None, "`bagimliliklar` dizisi eksik."))?;
        let mut bagimliliklar = Vec::with_capacity(deps_arr.len());
        for d in deps_arr {
            let dobj = d
                .as_object()
                .ok_or_else(|| ManifestHata::yeni("K0465", None, "Bağımlılık nesnesi geçersiz."))?;
            let da = validate_paket_adi(
                dobj.get("ad")
                    .and_then(|x| x.as_str())
                    .ok_or_else(|| ManifestHata::yeni("K0465", None, "Bağımlılık `ad` eksik."))?,
                None,
            )?;
            let dk = validate_paket_kimligi(
                dobj.get("kimlik").and_then(|x| x.as_str()).ok_or_else(|| {
                    ManifestHata::yeni("K0465", None, "Bağımlılık `kimlik` eksik.")
                })?,
                None,
            )?;
            let dr = parse_surum_araligi(
                dobj.get("aralik").and_then(|x| x.as_str()).ok_or_else(|| {
                    ManifestHata::yeni("K0465", None, "Bağımlılık `aralik` eksik.")
                })?,
                None,
            )?;
            bagimliliklar.push(KatalogBagimliligi {
                ad: da,
                kimlik: dk,
                aralik: dr,
            });
        }

        surumler.push(IndeksSurumKaydi {
            surum,
            kaldirildi,
            kadir_surumu,
            arsiv_sha256,
            agac_sha256,
            arsiv_boyutu,
            bagimliliklar,
        });
    }

    Ok(ImzaliIndeks {
        bicim_surumu,
        ad,
        kimlik,
        indeks_surumu,
        olusturulma_zamani,
        gecerlilik_sonu,
        surumler,
        indeks_sha256: sha256_hex(ham_json),
    })
}

/// Replay koruması: depo kimliği + paket kimliği bazında son kabul edilen indeks sürümü ve özeti.
/// Not: Yerel önbellek tamamen silinirse yazılımsal anti-rollback garantisi sıfırlanır.
pub fn replay_durumunu_denetle_ve_guncelle(
    replay_koku: &Path,
    depo_kimligi: &str,
    indeks: &ImzaliIndeks,
) -> Result<(), ManifestHata> {
    let klasor = replay_koku.join(depo_kimligi);
    std::fs::create_dir_all(&klasor).map_err(|e| {
        ManifestHata::yeni(
            "K0464",
            None,
            format!("Replay durum klasörü oluşturulamadı: {e}"),
        )
    })?;
    let dosya = klasor.join(format!("{}.json", indeks.kimlik));
    if dosya.is_file() {
        let eski_str = std::fs::read_to_string(&dosya).map_err(|e| {
            ManifestHata::yeni("K0464", None, format!("Replay durumu okunamadı: {e}"))
        })?;
        let eski: serde_json::Value = serde_json::from_str(&eski_str).map_err(|e| {
            ManifestHata::yeni("K0464", None, format!("Bozuk replay durum dosyası: {e}"))
        })?;
        let eski_surum = eski
            .get("indeks_surumu")
            .and_then(|x| x.as_u64())
            .ok_or_else(|| {
                ManifestHata::yeni("K0464", None, "Replay dosyasında `indeks_surumu` eksik.")
            })?;
        let eski_sha = eski
            .get("indeks_sha256")
            .and_then(|x| x.as_str())
            .ok_or_else(|| {
                ManifestHata::yeni("K0464", None, "Replay dosyasında `indeks_sha256` eksik.")
            })?;
        if indeks.indeks_surumu < eski_surum {
            return Err(ManifestHata::yeni(
                "K0464",
                None,
                format!(
                    "`{}` için replay saldırısı veya eski indeks tespit edildi (kayıtlı sürüm {}, gelen {}).",
                    indeks.kimlik, eski_surum, indeks.indeks_surumu
                ),
            ));
        }
        if indeks.indeks_surumu == eski_surum && indeks.indeks_sha256 != eski_sha {
            return Err(ManifestHata::yeni(
                "K0464",
                None,
                format!(
                    "`{}` için aynı indeks sürümünde ({}) farklı içerik geldi!",
                    indeks.kimlik, indeks.indeks_surumu
                ),
            ));
        }
        if indeks.indeks_surumu == eski_surum && indeks.indeks_sha256 == eski_sha {
            return Ok(());
        }
    }

    let yeni_icerik = format!(
        "{{\"indeks_surumu\":{},\"indeks_sha256\":\"{}\"}}\n",
        indeks.indeks_surumu, indeks.indeks_sha256
    );
    let tmp = klasor.join(format!(
        ".{}.tmp.{}.{}",
        indeks.kimlik,
        std::process::id(),
        indeks.indeks_surumu
    ));
    let res: std::io::Result<()> = (|| {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)?;
        f.write_all(yeni_icerik.as_bytes())?;
        f.flush()?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&tmp, &dosya)?;
        Ok(())
    })();
    if let Err(e) = res {
        let _ = std::fs::remove_file(&tmp);
        return Err(ManifestHata::yeni(
            "K0464",
            None,
            format!("Replay durumu güncellenemedi: {e}"),
        ));
    }
    Ok(())
}

/// Çevrimdışı derlemede güven köküne karşı yeniden doğrulanabilmesi için ham imzalı indeks baytlarını
/// ve `.json.sig` zarfını `$KADIR_HOME/indeks_onbellek/<depo>/<paket>.json(.sig)` altına atomik yazar.
#[allow(dead_code)]
pub fn imzali_indeks_kaydet(
    indeks_onbellek_koku: &Path,
    depo_kimligi: &str,
    paket_adi: &str,
    ham_json: &[u8],
    ham_sig: &[u8],
) -> Result<(), ManifestHata> {
    let klasor = indeks_onbellek_koku.join(depo_kimligi);
    std::fs::create_dir_all(&klasor).map_err(|e| {
        ManifestHata::yeni(
            "K0471",
            None,
            format!("İmzalı indeks önbellek klasörü oluşturulamadı: {e}"),
        )
    })?;
    for (uzanti, veri) in [("json", ham_json), ("json.sig", ham_sig)] {
        let hedef = klasor.join(format!("{paket_adi}.{uzanti}"));
        let tmp = klasor.join(format!(".{paket_adi}.{uzanti}.tmp.{}", std::process::id()));
        let res: std::io::Result<()> = (|| {
            let mut f = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&tmp)?;
            f.write_all(veri)?;
            f.flush()?;
            f.sync_all()?;
            drop(f);
            std::fs::rename(&tmp, &hedef)?;
            Ok(())
        })();
        if let Err(e) = res {
            let _ = std::fs::remove_file(&tmp);
            return Err(ManifestHata::yeni(
                "K0471",
                None,
                format!("İmzalı indeks önbelleğe kaydedilemedi: {e}"),
            ));
        }
    }
    Ok(())
}

/// Çevrimdışı derleme sırasında ağa çıkmadan, yerel saklanan ham imzalı indeks baytlarını mevcut
/// `GuvenKoku`'ye karşı kriptografik olarak yeniden doğrular (süre dolumu çevrimdışı kilitli derlemeyi bozmaz).
#[allow(dead_code)]
pub fn imzali_indeks_cevrimdisi_dogrula(
    indeks_onbellek_koku: &Path,
    guven_koku: &GuvenKoku,
    paket_adi: &str,
    paket_kimligi: &str,
) -> Result<ImzaliIndeks, ManifestHata> {
    let klasor = indeks_onbellek_koku.join(&guven_koku.depo_kimligi);
    let json_path = klasor.join(format!("{paket_adi}.json"));
    let sig_path = klasor.join(format!("{paket_adi}.json.sig"));
    if !json_path.is_file() || !sig_path.is_file() {
        return Err(ManifestHata::yeni(
            "K0471",
            None,
            format!(
                "`{paket_kimligi}` (`{paket_adi}`) için doğrulanmış imzalı indeks metaverisi bulunamadı. İnternetten otomatik indirme yapılmadı; paketi kurmak için `kadir paket kur` kullanmalısın."
            ),
        ));
    }
    let ham_json = std::fs::read(&json_path).map_err(|e| {
        ManifestHata::yeni("K0471", None, format!("Yerel imzalı indeks okunamadı: {e}"))
    })?;
    let ham_sig = std::fs::read(&sig_path).map_err(|e| {
        ManifestHata::yeni("K0471", None, format!("Yerel indeks imzası okunamadı: {e}"))
    })?;
    indeks_imzasini_dogrula(guven_koku, paket_adi, &ham_json, &ham_sig)?;
    // Çevrimdışı kilitli derlemede önceden kabul edilmiş paketin süresi dolmuş olsa bile
    // `olusturulma_zamani`'nı referans alarak şema ve bütünlük ayrıştırması yapılır.
    let v: serde_json::Value = serde_json::from_slice(&ham_json)
        .map_err(|e| ManifestHata::yeni("K0465", None, format!("Bozuk yerel indeks JSON: {e}")))?;
    let olus = v
        .get("olusturulma_zamani")
        .and_then(|x| x.as_u64())
        .ok_or_else(|| {
            ManifestHata::yeni("K0465", None, "`olusturulma_zamani` eksik veya geçersiz.")
        })?;
    let indeks = imzali_indeks_ayristir(paket_adi, &ham_json, olus)?;
    if indeks.kimlik != paket_kimligi {
        return Err(ManifestHata::yeni(
            "K0471",
            None,
            format!(
                "Yerel imzalı indeksteki kimlik (`{}`) beklenen kimlikle (`{paket_kimligi}`) uyuşmuyor.",
                indeks.kimlik
            ),
        ));
    }
    Ok(indeks)
}
