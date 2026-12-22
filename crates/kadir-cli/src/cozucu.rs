//! Aşama 9C: Bağımsız Paket Kataloğu arayüzü ve Deterministik Geri İzlemeli SemVer Sürüm Çözümleyicisi.

use crate::kilit::{KILIT_SURUMU, KilitDosyasi, KilitPaketi};
use crate::manifest::{
    BagimlilikKaynagi, Manifest, ManifestHata, SemVer, SurumAraligi, parse_semver,
};
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Debug)]
pub struct KatalogBagimliligi {
    #[allow(dead_code)]
    pub ad: String,
    pub kimlik: String,
    pub aralik: SurumAraligi,
}

#[derive(Clone, Debug)]
pub struct KatalogPaketi {
    pub ad: String,
    pub kimlik: String,
    pub surum: SemVer,
    pub kaynak: String,
    pub kadir_surumu: Option<SurumAraligi>,
    pub kaldirildi: bool,
    /// Not: 9C'de gerçek indirme yapılmaz; test kataloğu yer tutucu özetleri taşır.
    pub arsiv_sha256: String,
    pub agac_sha256: String,
    pub bagimliliklar: Vec<KatalogBagimliligi>,
}

/// Ağ/HTTP/TLS'ten bağımsız paket sürüm kataloğu arayüzü (9E'de imzalı merkezi depo tarafından uygulanır).
pub trait PaketKatalogu {
    fn adaylari_getir(&self, kimlik: &str) -> Result<Vec<KatalogPaketi>, ManifestHata>;
    fn ad_ile_kimlik_bul(&self, ad: &str) -> Result<Option<String>, ManifestHata>;
}

/// 9C birim ve entegrasyon testleri için bellek içi katalog.
#[allow(dead_code)]
#[derive(Default)]
pub struct BellekKatalogu {
    paketler: BTreeMap<String, Vec<KatalogPaketi>>,
    ad_indeksi: BTreeMap<String, String>,
}

#[allow(dead_code)]
impl BellekKatalogu {
    pub fn ekle(&mut self, pkt: KatalogPaketi) -> Result<(), ManifestHata> {
        if let Some(mevcut) = self.ad_indeksi.get(&pkt.ad)
            && mevcut != &pkt.kimlik
        {
            return Err(ManifestHata::yeni(
                "K0436",
                None,
                format!(
                    "`{}` paket adı hem `{mevcut}` hem `{}` kimliklerine yönlendirilemez.",
                    pkt.ad, pkt.kimlik
                ),
            ));
        }
        self.ad_indeksi.insert(pkt.ad.clone(), pkt.kimlik.clone());
        self.paketler
            .entry(pkt.kimlik.clone())
            .or_default()
            .push(pkt);
        Ok(())
    }
}

impl PaketKatalogu for BellekKatalogu {
    fn adaylari_getir(&self, kimlik: &str) -> Result<Vec<KatalogPaketi>, ManifestHata> {
        Ok(self.paketler.get(kimlik).cloned().unwrap_or_default())
    }

    fn ad_ile_kimlik_bul(&self, ad: &str) -> Result<Option<String>, ManifestHata> {
        Ok(self.ad_indeksi.get(ad).cloned())
    }
}

#[derive(Clone, Copy, Debug)]
pub struct CozumSinirlari {
    pub max_dugum: usize,
    pub max_derinlik: usize,
    pub max_aday_per_paket: usize,
    pub max_deneme: usize,
    pub max_aralik_kosul: usize,
}

impl Default for CozumSinirlari {
    fn default() -> Self {
        Self {
            max_dugum: 256,
            max_derinlik: 32,
            max_aday_per_paket: 128,
            max_deneme: 10_000,
            max_aralik_kosul: 32,
        }
    }
}

#[derive(Clone, Debug)]
struct IstekKaydi {
    isteyen: String,
    aralik: SurumAraligi,
    derinlik: usize,
}

struct CozucuDurum<'a, K: PaketKatalogu> {
    katalog: &'a K,
    derleyici_surumu: &'a SemVer,
    sinirlar: CozumSinirlari,
    deneme_sayisi: usize,
    en_iyi_hata: Option<ManifestHata>,
}

