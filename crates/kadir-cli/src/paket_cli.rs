//! Aşama 9G: `kadir paket` kullanıcı CLI iş akışları.
//!
//! Mevcut `manifest`, `kilit`, `cozucu`, `imza`, `depo`, `arsiv`, `onbellek`
//! ve `islem` katmanlarını birleştirir.

use crate::cozucu::{CozumSinirlari, KatalogPaketi, PaketKatalogu, bagimliliklari_coz};
use crate::depo::{DepoIstemcisi, DepoYapilandirma, ImzaliDepoKatalogu};
use crate::imza::{
    GuvenKoku, imzali_indeks_cevrimdisi_dogrula, replay_durumunu_denetle_ve_guncelle,
};
use crate::islem::{IslemHataNoktasi, islem_kurtar, islem_uygula};
use crate::kilit::{KilitDosyasi, KilitPaketi};
use crate::manifest::{
    BagimlilikKaynagi, BagimlilikSpec, Manifest, ManifestHata, parse_semver, parse_surum_araligi,
    validate_paket_adi,
};
use crate::onbellek::{onbellek_dogrula_ve_oku, onbellek_kok_dizini};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

pub const VARSAYILAN_DEPO_URL: &str = "https://paket.kadir-lang.org";

#[derive(Clone, Debug)]
pub struct PaketCliBaglam {
    pub proje_dir: PathBuf,
    pub depo_url: String,
    pub guven_koku: GuvenKoku,
    pub ozel_test_ca_pem: Option<Vec<u8>>,
    pub simdi_unix_sn: Option<u64>,
    pub etkilesimli_girdi_izinli: bool,
    pub test_islem_hata: Option<IslemHataNoktasi>,
}

impl PaketCliBaglam {
    pub fn uretim(proje_dir: PathBuf) -> Self {
        Self {
            proje_dir,
            depo_url: VARSAYILAN_DEPO_URL.to_string(),
            guven_koku: GuvenKoku::uretim_varsayilani(),
            ozel_test_ca_pem: None,
            simdi_unix_sn: None,
            etkilesimli_girdi_izinli: true,
            test_islem_hata: None,
        }
    }

    fn simdi_sn(&self) -> u64 {
        self.simdi_unix_sn.unwrap_or_else(|| {
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0)
        })
    }
}

pub fn cmd_paket(args: &[String]) -> ExitCode {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let baglam = PaketCliBaglam::uretim(cwd);
    match komutu_calistir(args, &baglam) {
        Ok(cikti) => {
            if !cikti.is_empty() {
                print!("{cikti}");
            }
            ExitCode::SUCCESS
        }
        Err((kod, err)) => {
            eprintln!("{err}");
            ExitCode::from(kod)
        }
    }
}

pub fn komutu_calistir(args: &[String], baglam: &PaketCliBaglam) -> Result<String, (u8, String)> {
    let Some(sub) = args.first().map(String::as_str) else {
        return Err((2, paket_kullanim_metni()));
    };
    let rest = &args[1..];
    match sub {
        "ekle" => cmd_ekle(rest, baglam).map_err(|e| (1, e)),
        "kur" => cmd_kur(rest, baglam).map_err(|e| (1, e)),
        "kaldir" | "kaldır" => cmd_kaldir(rest, baglam).map_err(|e| (1, e)),
        "guncelle" | "güncelle" => cmd_guncelle(rest, baglam).map_err(|e| (1, e)),
        "listele" => cmd_listele(rest, baglam).map_err(|e| (1, e)),
        "bilgi" => cmd_bilgi(rest, baglam).map_err(|e| (1, e)),
        "denetle" => cmd_denetle(rest, baglam).map_err(|e| (1, e)),
        "dogrula" | "doğrula" => cmd_dogrula(rest, baglam).map_err(|e| (1, e)),
        "temizle" => cmd_temizle(rest, baglam).map_err(|e| (1, e)),
        "-h" | "--help" | "--yardım" | "yardım" => Ok(paket_kullanim_metni()),
        other => Err((
            2,
            format!(
                "Bilinmeyen paket komutu: `{other}`.\n\n{}",
                paket_kullanim_metni()
            ),
        )),
    }
}

fn paket_kullanim_metni() -> String {
    "Kullanım:
  kadir paket ekle <paket> [@sürüm] [--onayla]
  kadir paket kur [--cevrimdisi]
  kadir paket kaldır <paket>
  kadir paket güncelle [paket]
  kadir paket listele
  kadir paket bilgi <paket> [--agdan]
  kadir paket denetle [--agdan]
  kadir paket temizle [--yas <gün>] [--tumu] [--onayla]\n"
        .to_string()
}

fn depo_kokleri() -> Result<(PathBuf, PathBuf, PathBuf), String> {
    let onbellek_koku = onbellek_kok_dizini().map_err(|e| e.to_string())?;
    let home = onbellek_koku
        .parent()
        .unwrap_or(&onbellek_koku)
        .to_path_buf();
    let replay_koku = home.join("replay");
    let indeks_koku = home.join("indeks_onbellek");
    Ok((onbellek_koku, replay_koku, indeks_koku))
}

fn depo_istemcisi_olustur(baglam: &PaketCliBaglam) -> Result<DepoIstemcisi, String> {
    let (onbellek_koku, replay_koku, _) = depo_kokleri()?;
    let mut cfg = DepoYapilandirma::yeni(
        &baglam.depo_url,
        baglam.guven_koku.clone(),
        onbellek_koku,
        replay_koku,
    );
    cfg.ozel_test_ca_pem = baglam.ozel_test_ca_pem.clone();
    DepoIstemcisi::yeni(cfg).map_err(|e| e.to_string())
}

fn manifest_oku_ve_dogrula(proje_dir: &Path) -> Result<(PathBuf, String, Manifest), String> {
    let toml_yolu = proje_dir.join("kadir.toml");
    let src = std::fs::read_to_string(&toml_yolu).map_err(|e| {
        format!(
            "`kadir.toml` okunamadı (`{}`). Bir KADİR proje klasöründe olduğundan emin ol: {e}",
            toml_yolu.display()
        )
    })?;
    let man = Manifest::parse_and_validate(&src, Some(proje_dir)).map_err(|e| e.to_string())?;
    Ok((toml_yolu, src, man))
}

fn spec_aralik(spec: &BagimlilikSpec) -> Result<&crate::manifest::SurumAraligi, String> {
    match &spec.kaynak {
        BagimlilikKaynagi::Merkezi(a) => Ok(a),
        BagimlilikKaynagi::YerelYol(y) => Err(format!(
            "`{}` bağımlılığı yerel yol (`{y}`) kullanıyor; merkezi paket işlemlerinde desteklenmiyor.",
            spec.ad
        )),
    }
}

fn katalogdan_kilit_paketleri_coz(
    manifest: &Manifest,
    katalog: &ImzaliDepoKatalogu,
    kaynak: &str,
) -> Result<(KilitDosyasi, Vec<KatalogPaketi>), String> {
    let kilit = bagimliliklari_coz(manifest, crate::SURUM, katalog, CozumSinirlari::default())
        .map_err(|e| e.to_string())?;
    let mut kat_paketleri = Vec::with_capacity(kilit.paketler.len());
    for kp in &kilit.paketler {
        let adaylar = katalog.adaylari_getir(&kp.kimlik).unwrap_or_default();
        let bulunan = adaylar
            .into_iter()
            .find(|p| p.surum.cmp_precedence(&kp.surum) == std::cmp::Ordering::Equal)
            .unwrap_or_else(|| KatalogPaketi {
                ad: kp.ad.clone(),
                kimlik: kp.kimlik.clone(),
                surum: kp.surum.clone(),
                kaynak: kaynak.to_string(),
                kaldirildi: false,
                kadir_surumu: None,
                arsiv_sha256: kp.arsiv_sha256.clone(),
                agac_sha256: kp.agac_sha256.clone(),
                bagimliliklar: vec![],
            });
        kat_paketleri.push(bulunan);
    }
    Ok((kilit, kat_paketleri))
}

