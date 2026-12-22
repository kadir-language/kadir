//! Aşama 9B: `kadir.toml` manifest veri modeli, katı TOML ayrıştırıcı ve doğrulayıcı.

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManifestHata {
    pub kod: &'static str,
    pub satir: Option<usize>,
    pub mesaj: String,
}

impl ManifestHata {
    pub fn yeni(kod: &'static str, satir: Option<usize>, mesaj: impl Into<String>) -> Self {
        Self {
            kod,
            satir,
            mesaj: mesaj.into(),
        }
    }
}

impl fmt::Display for ManifestHata {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(s) = self.satir {
            write!(f, "hata[{}]: {}. satır: {}", self.kod, s, self.mesaj)
        } else {
            write!(f, "hata[{}]: {}", self.kod, self.mesaj)
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProjeTuru {
    Konsol,
    Masaustu,
    Android,
    Ios,
    Kutuphane,
}

impl ProjeTuru {
    pub fn as_str(self) -> &'static str {
        match self {
            ProjeTuru::Konsol => "konsol",
            ProjeTuru::Masaustu => "masaustu",
            ProjeTuru::Android => "android",
            ProjeTuru::Ios => "ios",
            ProjeTuru::Kutuphane => "kutuphane",
        }
    }
}

#[derive(Clone, Debug)]
pub struct SemVer {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub pre: Option<String>,
    pub build: Option<String>,
}

impl SemVer {
    /// SemVer 2.0 öncelik karşılaştırması (`+build` metaverisi önceliği etkilemez).
    pub fn cmp_precedence(&self, other: &Self) -> std::cmp::Ordering {
        use std::cmp::Ordering;
        match self
            .major
            .cmp(&other.major)
            .then_with(|| self.minor.cmp(&other.minor))
            .then_with(|| self.patch.cmp(&other.patch))
        {
            Ordering::Equal => {}
            ord => return ord,
        }
        match (&self.pre, &other.pre) {
            (None, None) => Ordering::Equal,
            // Kararlı sürüm ön-sürümden büyüktür.
            (None, Some(_)) => Ordering::Greater,
            (Some(_), None) => Ordering::Less,
            (Some(a), Some(b)) => {
                let mut ia = a.split('.');
                let mut ib = b.split('.');
                loop {
                    match (ia.next(), ib.next()) {
                        (None, None) => return Ordering::Equal,
                        (None, Some(_)) => return Ordering::Less,
                        (Some(_), None) => return Ordering::Greater,
                        (Some(sa), Some(sb)) => {
                            let na = sa.chars().all(|c| c.is_ascii_digit());
                            let nb = sb.chars().all(|c| c.is_ascii_digit());
                            let ord = match (na, nb) {
                                (true, true) => sa
                                    .parse::<u128>()
                                    .unwrap_or(u128::MAX)
                                    .cmp(&sb.parse::<u128>().unwrap_or(u128::MAX)),
                                (true, false) => Ordering::Less,
                                (false, true) => Ordering::Greater,
                                (false, false) => sa.cmp(sb),
                            };
                            if ord != Ordering::Equal {
                                return ord;
                            }
                        }
                    }
                }
            }
        }
    }
}

impl PartialEq for SemVer {
    fn eq(&self, other: &Self) -> bool {
        self.cmp_precedence(other) == std::cmp::Ordering::Equal
    }
}

impl Eq for SemVer {}

impl PartialOrd for SemVer {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for SemVer {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.cmp_precedence(other)
    }
}

impl fmt::Display for SemVer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        if let Some(p) = &self.pre {
            write!(f, "-{p}")?;
        }
        if let Some(b) = &self.build {
            write!(f, "+{b}")?;
        }
        Ok(())
    }
}