impl<'a, K: PaketKatalogu> CozucuDurum<'a, K> {
    fn adaylari_dogrula_ve_sirala(
        &self,
        kimlik: &str,
        istekler: &[IstekKaydi],
    ) -> Result<(Vec<KatalogPaketi>, Option<String>), ManifestHata> {
        let mut ham = self.katalog.adaylari_getir(kimlik)?;
        if ham.is_empty() {
            return Err(ManifestHata::yeni(
                "K0430",
                None,
                format!("`{kimlik}` paketi katalogda bulunamadı."),
            ));
        }
        if ham.len() > self.sinirlar.max_aday_per_paket {
            return Err(ManifestHata::yeni(
                "K0437",
                None,
                format!(
                    "`{kimlik}` paketi için aday sürüm sayısı sınırı ({}) aşıldı.",
                    self.sinirlar.max_aday_per_paket
                ),
            ));
        }

        // İndeks tutarlılığı: kimlik eşleşmesi ve aynı SemVer önceliğinde tek aday kuralı
        for p in &ham {
            if p.kimlik != kimlik {
                return Err(ManifestHata::yeni(
                    "K0436",
                    None,
                    format!(
                        "İndeks kimlik uyuşmazlığı: `{kimlik}` istendi, ancak `{}` geldi.",
                        p.kimlik
                    ),
                ));
            }
        }
        // Deterministik sıralama: en yeniden en eskiye
        ham.sort_by(|a, b| b.surum.cmp_precedence(&a.surum));
        for w in ham.windows(2) {
            if w[0].surum.cmp_precedence(&w[1].surum) == std::cmp::Ordering::Equal {
                return Err(ManifestHata::yeni(
                    "K0435",
                    None,
                    format!(
                        "`{kimlik}` paketi için aynı SemVer önceliğine sahip birden fazla sürüm adayı (`{}` ve `{}`) bulundu.",
                        w[0].surum, w[1].surum
                    ),
                ));
            }
        }

        let mut yanked_elendi = 0usize;
        let mut derleyici_elendi = 0usize;
        let mut uygun = Vec::new();
        for p in ham {
            if p.kaldirildi {
                yanked_elendi += 1;
                continue;
            }
            if let Some(ref ks) = p.kadir_surumu
                && !ks.eslesir(self.derleyici_surumu)
            {
                derleyici_elendi += 1;
                continue;
            }
            if istekler.iter().all(|req| req.aralik.eslesir(&p.surum)) {
                uygun.push(p);
            }
        }

        let not = if uygun.is_empty() {
            let mut parcalar = Vec::new();
            if yanked_elendi > 0 {
                parcalar.push(format!(
                    "{yanked_elendi} kullanımdan kaldırılmış (yanked) sürüm elendi"
                ));
            }
            if derleyici_elendi > 0 {
                parcalar.push(format!(
                    "{derleyici_elendi} sürüm KADİR {} ile uyumsuz olduğu için elendi",
                    self.derleyici_surumu
                ));
            }
            if parcalar.is_empty() {
                None
            } else {
                Some(parcalar.join("; "))
            }
        } else {
            None
        };

        Ok((uygun, not))
    }

