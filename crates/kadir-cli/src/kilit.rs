//! Aşama 9B: `kadir.lock` kilit dosyası veri modeli, yapısal doğrulayıcı ve deterministik atomik yazıcı.

use crate::manifest::{
    ManifestHata, SemVer, TomlVal, parse_semver, strip_toml_comment, validate_paket_adi,
    validate_paket_kimligi,
};
use std::collections::{BTreeMap, HashMap};
use std::io::Write;
use std::path::Path;

pub const KILIT_SURUMU: u32 = 1;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KilitPaketi {
    pub ad: String,
    pub kimlik: String,
    pub surum: SemVer,
    pub kaynak: String,
    pub arsiv_sha256: String,
    pub agac_sha256: String,
    /// `"kimlik=surum"` biçiminde kesin bağımlılıklar (her zaman sıralı).
    pub bagimliliklar: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KilitDosyasi {
    pub kilit_surumu: u32,
    pub manifest_sha256: String,
    pub paketler: Vec<KilitPaketi>,
}

pub fn validate_sha256_hex(
    s: &str,
    alan: &str,
    satir: Option<usize>,
) -> Result<String, ManifestHata> {
    let t = s.trim();
    if t.len() != 64
        || !t
            .chars()
            .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
    {
        return Err(ManifestHata::yeni(
            "K0422",
            satir,
            format!(
                "`{alan}` için geçersiz SHA-256 özeti `{s}` (64 karakter küçük harf hexadecimal bekleniyor)."
            ),
        ));
    }
    Ok(t.to_string())
}

fn parse_toml_scalar_or_array(
    lines: &[&str],
    idx: &mut usize,
) -> Result<(String, TomlVal, usize), ManifestHata> {
    let start_line = *idx + 1;
    let clean = strip_toml_comment(lines[*idx]).trim();
    let Some((k_raw, v_raw)) = clean.split_once('=') else {
        return Err(ManifestHata::yeni(
            "K0420",
            Some(start_line),
            "Kilit dosyasında geçersiz TOML satırı; `anahtar = değer` bekleniyor.",
        ));
    };
    let key = k_raw.trim().to_string();
    if key.is_empty() {
        return Err(ManifestHata::yeni(
            "K0420",
            Some(start_line),
            "Kilit dosyasında boş anahtar.",
        ));
    }
    let mut val_buf = v_raw.trim().to_string();
    if val_buf.starts_with('[') && !val_buf.ends_with(']') {
        while *idx + 1 < lines.len() {
            *idx += 1;
            let next_clean = strip_toml_comment(lines[*idx]).trim();
            val_buf.push(' ');
            val_buf.push_str(next_clean);
            if next_clean.ends_with(']') {
                break;
            }
        }
    }
    let val_trim = val_buf.trim();
    if val_trim.starts_with('"') {
        if !val_trim.ends_with('"') || val_trim.len() < 2 {
            return Err(ManifestHata::yeni(
                "K0420",
                Some(start_line),
                "Kilit dosyasında kapanmamış metin değeri.",
            ));
        }
        return Ok((
            key,
            TomlVal::Str(val_trim[1..val_trim.len() - 1].to_string(), start_line),
            start_line,
        ));
    }
    if val_trim.starts_with('[') {
        if !val_trim.ends_with(']') {
            return Err(ManifestHata::yeni(
                "K0420",
                Some(start_line),
                "Kilit dosyasında kapanmamış dizi.",
            ));
        }
        let inner = val_trim[1..val_trim.len() - 1].trim();
        let mut items = Vec::new();
        if !inner.is_empty() {
            for part in inner.split(',') {
                let pt = part.trim();
                if pt.is_empty() {
                    continue;
                }
                if !pt.starts_with('"') || !pt.ends_with('"') || pt.len() < 2 {
                    return Err(ManifestHata::yeni(
                        "K0420",
                        Some(start_line),
                        format!("Dizi öğesi tırnak içinde metin olmalıdır: `{pt}`."),
                    ));
                }
                items.push((pt[1..pt.len() - 1].to_string(), start_line));
            }
        }
        return Ok((key, TomlVal::Array(items, start_line), start_line));
    }
    if val_trim.chars().all(|c| c.is_ascii_digit()) && !val_trim.is_empty() {
        return Ok((
            key,
            TomlVal::Str(format!("__INT__:{val_trim}"), start_line),
            start_line,
        ));
    }
    Err(ManifestHata::yeni(
        "K0420",
        Some(start_line),
        format!("Kilit dosyasında tanınmayan değer biçimi: `{val_trim}`."),
    ))
}

impl KilitDosyasi {
    pub fn parse_and_validate(
        src: &str,
        expected_manifest_sha256: Option<&str>,
    ) -> Result<Self, ManifestHata> {
        let lines: Vec<&str> = src.lines().collect();
        let mut header: BTreeMap<String, TomlVal> = BTreeMap::new();
        let mut raw_blocks: Vec<(usize, BTreeMap<String, TomlVal>)> = Vec::new();
        let mut in_pkg = false;

        let mut i = 0;
        while i < lines.len() {
            let line_no = i + 1;
            let clean = strip_toml_comment(lines[i]).trim();
            if clean.is_empty() {
                i += 1;
                continue;
            }
            if clean == "[[paketler]]" {
                in_pkg = true;
                raw_blocks.push((line_no, BTreeMap::new()));
                i += 1;
                continue;
            }
            if clean.starts_with('[') {
                return Err(ManifestHata::yeni(
                    "K0420",
                    Some(line_no),
                    format!("Kilit dosyasında beklenmeyen bölüm başlığı: `{clean}`."),
                ));
            }
            let (k, v, lno) = parse_toml_scalar_or_array(&lines, &mut i)?;
            let target = if in_pkg {
                &mut raw_blocks.last_mut().unwrap().1
            } else {
                &mut header
            };
            if target.contains_key(&k) {
                return Err(ManifestHata::yeni(
                    "K0420",
                    Some(lno),
                    format!("`{k}` anahtarı aynı blokta yinelenmiş."),
                ));
            }
            target.insert(k, v);
            i += 1;
        }

        let kilit_surumu = match header.get("kilit_surumu") {
            Some(TomlVal::Str(s, l)) => {
                let raw = s.strip_prefix("__INT__:").ok_or_else(|| {
                    ManifestHata::yeni(
                        "K0421",
                        Some(*l),
                        "`kilit_surumu` tam sayı olmalıdır (`kilit_surumu = 1`).",
                    )
                })?;
                let v = raw.parse::<u32>().map_err(|_| {
                    ManifestHata::yeni("K0421", Some(*l), "Geçersiz `kilit_surumu`.")
                })?;
                if v != KILIT_SURUMU {
                    return Err(ManifestHata::yeni(
                        "K0421",
                        Some(*l),
                        format!("Desteklenmeyen kilit sürümü: {v} (beklenen: {KILIT_SURUMU})."),
                    ));
                }
                v
            }
            Some(TomlVal::Array(_, l) | TomlVal::InlineTable(_, l)) => {
                return Err(ManifestHata::yeni(
                    "K0421",
                    Some(*l),
                    "`kilit_surumu` tam sayı olmalıdır.",
                ));
            }
            None => {
                return Err(ManifestHata::yeni(
                    "K0421",
                    Some(1),
                    "Kilit dosyasında `kilit_surumu` eksik.",
                ));
            }
        };

        let manifest_sha256 = match header.get("manifest_sha256") {
            Some(TomlVal::Str(s, l)) if !s.starts_with("__INT__:") => {
                validate_sha256_hex(s, "manifest_sha256", Some(*l))?
            }
            Some(TomlVal::Str(_, l) | TomlVal::Array(_, l) | TomlVal::InlineTable(_, l)) => {
                return Err(ManifestHata::yeni(
                    "K0422",
                    Some(*l),
                    "`manifest_sha256` metin olmalıdır.",
                ));
            }
            None => {
                return Err(ManifestHata::yeni(
                    "K0422",
                    Some(1),
                    "Kilit dosyasında `manifest_sha256` alanı eksik.",
                ));
            }
        };

        if let Some(exp) = expected_manifest_sha256
            && manifest_sha256 != exp
        {
            return Err(ManifestHata::yeni(
                "K0427",
                Some(1),
                "Manifest (`kadir.toml`) ile kilit dosyası (`kadir.lock`) uyuşmuyor; `kadir paket kur` veya `kadir paket güncelle` çalıştırılmalıdır.",
            ));
        }

        let mut paketler = Vec::with_capacity(raw_blocks.len());
        let mut seen_kimlik: HashMap<String, SemVer> = HashMap::new();

        for (blk_line, map) in raw_blocks {
            for k in map.keys() {
                if !matches!(
                    k.as_str(),
                    "ad" | "kimlik"
                        | "surum"
                        | "kaynak"
                        | "arsiv_sha256"
                        | "agac_sha256"
                        | "bagimliliklar"
                ) {
                    return Err(ManifestHata::yeni(
                        "K0420",
                        Some(blk_line),
                        format!("`[[paketler]]` bloğunda tanınmayan alan: `{k}`."),
                    ));
                }
            }
            let get_str = |alan: &str| -> Result<(String, usize), ManifestHata> {
                match map.get(alan) {
                    Some(TomlVal::Str(s, l)) if !s.starts_with("__INT__:") => Ok((s.clone(), *l)),
                    Some(
                        TomlVal::Str(_, l) | TomlVal::Array(_, l) | TomlVal::InlineTable(_, l),
                    ) => Err(ManifestHata::yeni(
                        "K0420",
                        Some(*l),
                        format!("`{alan}` metin olmalıdır."),
                    )),
                    None => Err(ManifestHata::yeni(
                        "K0420",
                        Some(blk_line),
                        format!("`[[paketler]]` içinde `{alan}` alanı zorunludur."),
                    )),
                }
            };

            let (ad_raw, ad_l) = get_str("ad")?;
            let ad = validate_paket_adi(&ad_raw, Some(ad_l))?;
            let (km_raw, km_l) = get_str("kimlik")?;
            let kimlik = validate_paket_kimligi(&km_raw, Some(km_l))?;
            let (sr_raw, sr_l) = get_str("surum")?;
            let surum = parse_semver(&sr_raw, Some(sr_l))?;
            let (kaynak, kay_l) = get_str("kaynak")?;
            if kaynak.trim().is_empty() {
                return Err(ManifestHata::yeni(
                    "K0420",
                    Some(kay_l),
                    "`kaynak` alanı boş olamaz.",
                ));
            }
            let (ar_raw, ar_l) = get_str("arsiv_sha256")?;
            let arsiv_sha256 = validate_sha256_hex(&ar_raw, "arsiv_sha256", Some(ar_l))?;
            let (ag_raw, ag_l) = get_str("agac_sha256")?;
            let agac_sha256 = validate_sha256_hex(&ag_raw, "agac_sha256", Some(ag_l))?;

            let mut bagimliliklar = Vec::new();
            if let Some(v) = map.get("bagimliliklar") {
                let TomlVal::Array(items, _) = v else {
                    return Err(ManifestHata::yeni(
                        "K0420",
                        Some(blk_line),
                        "`bagimliliklar` alanı dizi (`[...]`) olmalıdır.",
                    ));
                };
                for (item, il) in items {
                    let Some((dep_km, dep_sr)) = item.split_once('=') else {
                        return Err(ManifestHata::yeni(
                            "K0424",
                            Some(*il),
                            format!(
                                "Geçersiz kilit bağımlılığı `{item}`; `kimlik=surum` bekleniyor."
                            ),
                        ));
                    };
                    let dk = validate_paket_kimligi(dep_km, Some(*il))?;
                    let ds = parse_semver(dep_sr, Some(*il))?;
                    bagimliliklar.push(format!("{dk}={ds}"));
                }
            }
            bagimliliklar.sort();
            bagimliliklar.dedup();

            if let Some(prev_surum) = seen_kimlik.get(&kimlik) {
                if prev_surum == &surum {
                    return Err(ManifestHata::yeni(
                        "K0423",
                        Some(blk_line),
                        format!("`{kimlik}` paket kimliği kilit dosyasında yinelenmiş."),
                    ));
                }
                return Err(ManifestHata::yeni(
                    "K0423",
                    Some(blk_line),
                    format!(
                        "`{kimlik}` paketi için birden fazla sürüm (`{prev_surum}` ve `{surum}`) kilitlenemez."
                    ),
                ));
            }
            seen_kimlik.insert(kimlik.clone(), surum.clone());
            paketler.push(KilitPaketi {
                ad,
                kimlik,
                surum,
                kaynak: kaynak.trim().to_string(),
                arsiv_sha256,
                agac_sha256,
                bagimliliklar,
            });
        }

        // Bağımlılık grafiği tutarlılık kontrolü: eksik düğüm, sürüm uyuşmazlığı, döngü
        let pkg_map: HashMap<&str, &SemVer> = paketler
            .iter()
            .map(|p| (p.kimlik.as_str(), &p.surum))
            .collect();
        let mut adj: HashMap<&str, Vec<&str>> = HashMap::new();
        for p in &paketler {
            let mut edges = Vec::new();
            for dep in &p.bagimliliklar {
                let (dk, ds) = dep.split_once('=').unwrap();
                if dk == p.kimlik {
                    return Err(ManifestHata::yeni(
                        "K0425",
                        None,
                        format!("`{}` paketi kendisine bağımlı olamaz.", p.kimlik),
                    ));
                }
                let Some(&target_ver) = pkg_map.get(dk) else {
                    return Err(ManifestHata::yeni(
                        "K0424",
                        None,
                        format!(
                            "`{}` paketinin bağımlı olduğu `{dk}` paketi kilit dosyasında eksik.",
                            p.kimlik
                        ),
                    ));
                };
                if target_ver.to_string() != ds {
                    return Err(ManifestHata::yeni(
                        "K0424",
                        None,
                        format!(
                            "`{}` paketi `{dk}={ds}` istiyor, ancak kilit dosyasında `{dk}={target_ver}` var.",
                            p.kimlik
                        ),
                    ));
                }
                edges.push(dk);
            }
            adj.insert(p.kimlik.as_str(), edges);
        }

        // DFS ile döngüsel bağımlılık tespiti
        let mut state: HashMap<&str, u8> = HashMap::new(); // 0=unvisited, 1=visiting, 2=done
        let mut stack: Vec<&str> = Vec::new();
        fn dfs<'a>(
            node: &'a str,
            adj: &HashMap<&'a str, Vec<&'a str>>,
            state: &mut HashMap<&'a str, u8>,
            stack: &mut Vec<&'a str>,
        ) -> Result<(), ManifestHata> {
            state.insert(node, 1);
            stack.push(node);
            if let Some(edges) = adj.get(node) {
                for &nxt in edges {
                    match state.get(nxt).copied().unwrap_or(0) {
                        1 => {
                            let pos = stack.iter().position(|&x| x == nxt).unwrap_or(0);
                            let mut cyc: Vec<&str> = stack[pos..].to_vec();
                            cyc.push(nxt);
                            return Err(ManifestHata::yeni(
                                "K0426",
                                None,
                                format!(
                                    "Kilit dosyasında döngüsel bağımlılık tespit edildi: {}",
                                    cyc.join(" -> ")
                                ),
                            ));
                        }
                        0 => dfs(nxt, adj, state, stack)?,
                        _ => {}
                    }
                }
            }
            stack.pop();
            state.insert(node, 2);
            Ok(())
        }
        for p in &paketler {
            if state.get(p.kimlik.as_str()).copied().unwrap_or(0) == 0 {
                dfs(p.kimlik.as_str(), &adj, &mut state, &mut stack)?;
            }
        }

        paketler.sort_by(|a, b| a.kimlik.cmp(&b.kimlik));
        Ok(Self {
            kilit_surumu,
            manifest_sha256,
            paketler,
        })
    }

    /// Aynı veri modelinden her bilgisayarda baytı baytına aynı `kadir.lock` metnini üretir.
    #[allow(dead_code)]
    pub fn to_deterministic_string(&self) -> String {
        let mut sorted = self.paketler.clone();
        sorted.sort_by(|a, b| a.kimlik.cmp(&b.kimlik));
        let mut out = format!(
            "kilit_surumu = {}\nmanifest_sha256 = \"{}\"\n",
            self.kilit_surumu, self.manifest_sha256
        );
        for p in &sorted {
            let mut deps = p.bagimliliklar.clone();
            deps.sort();
            deps.dedup();
            out.push_str("\n[[paketler]]\n");
            out.push_str(&format!("ad = \"{}\"\n", p.ad));
            out.push_str(&format!("kimlik = \"{}\"\n", p.kimlik));
            out.push_str(&format!("surum = \"{}\"\n", p.surum));
            out.push_str(&format!("kaynak = \"{}\"\n", p.kaynak));
            out.push_str(&format!("arsiv_sha256 = \"{}\"\n", p.arsiv_sha256));
            out.push_str(&format!("agac_sha256 = \"{}\"\n", p.agac_sha256));
            if deps.is_empty() {
                out.push_str("bagimliliklar = []\n");
            } else {
                out.push_str("bagimliliklar = [\n");
                for d in &deps {
                    out.push_str(&format!("    \"{d}\",\n"));
                }
                out.push_str("]\n");
            }
        }
        out
    }

    /// Geçici dosya + flush + fsync + atomik rename ile yarım yazımı önler.
    #[allow(dead_code)]
    pub fn atomic_write(&self, path: &Path) -> Result<(), ManifestHata> {
        let content = self.to_deterministic_string();
        let parent = path.parent().unwrap_or_else(|| Path::new("."));
        let fname = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("kadir.lock");
        let tmp_path = parent.join(format!(".{fname}.tmp.{}", std::process::id()));
        let write_res: std::io::Result<()> = (|| {
            let mut f = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&tmp_path)?;
            f.write_all(content.as_bytes())?;
            f.flush()?;
            f.sync_all()?;
            drop(f);
            std::fs::rename(&tmp_path, path)?;
            Ok(())
        })();
        if let Err(e) = write_res {
            let _ = std::fs::remove_file(&tmp_path);
            return Err(ManifestHata::yeni(
                "K0428",
                None,
                format!(
                    "`{}` yazılamadı (mevcut dosya korundu): {e}",
                    path.display()
                ),
            ));
        }
        Ok(())
    }
}