pub fn parse_semver(s: &str, satir: Option<usize>) -> Result<SemVer, ManifestHata> {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return Err(ManifestHata::yeni(
            "K0406",
            satir,
            "Sürüm bilgisi boş olamaz.",
        ));
    }
    let (without_build, build) = match trimmed.split_once('+') {
        Some((rest, b)) => {
            if b.is_empty()
                || !b.split('.').all(|seg| {
                    !seg.is_empty()
                        && seg
                            .chars()
                            .all(|ch| ch.is_ascii_alphanumeric() || ch == '-')
                })
            {
                return Err(ManifestHata::yeni(
                    "K0406",
                    satir,
                    format!("Geçersiz derleme metaverisi: `{trimmed}`."),
                ));
            }
            (rest, Some(b.to_string()))
        }
        None => (trimmed, None),
    };
    let (core, pre) = match without_build.split_once('-') {
        Some((c, p)) => {
            if p.is_empty()
                || !p.split('.').all(|seg| {
                    if seg.is_empty()
                        || !seg
                            .chars()
                            .all(|ch| ch.is_ascii_alphanumeric() || ch == '-')
                    {
                        return false;
                    }
                    // SemVer 2.0 §9: Sayısal ön-sürüm tanımlayıcısında baştaki 0 yasaktır.
                    if seg.chars().all(|ch| ch.is_ascii_digit())
                        && seg.len() > 1
                        && seg.starts_with('0')
                    {
                        return false;
                    }
                    true
                })
            {
                return Err(ManifestHata::yeni(
                    "K0406",
                    satir,
                    format!("Geçersiz ön-sürüm etiketi: `{trimmed}`."),
                ));
            }
            (c, Some(p.to_string()))
        }
        None => (without_build, None),
    };
    let parts: Vec<&str> = core.split('.').collect();
    if parts.len() != 3 {
        return Err(ManifestHata::yeni(
            "K0406",
            satir,
            format!(
                "Sürüm `MAJOR.MINOR.PATCH` biçiminde olmalıdır (ör. `1.2.0`), verilen: `{trimmed}`."
            ),
        ));
    }
    let mut nums = [0u64; 3];
    for (idx, p) in parts.iter().enumerate() {
        if p.is_empty()
            || (p.len() > 1 && p.starts_with('0'))
            || !p.chars().all(|c| c.is_ascii_digit())
        {
            return Err(ManifestHata::yeni(
                "K0406",
                satir,
                format!("Geçersiz sürüm numarası bileşeni `{p}` (`{trimmed}`)."),
            ));
        }
        nums[idx] = p.parse::<u64>().map_err(|_| {
            ManifestHata::yeni(
                "K0406",
                satir,
                format!("Sürüm sayısı taşması: `{trimmed}`."),
            )
        })?;
    }
    Ok(SemVer {
        major: nums[0],
        minor: nums[1],
        patch: nums[2],
        pre,
        build,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AralikKosulu {
    Esit(SemVer),
    Sapka(SemVer),
    Tilde(SemVer),
    BuyukEsit(SemVer),
    Kucuk(SemVer),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SurumAraligi {
    pub ham: String,
    pub kosullar: Vec<AralikKosulu>,
}

impl SurumAraligi {
    /// Aşama 9A/9C kurallarına göre `v` sürümünün aralığa uyup uymadığını denetler.
    /// Ön-sürümler yalnızca açık ve kesin `=MAJOR.MINOR.PATCH-pre` isteğiyle seçilebilir.
    pub fn eslesir(&self, v: &SemVer) -> bool {
        use std::cmp::Ordering;
        let stable_tuple = |x: &SemVer| SemVer {
            major: x.major,
            minor: x.minor,
            patch: x.patch,
            pre: None,
            build: None,
        };
        for k in &self.kosullar {
            let ok = match k {
                AralikKosulu::Esit(t) => v.cmp_precedence(t) == Ordering::Equal && v.pre == t.pre,
                AralikKosulu::BuyukEsit(t) => {
                    v.pre.is_none() && v.cmp_precedence(t) != Ordering::Less
                }
                AralikKosulu::Kucuk(t) => v.pre.is_none() && v.cmp_precedence(t) == Ordering::Less,
                AralikKosulu::Sapka(t) => {
                    if v.pre.is_some() || v.cmp_precedence(t) == Ordering::Less {
                        false
                    } else {
                        let upper = if t.major > 0 {
                            SemVer {
                                major: t.major + 1,
                                minor: 0,
                                patch: 0,
                                pre: None,
                                build: None,
                            }
                        } else if t.minor > 0 {
                            SemVer {
                                major: 0,
                                minor: t.minor + 1,
                                patch: 0,
                                pre: None,
                                build: None,
                            }
                        } else {
                            SemVer {
                                major: 0,
                                minor: 0,
                                patch: t.patch + 1,
                                pre: None,
                                build: None,
                            }
                        };
                        stable_tuple(v).cmp_precedence(&upper) == Ordering::Less
                    }
                }
                AralikKosulu::Tilde(t) => {
                    if v.pre.is_some() || v.cmp_precedence(t) == Ordering::Less {
                        false
                    } else {
                        let upper = SemVer {
                            major: t.major,
                            minor: t.minor + 1,
                            patch: 0,
                            pre: None,
                            build: None,
                        };
                        stable_tuple(v).cmp_precedence(&upper) == Ordering::Less
                    }
                }
            };
            if !ok {
                return false;
            }
        }
        true
    }
}

pub fn parse_surum_araligi(s: &str, satir: Option<usize>) -> Result<SurumAraligi, ManifestHata> {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return Err(ManifestHata::yeni(
            "K0407",
            satir,
            "Sürüm aralığı boş olamaz.",
        ));
    }
    let mut kosullar = Vec::new();
    for parca in trimmed.split(',') {
        let p = parca.trim();
        if p.is_empty() {
            return Err(ManifestHata::yeni(
                "K0407",
                satir,
                format!("Sürüm aralığında boş koşul var: `{trimmed}`."),
            ));
        }
        let k = if let Some(rest) = p.strip_prefix(">=") {
            AralikKosulu::BuyukEsit(parse_semver(rest, satir)?)
        } else if let Some(rest) = p.strip_prefix('^') {
            AralikKosulu::Sapka(parse_semver(rest, satir)?)
        } else if let Some(rest) = p.strip_prefix('~') {
            AralikKosulu::Tilde(parse_semver(rest, satir)?)
        } else if let Some(rest) = p.strip_prefix('=') {
            AralikKosulu::Esit(parse_semver(rest, satir)?)
        } else if let Some(rest) = p.strip_prefix('<') {
            AralikKosulu::Kucuk(parse_semver(rest, satir)?)
        } else {
            return Err(ManifestHata::yeni(
                "K0407",
                satir,
                format!(
                    "Geçersiz sürüm aralığı `{p}`. Desteklenen önekler: `^`, `~`, `=`, `>=`, `<`."
                ),
            ));
        };
        kosullar.push(k);
    }
    Ok(SurumAraligi {
        ham: trimmed.to_string(),
        kosullar,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BagimlilikKaynagi {
    Merkezi(SurumAraligi),
    YerelYol(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BagimlilikSpec {
    pub ad: String,
    pub kimlik: Option<String>,
    pub kaynak: BagimlilikKaynagi,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Manifest {
    pub ad: String,
    pub kimlik: Option<String>,
    pub surum: SemVer,
    pub tur: ProjeTuru,
    pub aciklama: Option<String>,
    pub yayimci: Option<String>,
    pub lisans: Option<String>,
    pub kadir_surumu: Option<SurumAraligi>,
    pub giris: String,
    pub platform_kimlik: Option<String>,
    pub moduller: BTreeMap<String, String>,
    pub bagimliliklar: BTreeMap<String, BagimlilikSpec>,
    pub manifest_sha256: String,
}

#[derive(Clone, Debug)]
pub(crate) enum TomlVal {
    Str(String, usize),
    InlineTable(BTreeMap<String, (String, usize)>, usize),
    Array(Vec<(String, usize)>, usize),
}

pub(crate) fn strip_toml_comment(line: &str) -> &str {
    let mut in_str = false;
    let mut esc = false;
    for (idx, ch) in line.char_indices() {
        if esc {
            esc = false;
            continue;
        }
        if in_str {
            if ch == '\\' {
                esc = true;
            } else if ch == '"' {
                in_str = false;
            }
        } else if ch == '"' {
            in_str = true;
        } else if ch == '#' {
            return &line[..idx];
        }
    }
    line
}

fn parse_toml_string(raw: &str, satir: usize) -> Result<String, ManifestHata> {
    let t = raw.trim();
    if !t.starts_with('"') || !t.ends_with('"') || t.len() < 2 {
        return Err(ManifestHata::yeni(
            "K0401",
            Some(satir),
            format!("Metin değeri tırnak (`\"...\"`) içinde olmalıdır, verilen: `{t}`."),
        ));
    }
    let inner = &t[1..t.len() - 1];
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('r') => out.push('\r'),
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some(other) => {
                    return Err(ManifestHata::yeni(
                        "K0401",
                        Some(satir),
                        format!("Bilinmeyen kaçış dizisi `\\{other}`."),
                    ));
                }
                None => {
                    return Err(ManifestHata::yeni(
                        "K0401",
                        Some(satir),
                        "Kapanmamış kaçış karakteri.",
                    ));
                }
            }
        } else {
            out.push(c);
        }
    }
    Ok(out)
}

fn parse_toml_value(raw: &str, satir: usize) -> Result<TomlVal, ManifestHata> {
    let t = raw.trim();
    if t.starts_with('"') {
        return Ok(TomlVal::Str(parse_toml_string(t, satir)?, satir));
    }
    if t.starts_with('{') {
        if !t.ends_with('}') {
            return Err(ManifestHata::yeni(
                "K0401",
                Some(satir),
                "Satır içi tablo (`{ ... }`) kapatılmamış.",
            ));
        }
        let inner = t[1..t.len() - 1].trim();
        let mut map = BTreeMap::new();
        if !inner.is_empty() {
            for part in inner.split(',') {
                let Some((k, v)) = part.split_once('=') else {
                    return Err(ManifestHata::yeni(
                        "K0401",
                        Some(satir),
                        "Satır içi tabloda `anahtar = \"değer\"` biçimi bekleniyor.",
                    ));
                };
                let key = k.trim().to_string();
                if map.contains_key(&key) {
                    return Err(ManifestHata::yeni(
                        "K0401",
                        Some(satir),
                        format!("Satır içi tabloda `{key}` anahtarı yinelenmiş."),
                    ));
                }
                let val = parse_toml_string(v, satir)?;
                map.insert(key, (val, satir));
            }
        }
        return Ok(TomlVal::InlineTable(map, satir));
    }
    if t.starts_with('[') {
        if !t.ends_with(']') {
            return Err(ManifestHata::yeni(
                "K0401",
                Some(satir),
                "Dizi (`[ ... ]`) kapatılmamış.",
            ));
        }
        let inner = t[1..t.len() - 1].trim();
        let mut items = Vec::new();
        if !inner.is_empty() {
            for part in inner.split(',') {
                let p = part.trim();
                if p.is_empty() {
                    continue;
                }
                items.push((parse_toml_string(p, satir)?, satir));
            }
        }
        return Ok(TomlVal::Array(items, satir));
    }
    Err(ManifestHata::yeni(
        "K0402",
        Some(satir),
        format!(
            "Beklenmeyen TOML değer türü (`{t}`); metin (`\"...\"`), dizi veya tablo bekleniyordu."
        ),
    ))
}

pub(crate) type TomlSections = BTreeMap<String, (usize, BTreeMap<String, TomlVal>)>;

pub(crate) fn parse_simple_toml(src: &str) -> Result<TomlSections, ManifestHata> {
    let mut sections: TomlSections = BTreeMap::new();
    let mut cur_section = String::new();
    sections.insert(String::new(), (1, BTreeMap::new()));

    let lines: Vec<&str> = src.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        let line_no = i + 1;
        let clean = strip_toml_comment(lines[i]).trim();
        if clean.is_empty() {
            i += 1;
            continue;
        }
        if clean.starts_with('[') {
            if !clean.ends_with(']') {
                return Err(ManifestHata::yeni(
                    "K0401",
                    Some(line_no),
                    "Bölüm başlığı `]` ile kapatılmamış.",
                ));
            }
            let sec_name = clean[1..clean.len() - 1].trim().to_string();
            if sec_name.is_empty() {
                return Err(ManifestHata::yeni(
                    "K0401",
                    Some(line_no),
                    "Bölüm adı boş olamaz.",
                ));
            }
            if !sec_name.starts_with('[') && sections.contains_key(&sec_name) {
                return Err(ManifestHata::yeni(
                    "K0401",
                    Some(line_no),
                    format!("`[{sec_name}]` bölümü birden fazla kez tanımlanmış."),
                ));
            }
            if !sec_name.starts_with('[') {
                sections.insert(sec_name.clone(), (line_no, BTreeMap::new()));
            }
            cur_section = sec_name;
            i += 1;
            continue;
        }
        let Some((k_raw, v_raw)) = clean.split_once('=') else {
            return Err(ManifestHata::yeni(
                "K0401",
                Some(line_no),
                "Geçersiz TOML satırı; `anahtar = değer` biçimi bekleniyor.",
            ));
        };
        let key = k_raw.trim().trim_matches('"').to_string();
        if key.is_empty() {
            return Err(ManifestHata::yeni(
                "K0401",
                Some(line_no),
                "Anahtar adı boş olamaz.",
            ));
        }
        // Çok satırlı dizi desteği `[` ... `]`
        let mut val_buf = v_raw.trim().to_string();
        let start_line = line_no;
        if val_buf.starts_with('[') && !val_buf.ends_with(']') {
            while i + 1 < lines.len() {
                i += 1;
                let next_clean = strip_toml_comment(lines[i]).trim();
                val_buf.push(' ');
                val_buf.push_str(next_clean);
                if next_clean.ends_with(']') {
                    break;
                }
            }
        }
        let val = parse_toml_value(&val_buf, start_line)?;
        let (_, map) = sections.get_mut(&cur_section).unwrap();
        if map.contains_key(&key) {
            return Err(ManifestHata::yeni(
                "K0401",
                Some(start_line),
                format!("`{key}` anahtarı aynı bölümde birden fazla kez tanımlanmış."),
            ));
        }
        map.insert(key, val);
        i += 1;
    }
    Ok(sections)
}

pub fn validate_paket_adi(ad: &str, satir: Option<usize>) -> Result<String, ManifestHata> {
    let norm = ad.trim();
    if norm.is_empty() {
        return Err(ManifestHata::yeni("K0403", satir, "Paket adı boş olamaz."));
    }
    if norm.len() > 64 {
        return Err(ManifestHata::yeni(
            "K0403",
            satir,
            "Paket adı en fazla 64 karakter olabilir.",
        ));
    }
    if norm.starts_with('-')
        || norm.ends_with('-')
        || norm.starts_with('_')
        || norm.ends_with('_')
        || !norm
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
    {
        return Err(ManifestHata::yeni(
            "K0403",
            satir,
            format!(
                "Geçersiz paket adı `{ad}`: yalnızca küçük ASCII harfler, rakamlar, `-` ve `_` kullanılabilir (başta/sonda `-` veya `_` olamaz)."
            ),
        ));
    }
    Ok(norm.to_string())
}

pub fn validate_paket_kimligi(kimlik: &str, satir: Option<usize>) -> Result<String, ManifestHata> {
    let norm = kimlik.trim();
    if norm.is_empty() {
        return Err(ManifestHata::yeni(
            "K0404",
            satir,
            "Paket kimliği boş olamaz.",
        ));
    }
    let segs: Vec<&str> = norm.split('.').collect();
    if segs.len() < 2
        || segs.iter().any(|s| {
            s.is_empty()
                || !s
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
        })
    {
        return Err(ManifestHata::yeni(
            "K0404",
            satir,
            format!(
                "Geçersiz paket kimliği `{kimlik}`: ters alan adı biçiminde en az iki bölüm olmalıdır (ör. `org.kadir.matematik`)."
            ),
        ));
    }
    Ok(norm.to_string())
}

pub fn validate_rel_path(
    rel: &str,
    project_root: Option<&Path>,
    must_exist: bool,
    satir: Option<usize>,
) -> Result<String, ManifestHata> {
    let t = rel.trim();
    if t.is_empty() || t.starts_with('/') || t.starts_with('\\') || t.contains('\\') {
        return Err(ManifestHata::yeni(
            "K0408",
            satir,
            format!("Geçersiz göreli dosya yolu: `{rel}`."),
        ));
    }
    if t.split('/')
        .any(|seg| seg.is_empty() || seg == "." || seg == "..")
    {
        return Err(ManifestHata::yeni(
            "K0408",
            satir,
            format!("Güvenlik hatası: `{rel}` yolu proje klasörü dışına çıkamaz."),
        ));
    }
    if let Some(root) = project_root {
        let joined = root.join(t);
        if must_exist && !joined.is_file() {
            return Err(ManifestHata::yeni(
                "K0409",
                satir,
                format!("Giriş/modül dosyası bulunamadı: `{}`.", joined.display()),
            ));
        }
        if joined.exists()
            && let (Ok(c_root), Ok(c_target)) =
                (std::fs::canonicalize(root), std::fs::canonicalize(&joined))
            && !c_target.starts_with(&c_root)
        {
            return Err(ManifestHata::yeni(
                "K0408",
                satir,
                format!("Güvenlik hatası: `{rel}` kanonik yolu proje klasörü dışına çıkıyor."),
            ));
        }
    }
    Ok(t.to_string())
}

fn expect_str<'a>(val: &'a TomlVal, alan: &str) -> Result<(&'a str, usize), ManifestHata> {
    match val {
        TomlVal::Str(s, line) => Ok((s.as_str(), *line)),
        TomlVal::InlineTable(_, line) | TomlVal::Array(_, line) => Err(ManifestHata::yeni(
            "K0402",
            Some(*line),
            format!("`{alan}` alanı metin (`\"...\"`) türünde olmalıdır."),
        )),
    }
}

impl Manifest {
    pub fn parse_and_validate(
        src: &str,
        project_root: Option<&Path>,
    ) -> Result<Self, ManifestHata> {
        let sections = parse_simple_toml(src)?;
        if let Some((_, top)) = sections.get("")
            && !top.is_empty()
        {
            let (k, v) = top.iter().next().unwrap();
            let line = match v {
                TomlVal::Str(_, l) | TomlVal::InlineTable(_, l) | TomlVal::Array(_, l) => *l,
            };
            return Err(ManifestHata::yeni(
                "K0405",
                Some(line),
                format!("`{k}` anahtarı bir `[bölüm]` altında olmalıdır."),
            ));
        }
        for (sec_name, (sec_line, _)) in &sections {
            if !sec_name.is_empty()
                && !matches!(
                    sec_name.as_str(),
                    "paket" | "platform" | "moduller" | "bagimliliklar"
                )
            {
                return Err(ManifestHata::yeni(
                    "K0405",
                    Some(*sec_line),
                    format!("Bilinmeyen manifest bölümü: `[{sec_name}]`."),
                ));
            }
        }

        let Some((pkt_line, pkt)) = sections.get("paket") else {
            return Err(ManifestHata::yeni(
                "K0405",
                Some(1),
                "`[paket]` bölümü eksik.",
            ));
        };

        for k in pkt.keys() {
            if !matches!(
                k.as_str(),
                "ad" | "kimlik"
                    | "surum"
                    | "tur"
                    | "aciklama"
                    | "yayimci"
                    | "lisans"
                    | "kadir_surumu"
                    | "giris"
            ) {
                return Err(ManifestHata::yeni(
                    "K0405",
                    Some(*pkt_line),
                    format!("`[paket]` bölümünde tanınmayan alan: `{k}`."),
                ));
            }
        }

        let (ad_raw, ad_line) = expect_str(
            pkt.get("ad").ok_or_else(|| {
                ManifestHata::yeni(
                    "K0405",
                    Some(*pkt_line),
                    "`[paket]` içinde `ad` alanı zorunludur.",
                )
            })?,
            "ad",
        )?;
        let ad = validate_paket_adi(ad_raw, Some(ad_line))?;

        let (surum_raw, surum_line) = expect_str(
            pkt.get("surum").ok_or_else(|| {
                ManifestHata::yeni(
                    "K0405",
                    Some(*pkt_line),
                    "`[paket]` içinde `surum` alanı zorunludur.",
                )
            })?,
            "surum",
        )?;
        let surum = parse_semver(surum_raw, Some(surum_line))?;

        let tur = if let Some(v) = pkt.get("tur") {
            let (ts, tl) = expect_str(v, "tur")?;
            match ts.trim() {
                "konsol" => ProjeTuru::Konsol,
                "masaustu" => ProjeTuru::Masaustu,
                "android" => ProjeTuru::Android,
                "ios" => ProjeTuru::Ios,
                "kutuphane" => ProjeTuru::Kutuphane,
                other => {
                    return Err(ManifestHata::yeni(
                        "K0405",
                        Some(tl),
                        format!("Geçersiz proje türü `{other}`."),
                    ));
                }
            }
        } else {
            ProjeTuru::Konsol
        };

        let (giris_raw, giris_line) = expect_str(
            pkt.get("giris").ok_or_else(|| {
                ManifestHata::yeni(
                    "K0405",
                    Some(*pkt_line),
                    "`[paket]` içinde `giris` alanı zorunludur.",
                )
            })?,
            "giris",
        )?;
        let giris = validate_rel_path(
            giris_raw,
            project_root,
            project_root.is_some(),
            Some(giris_line),
        )?;

        let kimlik = if let Some(v) = pkt.get("kimlik") {
            let (ks, kl) = expect_str(v, "kimlik")?;
            Some(validate_paket_kimligi(ks, Some(kl))?)
        } else if tur == ProjeTuru::Kutuphane {
            return Err(ManifestHata::yeni(
                "K0405",
                Some(*pkt_line),
                "Kütüphane paketlerinde `[paket].kimlik` alanı zorunludur.",
            ));
        } else {
            None
        };

        let lisans = if let Some(v) = pkt.get("lisans") {
            let (ls, ll) = expect_str(v, "lisans")?;
            let lt = ls.trim();
            if lt.is_empty() {
                return Err(ManifestHata::yeni(
                    "K0410",
                    Some(ll),
                    "Lisans alanı boş olamaz.",
                ));
            }
            Some(lt.to_string())
        } else if tur == ProjeTuru::Kutuphane {
            return Err(ManifestHata::yeni(
                "K0410",
                Some(*pkt_line),
                "Kütüphane paketlerinde `lisans` alanı zorunludur.",
            ));
        } else {
            None
        };

        let aciklama = if let Some(v) = pkt.get("aciklama") {
            Some(expect_str(v, "aciklama")?.0.trim().to_string())
        } else {
            None
        };
        let yayimci = if let Some(v) = pkt.get("yayimci") {
            Some(expect_str(v, "yayimci")?.0.trim().to_string())
        } else {
            None
        };
        let kadir_surumu = if let Some(v) = pkt.get("kadir_surumu") {
            let (ks, kl) = expect_str(v, "kadir_surumu")?;
            Some(parse_surum_araligi(ks, Some(kl))?)
        } else {
            None
        };

        let platform_kimlik = if let Some((pl_line, plat)) = sections.get("platform") {
            for k in plat.keys() {
                if k != "kimlik" {
                    return Err(ManifestHata::yeni(
                        "K0405",
                        Some(*pl_line),
                        format!("`[platform]` bölümünde tanınmayan alan: `{k}`."),
                    ));
                }
            }
            if let Some(v) = plat.get("kimlik") {
                Some(expect_str(v, "platform.kimlik")?.0.trim().to_string())
            } else {
                None
            }
        } else {
            None
        };

        let mut moduller = BTreeMap::new();
        if let Some((_, mods)) = sections.get("moduller") {
            for (mad, v) in mods {
                let (m_path_raw, ml) = expect_str(v, mad)?;
                let m_ad = validate_paket_adi(mad, Some(ml))?;
                if moduller.contains_key(&m_ad) {
                    return Err(ManifestHata::yeni(
                        "K0411",
                        Some(ml),
                        format!("`{m_ad}` modülü birden fazla kez tanımlanmış."),
                    ));
                }
                let m_path = validate_rel_path(m_path_raw, project_root, false, Some(ml))?;
                moduller.insert(m_ad, m_path);
            }
        }

        let mut bagimliliklar = BTreeMap::new();
        let mut seen_kimlikler: HashMap<String, String> = HashMap::new();
        if let Some((_, deps)) = sections.get("bagimliliklar") {
            for (dad, v) in deps {
                let d_line = match v {
                    TomlVal::Str(_, l) | TomlVal::InlineTable(_, l) | TomlVal::Array(_, l) => *l,
                };
                let norm_ad = validate_paket_adi(dad, Some(d_line))?;
                if bagimliliklar.contains_key(&norm_ad) {
                    return Err(ManifestHata::yeni(
                        "K0412",
                        Some(d_line),
                        format!("`{norm_ad}` bağımlılığı birden fazla kez tanımlanmış."),
                    ));
                }
                let spec = match v {
                    TomlVal::Str(aralik, l) => BagimlilikSpec {
                        ad: norm_ad.clone(),
                        kimlik: None,
                        kaynak: BagimlilikKaynagi::Merkezi(parse_surum_araligi(aralik, Some(*l))?),
                    },
                    TomlVal::InlineTable(tbl, l) => {
                        for k in tbl.keys() {
                            if !matches!(k.as_str(), "surum" | "kimlik" | "yol") {
                                return Err(ManifestHata::yeni(
                                    "K0412",
                                    Some(*l),
                                    format!("Bağımlılık tablosunda tanınmayan alan: `{k}`."),
                                ));
                            }
                        }
                        let dep_kimlik = if let Some((ks, kl)) = tbl.get("kimlik") {
                            Some(validate_paket_kimligi(ks, Some(*kl))?)
                        } else {
                            None
                        };
                        if let Some((yol_s, yl)) = tbl.get("yol") {
                            if tbl.contains_key("surum") {
                                return Err(ManifestHata::yeni(
                                    "K0412",
                                    Some(*yl),
                                    "`yol` ile `surum` aynı bağımlılıkta birlikte kullanılamaz.",
                                ));
                            }
                            if tur == ProjeTuru::Kutuphane {
                                return Err(ManifestHata::yeni(
                                    "K0413",
                                    Some(*yl),
                                    "Kütüphane paketlerinde yerel klasör (`yol`) bağımlılığı kullanılamaz.",
                                ));
                            }
                            if yol_s.trim().is_empty() {
                                return Err(ManifestHata::yeni(
                                    "K0412",
                                    Some(*yl),
                                    "Yerel bağımlılık yolu boş olamaz.",
                                ));
                            }
                            BagimlilikSpec {
                                ad: norm_ad.clone(),
                                kimlik: dep_kimlik,
                                kaynak: BagimlilikKaynagi::YerelYol(yol_s.trim().to_string()),
                            }
                        } else if let Some((sr, sl)) = tbl.get("surum") {
                            BagimlilikSpec {
                                ad: norm_ad.clone(),
                                kimlik: dep_kimlik,
                                kaynak: BagimlilikKaynagi::Merkezi(parse_surum_araligi(
                                    sr,
                                    Some(*sl),
                                )?),
                            }
                        } else {
                            return Err(ManifestHata::yeni(
                                "K0412",
                                Some(*l),
                                format!(
                                    "`{norm_ad}` bağımlılığı için `surum` veya `yol` belirtilmelidir."
                                ),
                            ));
                        }
                    }
                    TomlVal::Array(_, l) => {
                        return Err(ManifestHata::yeni(
                            "K0412",
                            Some(*l),
                            "Bağımlılık değeri metin veya `{ surum = \"...\" }` tablosu olmalıdır.",
                        ));
                    }
                };
                if let Some(ref km) = spec.kimlik {
                    if let Some(prev) = seen_kimlikler.get(km) {
                        return Err(ManifestHata::yeni(
                            "K0412",
                            Some(d_line),
                            format!(
                                "`{km}` paket kimliği hem `{prev}` hem `{norm_ad}` bağımlılığında yinelenmiş."
                            ),
                        ));
                    }
                    seen_kimlikler.insert(km.clone(), norm_ad.clone());
                }
                bagimliliklar.insert(norm_ad, spec);
            }
        }

        let mut canonical_dep_str = format!("ad={ad}\nsurum={surum}\ntur={}\n", tur.as_str());
        if let Some(ref ks) = kadir_surumu {
            canonical_dep_str.push_str(&format!("kadir_surumu={}\n", ks.ham));
        }
        for (k, v) in &bagimliliklar {
            let km = v.kimlik.as_deref().unwrap_or("");
            match &v.kaynak {
                BagimlilikKaynagi::Merkezi(ar) => {
                    canonical_dep_str.push_str(&format!("dep:{k}:{km}:merkezi:{}\n", ar.ham));
                }
                BagimlilikKaynagi::YerelYol(y) => {
                    canonical_dep_str.push_str(&format!("dep:{k}:{km}:yol:{y}\n"));
                }
            }
        }
        let manifest_sha256 = sha256_hex(canonical_dep_str.as_bytes());

        Ok(Self {
            ad,
            kimlik,
            surum,
            tur,
            aciklama,
            yayimci,
            lisans,
            kadir_surumu,
            giris,
            platform_kimlik,
            moduller,
            bagimliliklar,
            manifest_sha256,
        })
    }
}

/// Akış tabanlı (streaming) FIPS 180-4 SHA-256 hesaplayıcı.
#[derive(Clone)]
pub struct Sha256 {
    h: [u32; 8],
    buf: [u8; 64],
    buf_len: usize,
    total_len: u64,
}

impl Sha256 {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];

    pub fn new() -> Self {
        Self {
            h: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
                0x5be0cd19,
            ],
            buf: [0u8; 64],
            buf_len: 0,
            total_len: 0,
        }
    }

    fn compress(h: &mut [u32; 8], chunk: &[u8; 64]) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = *h;
        for (i, &wi) in w.iter().enumerate() {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(Self::K[i])
                .wrapping_add(wi);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    pub fn update(&mut self, mut data: &[u8]) {
        self.total_len = self.total_len.wrapping_add(data.len() as u64);
        if self.buf_len > 0 {
            let need = 64 - self.buf_len;
            if data.len() < need {
                self.buf[self.buf_len..self.buf_len + data.len()].copy_from_slice(data);
                self.buf_len += data.len();
                return;
            }
            self.buf[self.buf_len..64].copy_from_slice(&data[..need]);
            let block = self.buf;
            Self::compress(&mut self.h, &block);
            self.buf_len = 0;
            data = &data[need..];
        }
        let (chunks, rem) = data.as_chunks::<64>();
        for chunk in chunks {
            Self::compress(&mut self.h, chunk);
        }
        if !rem.is_empty() {
            self.buf[..rem.len()].copy_from_slice(rem);
            self.buf_len = rem.len();
        }
    }

    pub fn finalize_bytes(mut self) -> [u8; 32] {
        let bit_len = self.total_len.wrapping_mul(8);
        self.buf[self.buf_len] = 0x80;
        self.buf_len += 1;
        if self.buf_len > 56 {
            self.buf[self.buf_len..64].fill(0);
            let block = self.buf;
            Self::compress(&mut self.h, &block);
            self.buf_len = 0;
        }
        self.buf[self.buf_len..56].fill(0);
        self.buf[56..64].copy_from_slice(&bit_len.to_be_bytes());
        let block = self.buf;
        Self::compress(&mut self.h, &block);

        let mut out = [0u8; 32];
        for (i, w) in self.h.iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(&w.to_be_bytes());
        }
        out
    }

    pub fn finalize_hex(self) -> String {
        let bytes = self.finalize_bytes();
        let mut hex = String::with_capacity(64);
        for b in bytes {
            hex.push_str(&format!("{b:02x}"));
        }
        hex
    }
}

/// Standart FIPS 180-4 SHA-256 özeti (64 karakter küçük harf hex).
pub fn sha256_hex(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hasher.finalize_hex()
}