fn etkilesimli_onay_al(soru: &str, baglam: &PaketCliBaglam) -> bool {
    if !baglam.etkilesimli_girdi_izinli || !std::io::stdin().is_terminal() {
        return false;
    }
    print!("{soru} [evet/hayır]: ");
    let _ = std::io::stdout().flush();
    let mut satir = String::new();
    if std::io::stdin().read_line(&mut satir).is_err() {
        return false;
    }
    matches!(satir.trim().to_lowercase().as_str(), "e" | "evet")
}

/// Kataloga istenen paketleri ve onların geçişli bağımlılıklarını ağ üzerinden
/// Ed25519 imzalı indekslerle yükler.
fn katalog_agdan_yukle(
    istemci: &DepoIstemcisi,
    baslangic_adlari: &[String],
    simdi_sn: u64,
    depo_url: &str,
) -> Result<
    (
        ImzaliDepoKatalogu,
        HashMap<String, crate::imza::ImzaliIndeks>,
    ),
    String,
> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("Asenkron çalışma zamanı başlatılamadı: {e}"))?;

    let mut katalog = ImzaliDepoKatalogu::default();
    let mut indeksler = HashMap::new();
    let mut kuyruk: Vec<String> = baslangic_adlari.to_vec();
    let mut gorulen: HashSet<String> = HashSet::new();

    while let Some(ad) = kuyruk.pop() {
        let temiz = validate_paket_adi(&ad, None).map_err(|e| e.to_string())?;
        if !gorulen.insert(temiz.clone()) {
            continue;
        }
        let indeks = rt
            .block_on(istemci.indeks_getir_ve_dogrula(&temiz, simdi_sn))
            .map_err(|e| format_depo_hatasi(&temiz, e))?;
        for s in &indeks.surumler {
            for dep in &s.bagimliliklar {
                if !gorulen.contains(&dep.ad) {
                    kuyruk.push(dep.ad.clone());
                }
            }
        }
        katalog
            .imzali_indeks_ekle(&indeks, depo_url)
            .map_err(|e| e.to_string())?;
        indeksler.insert(temiz, indeks);
    }

    Ok((katalog, indeksler))
}

fn format_depo_hatasi(paket_adi: &str, err: ManifestHata) -> String {
    if err.kod == "K0468" && err.mesaj.contains("404") {
        return format!(
            "Paket bulunamadı.\n\n'{paket_adi}' adıyla kayıtlı bir paket bulamadım.\nPaket adını kontrol edebilirsin."
        );
    }
    err.to_string()
}

/// Mevcut `kadir.toml` içeriğinde `[bagimliliklar]` bölümünü deterministik günceller.
fn manifest_bagimliliklarini_guncelle(
    ham_toml: &str,
    yeni_bagimliliklar: &BTreeMap<String, String>,
) -> String {
    let mut satirlar: Vec<String> = Vec::new();
    let mut icindeyiz = false;
    let mut bolum_goruldu = false;

    for raw in ham_toml.lines() {
        let trim = raw.trim();
        if trim.starts_with('[') && trim.ends_with(']') && !trim.starts_with("[[") {
            let baslik = trim.trim_start_matches('[').trim_end_matches(']').trim();
            if baslik == "bagimliliklar" {
                icindeyiz = true;
                if !bolum_goruldu {
                    bolum_goruldu = true;
                    if !yeni_bagimliliklar.is_empty() {
                        satirlar.push("[bagimliliklar]".to_string());
                        for (ad, aralik) in yeni_bagimliliklar {
                            satirlar.push(format!("{ad} = \"{aralik}\""));
                        }
                    }
                }
                continue;
            } else {
                icindeyiz = false;
            }
        }
        if !icindeyiz {
            satirlar.push(raw.to_string());
        }
    }

    if !bolum_goruldu && !yeni_bagimliliklar.is_empty() {
        if !satirlar.is_empty() && !satirlar.last().is_some_and(|s| s.trim().is_empty()) {
            satirlar.push(String::new());
        }
        satirlar.push("[bagimliliklar]".to_string());
        for (ad, aralik) in yeni_bagimliliklar {
            satirlar.push(format!("{ad} = \"{aralik}\""));
        }
    }

    let mut out = satirlar.join("\n");
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

fn manifest_aralik_haritasi(man: &Manifest) -> Result<BTreeMap<String, String>, String> {
    let mut map = BTreeMap::new();
    for (ad, spec) in &man.bagimliliklar {
        let aralik = spec_aralik(spec)?;
        map.insert(ad.clone(), aralik.ham.clone());
    }
    Ok(map)
}

fn paket_adi_ve_surum_ayir(args: &[String]) -> Result<(String, Option<String>, bool), String> {
    let mut konum_args = Vec::new();
    let mut onayla = false;
    for a in args {
        match a.as_str() {
            "--onayla" | "--evet" | "-e" => onayla = true,
            _ if a.starts_with('-') => {
                return Err(format!("Bilinmeyen seçenek: `{a}`."));
            }
            _ => konum_args.push(a.as_str()),
        }
    }
    let Some(ilk) = konum_args.first().copied() else {
        return Err("Kullanım: `kadir paket ekle <paket> [@sürüm] [--onayla]`".into());
    };
    if konum_args.len() > 2 {
        return Err(
            "Çok fazla argüman verildi. Kullanım: `kadir paket ekle <paket> [@sürüm] [--onayla]`"
                .into(),
        );
    }
    if let Some((ad, ver)) = ilk.split_once('@') {
        if konum_args.len() > 1 {
            return Err("Sürüm hem `@` ile hem ayrı argüman olarak verilemez.".into());
        }
        Ok((ad.to_string(), Some(ver.to_string()), onayla))
    } else {
        let surum = konum_args
            .get(1)
            .map(|s| s.strip_prefix('@').unwrap_or(s).to_string());
        Ok((ilk.to_string(), surum, onayla))
    }
}

fn cmd_ekle(args: &[String], baglam: &PaketCliBaglam) -> Result<String, String> {
    let (ham_ad, surum_istegi, onayla) = paket_adi_ve_surum_ayir(args)?;
    let paket_adi = validate_paket_adi(&ham_ad, None).map_err(|e| e.to_string())?;

    let mut out = String::new();
    if let Some(not) = islem_kurtar(&baglam.proje_dir).map_err(|e| e.to_string())? {
        out.push_str(&not);
        out.push('\n');
    }

    let (_, ham_toml, man) = manifest_oku_ve_dogrula(&baglam.proje_dir)?;
    if let Some(mevcut) = man.bagimliliklar.get(&paket_adi) {
        let mevcut_aralik = spec_aralik(mevcut)?;
        return Err(format!(
            "`{paket_adi}` paketi zaten `kadir.toml` içinde tanımlı (`{}`). Mevcut bağımlılığı güncellemek için `kadir paket güncelle {paket_adi}` kullan.",
            mevcut_aralik.ham
        ));
    }

    let istemci = depo_istemcisi_olustur(baglam)?;
    let mut tum_adlar: Vec<String> = man.bagimliliklar.keys().cloned().collect();
    tum_adlar.push(paket_adi.clone());

    let (katalog, indeksler) =
        katalog_agdan_yukle(&istemci, &tum_adlar, baglam.simdi_sn(), &baglam.depo_url)?;
    let hedef_indeks = indeksler.get(&paket_adi).ok_or_else(|| {
        format!(
            "Paket bulunamadı.\n\n'{paket_adi}' adıyla kayıtlı bir paket bulamadım.\nPaket adını kontrol edebilirsin."
        )
    })?;

    let aralik_str = match surum_istegi {
        Some(ref s) => {
            if s.starts_with(['^', '~', '=', '>', '<']) {
                let _ = parse_surum_araligi(s, None).map_err(|e| e.to_string())?;
                s.clone()
            } else {
                let sv = parse_semver(s, None).map_err(|e| e.to_string())?;
                format!("={sv}")
            }
        }
        None => {
            // Kararlı en yeni sürümü seç
            let mut kararli: Vec<&crate::imza::IndeksSurumKaydi> = hedef_indeks
                .surumler
                .iter()
                .filter(|s| !s.kaldirildi && s.surum.pre.is_none())
                .collect();
            kararli.sort_by(|a, b| b.surum.cmp_precedence(&a.surum));
            let secilen = kararli.first().ok_or_else(|| {
                format!("`{paket_adi}` paketi için uygun kararlı sürüm bulunamadı.")
            })?;
            format!("^{}", secilen.surum)
        }
    };
    let yeni_aralik = parse_surum_araligi(&aralik_str, None).map_err(|e| e.to_string())?;

    let mut yeni_harita = manifest_aralik_haritasi(&man)?;
    yeni_harita.insert(paket_adi.clone(), aralik_str.clone());
    let yeni_toml_str = manifest_bagimliliklarini_guncelle(&ham_toml, &yeni_harita);
    let yeni_man = Manifest::parse_and_validate(&yeni_toml_str, Some(&baglam.proje_dir))
        .map_err(|e| e.to_string())?;

    let (yeni_kilit, cozum) =
        katalogdan_kilit_paketleri_coz(&yeni_man, &katalog, &baglam.depo_url)?;

    let secilen_pkt = cozum.iter().find(|p| p.ad == paket_adi).ok_or_else(|| {
        format!(
            "`{paket_adi}` için sürüm çözülemedi (`{}`).",
            yeni_aralik.ham
        )
    })?;

    // Kullanıcı güvenlik uyarısı ve bilinçli onay
    let uyari = format!(
        "Eklenecek paket: {} ({}) {}\nDepo: {}\n\n\
         Güvenlik uyarısı:\n\
         Paket kurulumu sırasında betik veya komut çalıştırılmaz. Ancak paketin KADİR içindeki işleri çalıştırıldığında programın erişebildiği dosya, ağ ve veritabanı yetkilerini kullanabilir.\n",
        secilen_pkt.ad, secilen_pkt.kimlik, secilen_pkt.surum, baglam.depo_url
    );
    if !onayla && !etkilesimli_onay_al(&uyari, baglam) {
        return Err(format!(
            "{uyari}\nOnay verilmediği için işlem durduruldu. Etkileşimsiz ortamda onaylamak için `--onayla` bayrağını ekle."
        ));
    }

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("Asenkron çalışma zamanı başlatılamadı: {e}"))?;
    for pkt in &cozum {
        rt.block_on(istemci.paketi_indir_ve_kur(pkt))
            .map_err(|e| e.to_string())?;
    }

    islem_uygula(
        &baglam.proje_dir,
        Some(&yeni_toml_str),
        &yeni_kilit,
        baglam.test_islem_hata,
    )
    .map_err(|e| e.to_string())?;

    out.push_str(&format!(
        "Eklendi: {} {} (`{}` -> `{aralik_str}`, {} paket kilitlendi).\n",
        secilen_pkt.ad,
        secilen_pkt.surum,
        secilen_pkt.kimlik,
        yeni_kilit.paketler.len()
    ));
    Ok(out)
}