    fn dongu_denetle(secilenler: &BTreeMap<String, KatalogPaketi>) -> Result<(), ManifestHata> {
        let mut durum: HashMap<&str, u8> = HashMap::new();
        let mut yigin: Vec<&str> = Vec::new();
        fn dfs<'x>(
            node: &'x str,
            secilenler: &'x BTreeMap<String, KatalogPaketi>,
            durum: &mut HashMap<&'x str, u8>,
            yigin: &mut Vec<&'x str>,
        ) -> Result<(), ManifestHata> {
            durum.insert(node, 1);
            yigin.push(node);
            if let Some(pkt) = secilenler.get(node) {
                for dep in &pkt.bagimliliklar {
                    let nxt = dep.kimlik.as_str();
                    match durum.get(nxt).copied().unwrap_or(0) {
                        1 => {
                            let pos = yigin.iter().position(|&x| x == nxt).unwrap_or(0);
                            let mut zincir: Vec<String> =
                                yigin[pos..].iter().map(|s| format!("  -> {s}")).collect();
                            zincir.push(format!("  -> {nxt}"));
                            return Err(ManifestHata::yeni(
                                "K0433",
                                None,
                                format!(
                                    "Döngüsel paket bağımlılığı bulundu:\n{}",
                                    zincir.join("\n")
                                ),
                            ));
                        }
                        0 if secilenler.contains_key(nxt) => {
                            dfs(nxt, secilenler, durum, yigin)?;
                        }
                        _ => {}
                    }
                }
            }
            yigin.pop();
            durum.insert(node, 2);
            Ok(())
        }
        for k in secilenler.keys() {
            if durum.get(k.as_str()).copied().unwrap_or(0) == 0 {
                dfs(k.as_str(), secilenler, &mut durum, &mut yigin)?;
            }
        }
        Ok(())
    }

    fn coz_adim(
        &mut self,
        secilenler: &mut BTreeMap<String, KatalogPaketi>,
        kalan: &BTreeMap<String, Vec<IstekKaydi>>,
    ) -> Result<Option<BTreeMap<String, KatalogPaketi>>, ManifestHata> {
        if secilenler.len() + kalan.len() > self.sinirlar.max_dugum {
            return Err(ManifestHata::yeni(
                "K0437",
                None,
                format!(
                    "Bağımlılık grafiği düğüm sayısı sınırı ({}) aşıldı.",
                    self.sinirlar.max_dugum
                ),
            ));
        }
        let Some((hedef_kimlik, istekler)) = kalan.iter().next() else {
            Self::dongu_denetle(secilenler)?;
            return Ok(Some(secilenler.clone()));
        };
        let hedef_kimlik = hedef_kimlik.clone();
        let istekler = istekler.clone();

        for req in &istekler {
            if req.derinlik > self.sinirlar.max_derinlik {
                return Err(ManifestHata::yeni(
                    "K0437",
                    None,
                    format!(
                        "Bağımlılık derinliği sınırı ({}) aşıldı (`{hedef_kimlik}`).",
                        self.sinirlar.max_derinlik
                    ),
                ));
            }
            if req.aralik.kosullar.len() > self.sinirlar.max_aralik_kosul {
                return Err(ManifestHata::yeni(
                    "K0437",
                    None,
                    format!(
                        "`{hedef_kimlik}` için sürüm aralığı koşul sayısı sınırı ({}) aşıldı.",
                        self.sinirlar.max_aralik_kosul
                    ),
                ));
            }
        }

        let (adaylar, eleme_notu) = self.adaylari_dogrula_ve_sirala(&hedef_kimlik, &istekler)?;
        if adaylar.is_empty() {
            let mut satirlar: Vec<String> = istekler
                .iter()
                .map(|r| format!("- {}: {}", r.isteyen, r.aralik.ham))
                .collect();
            satirlar.sort();
            let ek_not = eleme_notu
                .map(|n| format!("\nNot: {n}."))
                .unwrap_or_default();
            self.en_iyi_hata = Some(ManifestHata::yeni(
                "K0431",
                None,
                format!(
                    "Sürüm çakışması bulundu.\n`{hedef_kimlik}` paketi için uyumlu tek bir sürüm bulunamadı.\nİsteyen paketler:\n{}\nTek sürüm kuralı nedeniyle tüm gereksinimler aynı anda karşılanamıyor.{ek_not}",
                    satirlar.join("\n")
                ),
            ));
            return Ok(None);
        }

        let mut yeni_kalan_temel = kalan.clone();
        yeni_kalan_temel.remove(&hedef_kimlik);

        for aday in adaylar {
            self.deneme_sayisi += 1;
            if self.deneme_sayisi > self.sinirlar.max_deneme {
                return Err(ManifestHata::yeni(
                    "K0437",
                    None,
                    format!(
                        "Çözümleyici geri izleme deneme sınırı ({}) aşıldı.",
                        self.sinirlar.max_deneme
                    ),
                ));
            }

            let mut cakisma_var = false;
            let mut sonraki_kalan = yeni_kalan_temel.clone();
            let max_d = istekler.iter().map(|r| r.derinlik).max().unwrap_or(1);

            for dep in &aday.bagimliliklar {
                if dep.kimlik == aday.kimlik {
                    return Err(ManifestHata::yeni(
                        "K0433",
                        None,
                        format!(
                            "Döngüsel paket bağımlılığı bulundu:\n  -> {}\n  -> {}",
                            aday.kimlik, aday.kimlik
                        ),
                    ));
                }
                let yeni_istek = IstekKaydi {
                    isteyen: format!("{} {}", aday.ad, aday.surum),
                    aralik: dep.aralik.clone(),
                    derinlik: max_d + 1,
                };
                if let Some(secili) = secilenler.get(&dep.kimlik) {
                    if !dep.aralik.eslesir(&secili.surum) {
                        self.en_iyi_hata = Some(ManifestHata::yeni(
                            "K0431",
                            None,
                            format!(
                                "Sürüm çakışması bulundu.\n`{}` paketi için `{}` tarafından istenen `{}` ile seçili `{}` sürümü uyuşmuyor.",
                                dep.kimlik, yeni_istek.isteyen, dep.aralik.ham, secili.surum
                            ),
                        ));
                        cakisma_var = true;
                        break;
                    }
                } else {
                    sonraki_kalan
                        .entry(dep.kimlik.clone())
                        .or_default()
                        .push(yeni_istek);
                }
            }
            if cakisma_var {
                continue;
            }

            secilenler.insert(hedef_kimlik.clone(), aday);
            Self::dongu_denetle(secilenler)?;
            if let Some(sonuc) = self.coz_adim(secilenler, &sonraki_kalan)? {
                return Ok(Some(sonuc));
            }
            secilenler.remove(&hedef_kimlik);
        }

        Ok(None)
    }
}