fn cmd_kur(args: &[String], baglam: &PaketCliBaglam) -> Result<String, String> {
    let mut cevrimdisi = false;
    for a in args {
        match a.as_str() {
            "--cevrimdisi" | "--çevrimdışı" => cevrimdisi = true,
            _ => return Err(format!("Bilinmeyen seçenek: `{a}`.")),
        }
    }

    let mut out = String::new();
    if let Some(not) = islem_kurtar(&baglam.proje_dir).map_err(|e| e.to_string())? {
        out.push_str(&not);
        out.push('\n');
    }

    let (_, _, man) = manifest_oku_ve_dogrula(&baglam.proje_dir)?;
    let (onbellek_koku, _, indeks_koku) = depo_kokleri()?;
    let kilit_yolu = baglam.proje_dir.join("kadir.lock");

    if kilit_yolu.is_file() {
        let kilit_src = std::fs::read_to_string(&kilit_yolu)
            .map_err(|e| format!("`kadir.lock` okunamadı: {e}"))?;
        let kilit = KilitDosyasi::parse_and_validate(&kilit_src, Some(&man.manifest_sha256))
            .map_err(|e| e.to_string())?;
        // Manifest doğrudan bağımlılıklarını da kontrol et
        for (ad, spec) in &man.bagimliliklar {
            let aralik = spec_aralik(spec)?;
            let Some(kp) = kilit.paketler.iter().find(|p| &p.ad == ad) else {
                return Err(format!(
                    "`kadir.toml` içindeki `{ad}` bağımlılığı mevcut `kadir.lock` dosyasında bulunmuyor. Güncellemek için `kadir paket güncelle` çalıştır."
                ));
            };
            if !aralik.eslesir(&kp.surum) {
                return Err(format!(
                    "`{ad}` için `kadir.lock` sürümü (`{}`) `kadir.toml` aralığı (`{}`) ile uyuşmuyor.",
                    kp.surum, aralik.ham
                ));
            }
        }

        if cevrimdisi {
            for kp in &kilit.paketler {
                let imzali = imzali_indeks_cevrimdisi_dogrula(
                    &indeks_koku,
                    &baglam.guven_koku,
                    &kp.ad,
                    &kp.kimlik,
                )
                .map_err(|e| e.to_string())?;
                let idx_s = imzali
                    .surumler
                    .iter()
                    .find(|s| s.surum.cmp_precedence(&kp.surum) == std::cmp::Ordering::Equal)
                    .ok_or_else(|| {
                        format!(
                            "`{} {}` çevrimdışı imzalı indekste bulunamadı.",
                            kp.kimlik, kp.surum
                        )
                    })?;
                if idx_s.arsiv_sha256 != kp.arsiv_sha256 || idx_s.agac_sha256 != kp.agac_sha256 {
                    return Err(format!(
                        "Güvenlik hatası: `{}` için `kadir.lock` özetleri imzalı indeksle uyuşmuyor.",
                        kp.kimlik
                    ));
                }
                onbellek_dogrula_ve_oku(&onbellek_koku, &kp.kimlik, &kp.surum, &kp.agac_sha256)
                    .map_err(|e| e.to_string())?;
            }
            out.push_str(&format!(
                "Çevrimdışı doğrulandı: {} kilitli paket hazır (`kadir.lock` değiştirilmedi).\n",
                kilit.paketler.len()
            ));
            return Ok(out);
        }

        // Çevrimiçi modda eksik paketleri kilit dosyasını değiştirmeden indir
        let mut indirilen = 0usize;
        let mut istemci_opt: Option<DepoIstemcisi> = None;
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| format!("Asenkron çalışma zamanı başlatılamadı: {e}"))?;

        for kp in &kilit.paketler {
            let imzali_yerel = imzali_indeks_cevrimdisi_dogrula(
                &indeks_koku,
                &baglam.guven_koku,
                &kp.ad,
                &kp.kimlik,
            );
            let onbellek_ok =
                onbellek_dogrula_ve_oku(&onbellek_koku, &kp.kimlik, &kp.surum, &kp.agac_sha256)
                    .is_ok();

            if onbellek_ok && let Ok(ref imz) = imzali_yerel {
                let eslesiyor = imz.surumler.iter().any(|s| {
                    s.surum.cmp_precedence(&kp.surum) == std::cmp::Ordering::Equal
                        && s.arsiv_sha256 == kp.arsiv_sha256
                        && s.agac_sha256 == kp.agac_sha256
                });
                if eslesiyor {
                    continue;
                }
            }

            if istemci_opt.is_none() {
                istemci_opt = Some(depo_istemcisi_olustur(baglam)?);
            }
            let istemci = istemci_opt.as_ref().expect("az önce oluşturuldu");
            let indeks = rt
                .block_on(istemci.indeks_getir_ve_dogrula(&kp.ad, baglam.simdi_sn()))
                .map_err(|e| format_depo_hatasi(&kp.ad, e))?;
            let kat_pkt = indeks
                .katalog_paketlerine_donustur(&kp.kaynak)
                .into_iter()
                .find(|p| {
                    p.kimlik == kp.kimlik
                        && p.surum.cmp_precedence(&kp.surum) == std::cmp::Ordering::Equal
                })
                .ok_or_else(|| {
                    format!(
                        "`{} {}` imzalı depo indeksinde bulunamadı.",
                        kp.kimlik, kp.surum
                    )
                })?;
            if kat_pkt.arsiv_sha256 != kp.arsiv_sha256 || kat_pkt.agac_sha256 != kp.agac_sha256 {
                return Err(format!(
                    "Güvenlik hatası: `{}` paketi için `kadir.lock` özetleri imzalı depo indeksindeki özetlerle uyuşmuyor.",
                    kp.kimlik
                ));
            }
            rt.block_on(istemci.paketi_indir_ve_kur(&kat_pkt))
                .map_err(|e| e.to_string())?;
            indirilen += 1;
        }
        out.push_str(&format!(
            "Kurulum tamamlandı: {} kilitli paket doğrulandı ({indirilen} paket indirildi, `kadir.lock` korundu).\n",
            kilit.paketler.len()
        ));
        return Ok(out);
    }

    // kadir.lock yok: manifestten yeni çözümleme
    if cevrimdisi {
        return Err(
            "Çevrimdışı modda `kadir.lock` bulunamadı; ağ bağlantısı olmadan yeni bağımlılık çözümü yapılamaz."
                .into(),
        );
    }
    out.push_str("`kadir.lock` bulunamadı; `kadir.toml` üzerinden yeni bağımlılık çözümü ve kilit dosyası oluşturuluyor.\n");
    if man.bagimliliklar.is_empty() {
        let bos = KilitDosyasi {
            kilit_surumu: 1,
            manifest_sha256: man.manifest_sha256.clone(),
            paketler: vec![],
        };
        islem_uygula(&baglam.proje_dir, None, &bos, baglam.test_islem_hata)
            .map_err(|e| e.to_string())?;
        out.push_str("0 bağımlılık ile `kadir.lock` oluşturuldu.\n");
        return Ok(out);
    }

    let istemci = depo_istemcisi_olustur(baglam)?;
    let adlar: Vec<String> = man.bagimliliklar.keys().cloned().collect();
    let (katalog, _) = katalog_agdan_yukle(&istemci, &adlar, baglam.simdi_sn(), &baglam.depo_url)?;
    let (yeni_kilit, cozum) = katalogdan_kilit_paketleri_coz(&man, &katalog, &baglam.depo_url)?;

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("Asenkron çalışma zamanı başlatılamadı: {e}"))?;
    for pkt in &cozum {
        rt.block_on(istemci.paketi_indir_ve_kur(pkt))
            .map_err(|e| e.to_string())?;
    }
    islem_uygula(&baglam.proje_dir, None, &yeni_kilit, baglam.test_islem_hata)
        .map_err(|e| e.to_string())?;
    out.push_str(&format!(
        "{} paket çözüldü, doğrulandı ve `kadir.lock` oluşturuldu.\n",
        yeni_kilit.paketler.len()
    ));
    Ok(out)
}

fn cmd_kaldir(args: &[String], baglam: &PaketCliBaglam) -> Result<String, String> {
    let Some(ham_ad) = args.first() else {
        return Err("Kullanım: `kadir paket kaldır <paket>`".into());
    };
    if args.len() > 1 {
        return Err("Çok fazla argüman verildi. Kullanım: `kadir paket kaldır <paket>`".into());
    }
    let paket_adi = validate_paket_adi(ham_ad, None).map_err(|e| e.to_string())?;

    let mut out = String::new();
    if let Some(not) = islem_kurtar(&baglam.proje_dir).map_err(|e| e.to_string())? {
        out.push_str(&not);
        out.push('\n');
    }

    let (_, ham_toml, man) = manifest_oku_ve_dogrula(&baglam.proje_dir)?;
    if !man.bagimliliklar.contains_key(&paket_adi) {
        return Err(format!(
            "`{paket_adi}` paketi projenin doğrudan bağımlılıkları (`kadir.toml`) arasında değil."
        ));
    }

    let mut yeni_harita = manifest_aralik_haritasi(&man)?;
    yeni_harita.remove(&paket_adi);
    let yeni_toml_str = manifest_bagimliliklarini_guncelle(&ham_toml, &yeni_harita);
    let yeni_man = Manifest::parse_and_validate(&yeni_toml_str, Some(&baglam.proje_dir))
        .map_err(|e| e.to_string())?;

    // Kalan bağımlılık grafiğini (mümkünse çevrimdışı imzalı önbellekten) yeniden çöz
    let (_, _, indeks_koku) = depo_kokleri()?;
    let kilit_yolu = baglam.proje_dir.join("kadir.lock");
    let eski_kilit = if kilit_yolu.is_file() {
        let src = std::fs::read_to_string(&kilit_yolu)
            .map_err(|e| format!("`kadir.lock` okunamadı: {e}"))?;
        Some(
            KilitDosyasi::parse_and_validate(&src, Some(&man.manifest_sha256))
                .map_err(|e| e.to_string())?,
        )
    } else {
        None
    };

    let yeni_kilit = if yeni_man.bagimliliklar.is_empty() {
        KilitDosyasi {
            kilit_surumu: 1,
            manifest_sha256: yeni_man.manifest_sha256.clone(),
            paketler: vec![],
        }
    } else if let Some(ref kilit) = eski_kilit {
        let mut katalog = ImzaliDepoKatalogu::default();
        for kp in &kilit.paketler {
            if let Ok(imz) = imzali_indeks_cevrimdisi_dogrula(
                &indeks_koku,
                &baglam.guven_koku,
                &kp.ad,
                &kp.kimlik,
            ) {
                katalog
                    .imzali_indeks_ekle(&imz, &kp.kaynak)
                    .map_err(|e| e.to_string())?;
            } else {
                return Err(format!(
                    "`{}` için yerel imzalı indeks önbelleği bulunamadı; grafiği yeniden çözmek için önce `kadir paket denetle --agdan` veya `kadir paket kur` çalıştır.",
                    kp.ad
                ));
            }
        }
        bagimliliklari_coz(&yeni_man, crate::SURUM, &katalog, CozumSinirlari::default())
            .map_err(|e| e.to_string())?
    } else {
        KilitDosyasi {
            kilit_surumu: 1,
            manifest_sha256: yeni_man.manifest_sha256.clone(),
            paketler: vec![],
        }
    };

    let hala_gecisli = yeni_kilit.paketler.iter().any(|p| p.ad == paket_adi);
    islem_uygula(
        &baglam.proje_dir,
        Some(&yeni_toml_str),
        &yeni_kilit,
        baglam.test_islem_hata,
    )
    .map_err(|e| e.to_string())?;

    out.push_str(&format!(
        "Doğrudan bağımlılık kaldırıldı: `{paket_adi}` (`kadir.toml` ve `kadir.lock` güncellendi).\n"
    ));
    if hala_gecisli {
        out.push_str(&format!(
            "Not: `{paket_adi}` paketi kalan başka bağımlılıklar tarafından geçişli olarak hâlâ kullanıldığı için `kadir.lock` içinde tutuluyor.\n"
        ));
    }
    Ok(out)
}