/// Kök manifestin tüm doğrudan ve geçişli bağımlılıklarını deterministik geri izlemeyle çözer
/// ve `KilitDosyasi` modelini üretir.
#[allow(dead_code)]
pub fn bagimliliklari_coz<K: PaketKatalogu>(
    manifest: &Manifest,
    derleyici_surumu_str: &str,
    katalog: &K,
    sinirlar: CozumSinirlari,
) -> Result<KilitDosyasi, ManifestHata> {
    let derleyici_surumu = parse_semver(derleyici_surumu_str, None)?;
    let mut baslangic_kalan: BTreeMap<String, Vec<IstekKaydi>> = BTreeMap::new();

    for (ad, spec) in &manifest.bagimliliklar {
        let aralik = match &spec.kaynak {
            BagimlilikKaynagi::Merkezi(a) => a.clone(),
            BagimlilikKaynagi::YerelYol(y) => {
                return Err(ManifestHata::yeni(
                    "K0438",
                    None,
                    format!(
                        "`{ad}` yerel klasör bağımlılığı (`{y}`) katalog üzerinden çözümlenemez."
                    ),
                ));
            }
        };
        let kimlik = if let Some(ref km) = spec.kimlik {
            if let Some(indeks_km) = katalog.ad_ile_kimlik_bul(ad)?
                && indeks_km != *km
            {
                return Err(ManifestHata::yeni(
                    "K0436",
                    None,
                    format!(
                        "`{ad}` paketi manifestte `{km}` kimliğiyle istenmiş ama katalogda `{indeks_km}` kimliğine bağlı."
                    ),
                ));
            }
            km.clone()
        } else {
            katalog.ad_ile_kimlik_bul(ad)?.ok_or_else(|| {
                ManifestHata::yeni(
                    "K0430",
                    None,
                    format!("`{ad}` paketi katalogda bulunamadı."),
                )
            })?
        };
        baslangic_kalan.entry(kimlik).or_default().push(IstekKaydi {
            isteyen: format!("{} {}", manifest.ad, manifest.surum),
            aralik,
            derinlik: 1,
        });
    }

    let mut durum = CozucuDurum {
        katalog,
        derleyici_surumu: &derleyici_surumu,
        sinirlar,
        deneme_sayisi: 0,
        en_iyi_hata: None,
    };
    let mut secilenler = BTreeMap::new();
    match durum.coz_adim(&mut secilenler, &baslangic_kalan)? {
        Some(cozum) => {
            let mut paketler = Vec::with_capacity(cozum.len());
            for pkt in cozum.values() {
                let mut deps = Vec::with_capacity(pkt.bagimliliklar.len());
                for d in &pkt.bagimliliklar {
                    let d_surum = &cozum[&d.kimlik].surum;
                    deps.push(format!("{}={}", d.kimlik, d_surum));
                }
                deps.sort();
                deps.dedup();
                paketler.push(KilitPaketi {
                    ad: pkt.ad.clone(),
                    kimlik: pkt.kimlik.clone(),
                    surum: pkt.surum.clone(),
                    kaynak: pkt.kaynak.clone(),
                    arsiv_sha256: pkt.arsiv_sha256.clone(),
                    agac_sha256: pkt.agac_sha256.clone(),
                    bagimliliklar: deps,
                });
            }
            paketler.sort_by(|a, b| a.kimlik.cmp(&b.kimlik));
            Ok(KilitDosyasi {
                kilit_surumu: KILIT_SURUMU,
                manifest_sha256: manifest.manifest_sha256.clone(),
                paketler,
            })
        }
        None => Err(durum.en_iyi_hata.unwrap_or_else(|| {
            ManifestHata::yeni(
                "K0431",
                None,
                "Bağımlılıklar uyumlu bir sürüm kümesiyle çözümlenemedi.",
            )
        })),
    }
}