fn cmd_guncelle(args: &[String], baglam: &PaketCliBaglam) -> Result<String, String> {
    if args.len() > 1 {
        return Err("Kullanım: `kadir paket güncelle [paket]`".into());
    }
    let hedef_ad = match args.first() {
        Some(a) => Some(validate_paket_adi(a, None).map_err(|e| e.to_string())?),
        None => None,
    };

    let mut out = String::new();
    if let Some(not) = islem_kurtar(&baglam.proje_dir).map_err(|e| e.to_string())? {
        out.push_str(&not);
        out.push('\n');
    }

    let (_, _, man) = manifest_oku_ve_dogrula(&baglam.proje_dir)?;
    if man.bagimliliklar.is_empty() {
        out.push_str("Güncellenecek bağımlılık yok.\n");
        return Ok(out);
    }
    if let Some(ref ad) = hedef_ad
        && !man.bagimliliklar.contains_key(ad)
    {
        return Err(format!(
            "`{ad}` paketi `kadir.toml` doğrudan bağımlılıklarında bulunamadı."
        ));
    }

    let kilit_yolu = baglam.proje_dir.join("kadir.lock");
    let eski_surumler: HashMap<String, crate::manifest::SemVer> = if kilit_yolu.is_file() {
        let src = std::fs::read_to_string(&kilit_yolu)
            .map_err(|e| format!("`kadir.lock` okunamadı: {e}"))?;
        let k = KilitDosyasi::parse_and_validate(&src, Some(&man.manifest_sha256))
            .map_err(|e| e.to_string())?;
        k.paketler
            .into_iter()
            .map(|p| (p.kimlik, p.surum))
            .collect()
    } else {
        HashMap::new()
    };

    let istemci = depo_istemcisi_olustur(baglam)?;
    let adlar: Vec<String> = man.bagimliliklar.keys().cloned().collect();
    let (katalog, _) = katalog_agdan_yukle(&istemci, &adlar, baglam.simdi_sn(), &baglam.depo_url)?;

    let mut sabit_man = man.clone();
    if let Some(ref h) = hedef_ad {
        for (ad, spec) in &mut sabit_man.bagimliliklar {
            if ad != h
                && let Ok(aralik) = spec_aralik(spec)
                && let Some(sv) = eski_surumler.values().find(|sv| aralik.eslesir(sv))
                && let Ok(exact) = parse_surum_araligi(&format!("={sv}"), None)
            {
                spec.kaynak = BagimlilikKaynagi::Merkezi(exact);
            }
        }
    }

    let (yeni_kilit, cozum) =
        match katalogdan_kilit_paketleri_coz(&sabit_man, &katalog, &baglam.depo_url) {
            Ok(res) => res,
            Err(_) if hedef_ad.is_some() => {
                katalogdan_kilit_paketleri_coz(&man, &katalog, &baglam.depo_url)?
            }
            Err(e) => return Err(e),
        };

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("Asenkron çalışma zamanı başlatılamadı: {e}"))?;
    for pkt in &cozum {
        rt.block_on(istemci.paketi_indir_ve_kur(pkt))
            .map_err(|e| e.to_string())?;
    }

    islem_uygula(&baglam.proje_dir, None, &yeni_kilit, baglam.test_islem_hata)
        .map_err(|e| e.to_string())?;

    for pkt in &yeni_kilit.paketler {
        match eski_surumler.get(&pkt.kimlik) {
            Some(eski) if eski.cmp_precedence(&pkt.surum) != std::cmp::Ordering::Equal => {
                out.push_str(&format!(
                    "Güncellendi: {} ({}) {} -> {}\n",
                    pkt.ad, pkt.kimlik, eski, pkt.surum
                ));
            }
            Some(eski) => {
                out.push_str(&format!(
                    "Değişmedi: {} ({}) {}\n",
                    pkt.ad, pkt.kimlik, eski
                ));
            }
            None => {
                out.push_str(&format!(
                    "Eklendi (kilit): {} ({}) {}\n",
                    pkt.ad, pkt.kimlik, pkt.surum
                ));
            }
        }
    }
    Ok(out)
}

fn cmd_listele(args: &[String], baglam: &PaketCliBaglam) -> Result<String, String> {
    if !args.is_empty() {
        return Err("Kullanım: `kadir paket listele`".into());
    }
    let (_, _, man) = manifest_oku_ve_dogrula(&baglam.proje_dir)?;
    let kilit_yolu = baglam.proje_dir.join("kadir.lock");
    let kilit_opt = if kilit_yolu.is_file() {
        let src = std::fs::read_to_string(&kilit_yolu)
            .map_err(|e| format!("`kadir.lock` okunamadı: {e}"))?;
        Some(
            KilitDosyasi::parse_and_validate(&src, Some(&man.manifest_sha256))
                .map_err(|e| e.to_string())?,
        )
    } else {
        None
    };

    let mut out = format!("Proje: {}\n\nDoğrudan bağımlılıklar:\n", man.ad);
    if man.bagimliliklar.is_empty() {
        out.push_str("  (yok)\n");
        return Ok(out);
    }

    let mut farkli_paketler: BTreeSet<(String, String)> = BTreeSet::new();
    let dogrudan: Vec<&BagimlilikSpec> = man.bagimliliklar.values().collect();
    let mut by_kimlik: HashMap<String, &KilitPaketi> = HashMap::new();
    let mut by_ad: HashMap<String, &KilitPaketi> = HashMap::new();
    if let Some(ref k) = kilit_opt {
        for p in &k.paketler {
            by_kimlik.insert(p.kimlik.clone(), p);
            by_ad.insert(p.ad.clone(), p);
        }
    }

    for (idx, dep) in dogrudan.iter().enumerate() {
        let son_mu = idx + 1 == dogrudan.len();
        let dal = if son_mu { "└──" } else { "├──" };
        let dik = if son_mu { "   " } else { "│  " };
        if let Some(kp) = by_ad.get(&dep.ad) {
            farkli_paketler.insert((kp.kimlik.clone(), kp.surum.to_string()));
            out.push_str(&format!("{dal} {} {} ({})\n", kp.ad, kp.surum, kp.kimlik));
            for (d_idx, alt_kimlik) in kp.bagimliliklar.iter().enumerate() {
                let alt_son = d_idx + 1 == kp.bagimliliklar.len();
                let alt_dal = if alt_son { "└──" } else { "├──" };
                let saf_kimlik = alt_kimlik.split('=').next().unwrap_or(alt_kimlik);
                if let Some(alt_kp) = by_kimlik.get(saf_kimlik) {
                    farkli_paketler.insert((alt_kp.kimlik.clone(), alt_kp.surum.to_string()));
                    out.push_str(&format!(
                        "{dik} {alt_dal} {} {} ({})\n",
                        alt_kp.ad, alt_kp.surum, alt_kp.kimlik
                    ));
                } else {
                    out.push_str(&format!("{dik} {alt_dal} {alt_kimlik}\n"));
                }
            }
        } else {
            let aralik = spec_aralik(dep)?;
            out.push_str(&format!(
                "{dal} {} ({} — kilitlenmemiş)\n",
                dep.ad, aralik.ham
            ));
        }
    }

    out.push_str(&format!(
        "\nToplam:\n- {} doğrudan bağımlılık\n- {} farklı paket\n",
        dogrudan.len(),
        farkli_paketler.len()
    ));
    Ok(out)
}

fn cmd_bilgi(args: &[String], baglam: &PaketCliBaglam) -> Result<String, String> {
    let mut agdan = false;
    let mut ad_opt: Option<String> = None;
    for a in args {
        match a.as_str() {
            "--agdan" | "--ağdan" => agdan = true,
            _ if a.starts_with('-') => return Err(format!("Bilinmeyen seçenek: `{a}`.")),
            _ => {
                if ad_opt.is_some() {
                    return Err("Kullanım: `kadir paket bilgi <paket> [--agdan]`".into());
                }
                ad_opt = Some(a.clone());
            }
        }
    }
    let ham_ad = ad_opt.ok_or("Kullanım: `kadir paket bilgi <paket> [--agdan]`")?;
    let paket_adi = validate_paket_adi(&ham_ad, None).map_err(|e| e.to_string())?;

    let (_, _, man) = manifest_oku_ve_dogrula(&baglam.proje_dir)?;
    let kilit_yolu = baglam.proje_dir.join("kadir.lock");
    let kilit_paketi = if kilit_yolu.is_file() {
        let src = std::fs::read_to_string(&kilit_yolu)
            .map_err(|e| format!("`kadir.lock` okunamadı: {e}"))?;
        let k = KilitDosyasi::parse_and_validate(&src, Some(&man.manifest_sha256))
            .map_err(|e| e.to_string())?;
        k.paketler.into_iter().find(|p| p.ad == paket_adi)
    } else {
        None
    };

    let (onbellek_koku, _, indeks_koku) = depo_kokleri()?;

    let imzali = if agdan {
        let istemci = depo_istemcisi_olustur(baglam)?;
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| format!("Asenkron çalışma zamanı başlatılamadı: {e}"))?;
        Some(
            rt.block_on(istemci.indeks_getir_ve_dogrula(&paket_adi, baglam.simdi_sn()))
                .map_err(|e| format_depo_hatasi(&paket_adi, e))?,
        )
    } else if let Some(ref kp) = kilit_paketi {
        imzali_indeks_cevrimdisi_dogrula(&indeks_koku, &baglam.guven_koku, &kp.ad, &kp.kimlik).ok()
    } else {
        None
    };

    let Some(kp) = kilit_paketi else {
        return Err(format!(
            "`{paket_adi}` paketi projenin kilit dosyasında (`kadir.lock`) bulunamadı."
        ));
    };

    let (onbellek_durumu, paket_man_opt) =
        match onbellek_dogrula_ve_oku(&onbellek_koku, &kp.kimlik, &kp.surum, &kp.agac_sha256) {
            Ok((pkg_dir, kaynaklar)) => {
                let pman = kaynaklar
                    .get("kadir.toml")
                    .and_then(|b| std::str::from_utf8(b).ok())
                    .and_then(|s| Manifest::parse_and_validate(s, Some(&pkg_dir)).ok());
                ("Doğrulandı".to_string(), pman)
            }
            Err(e) if e.kod == "K0454" => ("Önbellekte yok".to_string(), None),
            Err(e) => (format!("Bütünlük hatası ({})", e.kod), None),
        };

    let idx_surum = imzali.as_ref().and_then(|im| {
        im.surumler
            .iter()
            .find(|s| s.surum.cmp_precedence(&kp.surum) == std::cmp::Ordering::Equal)
    });

    let aciklama = paket_man_opt
        .as_ref()
        .and_then(|m| m.aciklama.as_deref())
        .unwrap_or("(bilgi yok)");
    let yayimci = paket_man_opt
        .as_ref()
        .and_then(|m| m.yayimci.as_deref())
        .unwrap_or("(bilgi yok)");
    let lisans = paket_man_opt
        .as_ref()
        .and_then(|m| m.lisans.as_deref())
        .unwrap_or("(bilgi yok)");
    let kadir_surum_req = paket_man_opt
        .as_ref()
        .and_then(|m| m.kadir_surumu.as_ref())
        .map(|r| r.ham.as_str())
        .or_else(|| {
            idx_surum
                .and_then(|s| s.kadir_surumu.as_ref())
                .map(|r| r.ham.as_str())
        })
        .unwrap_or("(belirtilmemiş)");
    let moduller: String = paket_man_opt
        .as_ref()
        .map(|m| {
            if m.moduller.is_empty() {
                format!("(yalnızca giriş: {})", m.giris)
            } else {
                m.moduller.keys().cloned().collect::<Vec<_>>().join(", ")
            }
        })
        .unwrap_or_else(|| "(bilgi yok)".to_string());
    let bagimliliklar = if kp.bagimliliklar.is_empty() {
        "(yok)".to_string()
    } else {
        kp.bagimliliklar.join(", ")
    };
    let depo_kimligi = baglam.guven_koku.depo_kimligi.as_str();
    let yanked = idx_surum
        .map(|s| {
            if s.kaldirildi {
                "Evet (kullanımdan kaldırılmış)"
            } else {
                "Hayır"
            }
        })
        .unwrap_or("Bilinmiyor (çevrimdışı)");

    Ok(format!(
        "Paket adı:           {}\n\
         Benzersiz kimlik:    {}\n\
         Kesin sürüm:         {}\n\
         Açıklama:            {}\n\
         Yayıncı:             {}\n\
         Lisans:              {}\n\
         KADİR sürüm koşulu:  {}\n\
         Dışa açılmış modül:  {}\n\
         Bağımlılıklar:       {}\n\
         Arşiv SHA-256:       {}\n\
         Dosya ağacı SHA-256: {}\n\
         Depo kimliği:        {}\n\
         Önbellek durumu:     {}\n\
         Yanked durumu:       {}\n",
        kp.ad,
        kp.kimlik,
        kp.surum,
        aciklama,
        yayimci,
        lisans,
        kadir_surum_req,
        moduller,
        bagimliliklar,
        kp.arsiv_sha256,
        kp.agac_sha256,
        depo_kimligi,
        onbellek_durumu,
        yanked
    ))
}

fn cmd_dogrula(args: &[String], baglam: &PaketCliBaglam) -> Result<String, String> {
    let root = args
        .first()
        .map(PathBuf::from)
        .unwrap_or_else(|| baglam.proje_dir.clone());
    let (_, _, man) = manifest_oku_ve_dogrula(&root)?;
    let lock_path = root.join("kadir.lock");
    if lock_path.is_file() {
        let lock_src = std::fs::read_to_string(&lock_path)
            .map_err(|e| format!("`{}` okunamadı: {e}", lock_path.display()))?;
        let k = KilitDosyasi::parse_and_validate(&lock_src, Some(&man.manifest_sha256))
            .map_err(|e| e.to_string())?;
        Ok(format!(
            "Doğrulandı: {} {} ({}) — {} kilitli paket.\n",
            man.ad,
            man.surum,
            man.tur.as_str(),
            k.paketler.len()
        ))
    } else {
        Ok(format!(
            "Doğrulandı: {} {} ({}) — {} bağımlılık bildirimi (kadir.lock yok).\n",
            man.ad,
            man.surum,
            man.tur.as_str(),
            man.bagimliliklar.len()
        ))
    }
}

fn cmd_denetle(args: &[String], baglam: &PaketCliBaglam) -> Result<String, String> {
    let mut agdan = false;
    let mut hedef_yol: Option<PathBuf> = None;
    for a in args {
        match a.as_str() {
            "--agdan" | "--ağdan" => agdan = true,
            _ if a.starts_with('-') => return Err(format!("Bilinmeyen seçenek: `{a}`.")),
            _ => {
                if hedef_yol.is_some() {
                    return Err("Kullanım: `kadir paket denetle [klasör] [--agdan]`".into());
                }
                hedef_yol = Some(PathBuf::from(a));
            }
        }
    }
    let proje_dir = hedef_yol.unwrap_or_else(|| baglam.proje_dir.clone());
    if let Some(not) = islem_kurtar(&proje_dir).map_err(|e| e.to_string())? {
        return Err(format!(
            "{not}\nLütfen `kadir paket denetle` komutunu yeniden çalıştır."
        ));
    }

    // 1. Manifest doğrulaması
    let (_, _, man) = manifest_oku_ve_dogrula(&proje_dir)?;
    let kilit_yolu = proje_dir.join("kadir.lock");
    if !kilit_yolu.is_file() {
        if man.bagimliliklar.is_empty() {
            return Ok(format!(
                "KADİR Paket Denetimi\n\n\
                 Manifest:              Başarılı ({} {})\n\
                 Kilit dosyası:         Yok (0 bağımlılık)\n\n\
                 0 paket doğrulandı.\nSorun bulunamadı.\n",
                man.ad, man.surum
            ));
        }
        return Err(
            "`kadir.lock` bulunamadı. Bağımlılıkları kilitlemek ve kurmak için `kadir paket kur` çalıştır."
                .into(),
        );
    }

    // 2–4. Kilit dosyası, manifest-kilit uyumluluğu ve bağımlılık grafiği
    let kilit_src =
        std::fs::read_to_string(&kilit_yolu).map_err(|e| format!("`kadir.lock` okunamadı: {e}"))?;
    let kilit = KilitDosyasi::parse_and_validate(&kilit_src, Some(&man.manifest_sha256))
        .map_err(|e| e.to_string())?;
    for (ad, spec) in &man.bagimliliklar {
        let aralik = spec_aralik(spec)?;
        let Some(kp) = kilit.paketler.iter().find(|p| &p.ad == ad) else {
            return Err(format!(
                "`kadir.toml` içindeki `{ad}` bağımlılığı `kadir.lock` dosyasında yok."
            ));
        };
        if !aralik.eslesir(&kp.surum) {
            return Err(format!(
                "`{ad}` bağımlılığı için `kadir.lock` sürümü (`{}`) `kadir.toml` aralığıyla (`{}`) uyuşmuyor.",
                kp.surum, aralik.ham
            ));
        }
    }

    // 5–13. Depo güven kökü, replay, imza, önbellek agac_sha256, paket manifesti ve modül doğrulaması
    let (onbellek_koku, replay_koku, indeks_koku) = depo_kokleri()?;
    let istemci_opt = if agdan {
        Some(depo_istemcisi_olustur(baglam)?)
    } else {
        None
    };
    let rt = if agdan {
        Some(
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|e| format!("Asenkron çalışma zamanı başlatılamadı: {e}"))?,
        )
    } else {
        None
    };

    for kp in &kilit.paketler {
        let imzali = if let (Some(istemci), Some(rt)) = (istemci_opt.as_ref(), rt.as_ref()) {
            rt.block_on(istemci.indeks_getir_ve_dogrula(&kp.ad, baglam.simdi_sn()))
                .map_err(|e| format_depo_hatasi(&kp.ad, e))?
        } else {
            let imz = imzali_indeks_cevrimdisi_dogrula(
                &indeks_koku,
                &baglam.guven_koku,
                &kp.ad,
                &kp.kimlik,
            )
            .map_err(|e| e.to_string())?;
            replay_durumunu_denetle_ve_guncelle(
                &replay_koku,
                &baglam.guven_koku.depo_kimligi,
                &imz,
            )
            .map_err(|e| e.to_string())?;
            imz
        };

        let idx_s = imzali
            .surumler
            .iter()
            .find(|s| s.surum.cmp_precedence(&kp.surum) == std::cmp::Ordering::Equal)
            .ok_or_else(|| {
                format!(
                    "`{} {}` imzalı depo indeksinde bulunamadı.",
                    kp.kimlik, kp.surum
                )
            })?;
        if idx_s.arsiv_sha256 != kp.arsiv_sha256 || idx_s.agac_sha256 != kp.agac_sha256 {
            return Err(format!(
                "Güvenlik hatası: `{} {}` için `kadir.lock` özetleri imzalı depo metaverisiyle uyuşmuyor.",
                kp.kimlik, kp.surum
            ));
        }

        let (pkg_dir, kaynaklar) =
            onbellek_dogrula_ve_oku(&onbellek_koku, &kp.kimlik, &kp.surum, &kp.agac_sha256)
                .map_err(|e| {
                    if e.kod == "K0452" {
                        format!(
                            "Paket önbelleği değiştirilmiş.\n\n'{}' {} paketinde dosya bütünlüğü doğrulanamadı.\nPaket güvenlik nedeniyle kullanılmadı.\nYeniden kurmak için 'kadir paket kur' komutunu kullan.",
                            kp.ad, kp.surum
                        )
                    } else {
                        e.to_string()
                    }
                })?;

        let p_toml_bytes = kaynaklar
            .get("kadir.toml")
            .ok_or_else(|| format!("`{} {}` paketinde `kadir.toml` eksik.", kp.kimlik, kp.surum))?;
        let p_toml_src = std::str::from_utf8(p_toml_bytes).map_err(|e| {
            format!(
                "`{} {}` paketindeki `kadir.toml` geçerli UTF-8 değil: {e}",
                kp.kimlik, kp.surum
            )
        })?;
        let p_man =
            Manifest::parse_and_validate(p_toml_src, Some(&pkg_dir)).map_err(|e| e.to_string())?;
        if p_man.ad != kp.ad || p_man.kimlik.as_deref() != Some(kp.kimlik.as_str()) {
            return Err(format!(
                "`{} {}` paket manifestindeki ad/kimlik imzalı kilit kaydıyla uyuşmuyor.",
                kp.kimlik, kp.surum
            ));
        }
        if !kaynaklar.contains_key(&p_man.giris) {
            return Err(format!(
                "`{} {}` paketindeki giriş dosyası (`{}`) bulunamadı.",
                kp.kimlik, kp.surum, p_man.giris
            ));
        }
        for (mod_ad, mod_yol) in &p_man.moduller {
            if !kaynaklar.contains_key(mod_yol) {
                return Err(format!(
                    "`{} {}` paketindeki `{mod_ad}` modülü (`{mod_yol}`) bulunamadı.",
                    kp.kimlik, kp.surum
                ));
            }
        }
    }

    Ok(format!(
        "KADİR Paket Denetimi\n\n\
         Manifest:              Başarılı\n\
         Kilit dosyası:         Başarılı\n\
         Bağımlılık grafiği:    Başarılı\n\
         Depo imzaları:         Başarılı\n\
         Paket önbelleği:       Başarılı\n\
         Modül bütünlüğü:       Başarılı\n\n\
         {} paket doğrulandı.\n\
         Sorun bulunamadı.\n",
        kilit.paketler.len()
    ))
}

fn cmd_temizle(args: &[String], baglam: &PaketCliBaglam) -> Result<String, String> {
    let mut yas_gun: Option<u64> = None;
    let mut tumu = false;
    let mut onayla = false;
    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--tumu" | "--tümü" => tumu = true,
            "--onayla" | "--evet" | "-e" => onayla = true,
            "--yas" | "--yaş" => {
                let Some(val) = args.get(i + 1) else {
                    return Err("`--yas` seçeneği için gün sayısı belirtmelisin.".into());
                };
                let n: u64 = val
                    .parse()
                    .map_err(|_| format!("Geçersiz gün sayısı: `{val}`."))?;
                yas_gun = Some(n);
                i += 1;
            }
            other => return Err(format!("Bilinmeyen seçenek: `{other}`.")),
        }
        i += 1;
    }

    let (onbellek_koku, _, _) = depo_kokleri()?;
    if !onbellek_koku.exists() {
        return Ok("Önbellek dizini boş; silinecek paket yok.\n".into());
    }

    let mut gecici_adaylar: Vec<PathBuf> = Vec::new();
    let mut paket_adaylar: Vec<(String, String, PathBuf)> = Vec::new();
    let simdi = SystemTime::now();

    let kimlik_dizini =
        std::fs::read_dir(&onbellek_koku).map_err(|e| format!("Önbellek dizini okunamadı: {e}"))?;
    for k_ent in kimlik_dizini {
        let k_ent = k_ent.map_err(|e| format!("Önbellek girdisi okunamadı: {e}"))?;
        let k_yol = k_ent.path();
        let k_ad = k_ent.file_name().to_string_lossy().to_string();

        // Yarım kalmış geçici arşiv/açma kalıntıları (aktif değilse)
        if k_ad.starts_with(".indir_") || k_ad.starts_with(".gecici_") || k_ad.ends_with(".tmp") {
            gecici_adaylar.push(k_yol);
            continue;
        }
        if !k_yol.is_dir() || k_ad.starts_with('.') {
            continue;
        }

        let surum_dizini = std::fs::read_dir(&k_yol)
            .map_err(|e| format!("Paket önbellek dizini okunamadı: {e}"))?;
        for s_ent in surum_dizini {
            let s_ent = s_ent.map_err(|e| format!("Sürüm girdisi okunamadı: {e}"))?;
            let s_yol = s_ent.path();
            let surum = s_ent.file_name().to_string_lossy().to_string();

            if surum.starts_with(".tmp_") || surum.starts_with(".gecici_") {
                gecici_adaylar.push(s_yol);
                continue;
            }
            if !s_yol.is_dir() || surum.starts_with('.') || surum.ends_with(".kilit") {
                continue;
            }

            // Aktif kurulum kilidi olan paketlere dokunma
            let kilit_dosyasi = k_yol.join(format!("{surum}.kilit"));
            if kilit_dosyasi.exists() {
                continue;
            }

            if yas_gun.is_none() && !tumu {
                // Varsayılan güvenli mod: doğrulanmış paketleri diğer projeler kullanabileceği için
                // ASLA silme; yalnızca bozuk/eksik manifestli (kadir.toml olmayan) yarım dizinleri seç.
                if !s_yol.join("kadir.toml").is_file() {
                    paket_adaylar.push((k_ad.clone(), surum, s_yol));
                }
                continue;
            }

            if let Some(gun) = yas_gun
                && let Ok(meta) = std::fs::metadata(&s_yol)
                && let Ok(mtime) = meta.modified()
                && let Ok(gecen) = simdi.duration_since(mtime)
                && gecen.as_secs() < gun.saturating_mul(86_400)
            {
                continue;
            }
            paket_adaylar.push((k_ad.clone(), surum, s_yol));
        }
    }
    gecici_adaylar.sort();
    paket_adaylar.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));

    if gecici_adaylar.is_empty() && paket_adaylar.is_empty() {
        if yas_gun.is_none() && !tumu {
            return Ok(
                "Bozuk veya yarım kalmış geçici önbellek girdisi bulunamadı.\n\
                 Not: Doğrulanmış paketler bu bilgisayardaki diğer projelerin çevrimdışı derlemelerini korumak için varsayılan modda silinmez. Eski veya tüm önbelleği hedeflemek için `--yas <gün>` veya `--tumu` kullan.\n"
                    .into(),
            );
        }
        return Ok("Temizlenecek önbellek paketi bulunamadı.\n".into());
    }

    let mut liste = String::new();
    if !gecici_adaylar.is_empty() {
        liste.push_str("Silinecek geçici/yarım kalmış önbellek girdileri:\n");
        for g in &gecici_adaylar {
            liste.push_str(&format!("- {}\n", g.display()));
        }
    }
    if !paket_adaylar.is_empty() {
        liste.push_str("Silinecek önbellek paketleri:\n");
        for (k, s, _) in &paket_adaylar {
            liste.push_str(&format!("- {k} {s}\n"));
        }
    }
    if yas_gun.is_some() || tumu {
        liste.push_str(
            "\nUyarı: Paket önbelleği bu bilgisayardaki tüm KADİR projeleri tarafından ortak kullanılır. Bu paketlerin silinmesi başka projelerin çevrimdışı derlemelerini etkileyebilir.\n",
        );
    }

    if !onayla && !etkilesimli_onay_al(&liste, baglam) {
        return Ok(format!(
            "{liste}\nÖnizleme modu: Hiçbir dosya silinmedi. Silmek için `--onayla` bayrağını ekle.\n"
        ));
    }

    let mut silinen = 0usize;
    for g in &gecici_adaylar {
        let res = if g.is_dir() {
            std::fs::remove_dir_all(g)
        } else {
            std::fs::remove_file(g)
        };
        res.map_err(|e| {
            format!(
                "Geçici önbellek girdisi silinemedi (`{}`): {e}",
                g.display()
            )
        })?;
        silinen += 1;
    }
    for (k, s, yol) in &paket_adaylar {
        let kilit_dosyasi = yol
            .parent()
            .map(|p| p.join(format!("{s}.kilit")))
            .unwrap_or_else(|| yol.with_extension("kilit"));
        if kilit_dosyasi.exists() {
            return Err(format!(
                "`{k} {s}` paketi şu anda başka bir kurulum kilidi (`{}`) tarafından kullanılıyor; silinemedi.",
                kilit_dosyasi.display()
            ));
        }
        std::fs::remove_dir_all(yol).map_err(|e| {
            format!(
                "`{k} {s}` önbellek dizini silinemedi (`{}`): {e}",
                yol.display()
            )
        })?;
        silinen += 1;
    }

    Ok(format!("{liste}\n{silinen} önbellek girdisi silindi.\n"))
}
