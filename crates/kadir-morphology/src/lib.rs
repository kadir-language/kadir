//! Türkçe dil motoru (Aşama 1 kapsamı).
//!
//! Saf fonksiyonlar: tahmin yok, olasılık yok, sistem durumu yok.
//! Aşama 1'de uygulananlar:
//! * Unicode NFC normalleştirme ve Türkçe büyük/küçük harf anahtarı,
//! * sayıların okunuşu (son sözcük) ve sayılara gelen ekler (`18'den`),
//! * soru eki (mi/mı/mu/mü) ünlü uyumu denetimi.
//!
//! Değişkenlere gelen eklerin tam çözümlemesi (belirtme/yönelme…) Aşama 2'dedir.

use unicode_normalization::UnicodeNormalization;

/// Unicode NFC.
pub fn normalize(s: &str) -> String {
    s.nfc().collect()
}

/// Türkçe küçük harfe çevirme: `I→ı`, `İ→i`, diğerleri Unicode kuralıyla.
/// Girdi önce NFC yapılır; böylece `I` + U+0307 birleşik `İ` olur.
pub fn turkish_lower(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.nfc() {
        match c {
            'I' => out.push('ı'),
            'İ' => out.push('i'),
            _ => out.extend(c.to_lowercase()),
        }
    }
    out
}

/// Tanımlayıcı/ayrılmış sözcük karşılaştırma anahtarı.
pub fn ident_key(s: &str) -> String {
    turkish_lower(s)
}

const ARKA_UNLU: &str = "aıou";
const UNLULER: &str = "aeıioöuü";
const SERT_UNSUZ: &str = "çfhkpsşt";

pub fn is_vowel(c: char) -> bool {
    UNLULER.contains(c)
}

/// Küçük harfe çevrilmiş sözcüğün son ünlüsü.
pub fn last_vowel(word: &str) -> Option<char> {
    turkish_lower(word).chars().rev().find(|c| is_vowel(*c))
}

pub fn ends_with_vowel(word: &str) -> bool {
    turkish_lower(word)
        .chars()
        .next_back()
        .is_some_and(is_vowel)
}

/// Son ünsüz sert (fıstıkçı şahap) mi.
pub fn ends_with_voiceless(word: &str) -> bool {
    turkish_lower(word)
        .chars()
        .next_back()
        .is_some_and(|c| SERT_UNSUZ.contains(c))
}

// ---------------------------------------------------------------------------
// Sayı okunuşu
// ---------------------------------------------------------------------------

const BIRLER: [&str; 10] = [
    "sıfır", "bir", "iki", "üç", "dört", "beş", "altı", "yedi", "sekiz", "dokuz",
];
const ONLAR: [&str; 10] = [
    "", "on", "yirmi", "otuz", "kırk", "elli", "altmış", "yetmiş", "seksen", "doksan",
];
const BASAMAK_ADLARI: [&str; 7] = [
    "",
    "bin",
    "milyon",
    "milyar",
    "trilyon",
    "katrilyon",
    "kentilyon",
];

/// Bir tam sayının (yalnız rakamlardan oluşan metin) **son söylenen sözcüğü**.
/// Ek seçimi yalnızca bu sözcüğe bağlıdır. Ör. `"18"` → `"sekiz"`, `"100"` → `"yüz"`.
pub fn number_last_word(digits: &str) -> Option<&'static str> {
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let trimmed = digits.trim_start_matches('0');
    if trimmed.is_empty() {
        return Some(BIRLER[0]);
    }
    let bytes = trimmed.as_bytes();
    let zeros = bytes.iter().rev().take_while(|b| **b == b'0').count();
    let grup = zeros / 3;
    if grup >= 1 {
        return BASAMAK_ADLARI.get(grup).copied();
    }
    let d = (bytes[bytes.len() - 1 - zeros] - b'0') as usize;
    Some(match zeros {
        0 => BIRLER[d],
        1 => ONLAR[d],
        _ => "yüz", // zeros == 2
    })
}

/// Ondalık sayı için son sözcük: kesir kısmının tam sayı okunuşu.
pub fn decimal_last_word(fraction_digits: &str) -> Option<&'static str> {
    number_last_word(fraction_digits)
}

// ---------------------------------------------------------------------------
// Ekler
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Case {
    /// -(y)a/-(y)e
    Dative,
    /// -(y)ı/-(y)i/-(y)u/-(y)ü
    Accusative,
    /// -da/-de/-ta/-te
    Locative,
    /// -dan/-den/-tan/-ten
    Ablative,
    /// -(n)ın/-(n)in/-(n)un/-(n)ün
    Genitive,
}

impl Case {
    pub fn ad(self) -> &'static str {
        match self {
            Case::Dative => "yönelme (-e/-a)",
            Case::Accusative => "belirtme (-i/-ı/-u/-ü)",
            Case::Locative => "bulunma (-de/-da)",
            Case::Ablative => "ayrılma (-den/-dan)",
            Case::Genitive => "ilgi (-in/-ın/-un/-ün)",
        }
    }
}

fn four_way(v: char) -> char {
    match v {
        'a' | 'ı' => 'ı',
        'e' | 'i' => 'i',
        'o' | 'u' => 'u',
        _ => 'ü', // ö ü
    }
}

fn two_way(v: char) -> char {
    if ARKA_UNLU.contains(v) { 'a' } else { 'e' }
}

/// Okunuşu `word` olan bir sözcüğe (kök değişmeden) gelen `case` ekinin **tek doğru** yazımı.
/// Ünsüz yumuşaması/ünlü düşmesi burada ele alınmaz (D-26: sayı ve açık kök için gerekmez).
pub fn expected_suffix(case: Case, word: &str) -> Option<String> {
    let v = last_vowel(word)?;
    let vowel_end = ends_with_vowel(word);
    let s = match case {
        Case::Dative => format!("{}{}", if vowel_end { "y" } else { "" }, two_way(v)),
        Case::Accusative => format!("{}{}", if vowel_end { "y" } else { "" }, four_way(v)),
        Case::Locative => format!(
            "{}{}",
            if ends_with_voiceless(word) { "t" } else { "d" },
            two_way(v)
        ),
        Case::Ablative => format!(
            "{}{}n",
            if ends_with_voiceless(word) { "t" } else { "d" },
            two_way(v)
        ),
        Case::Genitive => format!("{}{}n", if vowel_end { "n" } else { "" }, four_way(v)),
    };
    Some(s)
}

/// Yazılan ekin (`'den` içindeki `den`) beklenen ek olup olmadığını denetler.
#[derive(Debug, PartialEq, Eq)]
pub enum SuffixCheck {
    Ok,
    /// Ek yanlış ünlü uyumu/ünsüz uyumu ile yazılmış; doğrusu verilir.
    WrongForm {
        expected: String,
    },
    /// Ek başka bir hâle ait.
    WrongCase {
        actual: Case,
    },
    /// Hiçbir tanınan ek değil.
    Unknown,
}

/// `written` eki, okunuşu `reading` olan sözcük için `want` hâlinde mi?
pub fn check_suffix(want: Case, reading: &str, written: &str) -> SuffixCheck {
    let written = turkish_lower(written);
    let Some(expected) = expected_suffix(want, reading) else {
        return SuffixCheck::Unknown;
    };
    if written == expected {
        return SuffixCheck::Ok;
    }
    // Aynı hâlin yanlış uyumlu biçimi mi, başka hâl mi?
    const ALL: [Case; 5] = [
        Case::Dative,
        Case::Accusative,
        Case::Locative,
        Case::Ablative,
        Case::Genitive,
    ];
    if family(want).contains(&written.as_str()) {
        return SuffixCheck::WrongForm { expected };
    }
    for c in ALL {
        if c != want && family(c).contains(&written.as_str()) {
            return SuffixCheck::WrongCase { actual: c };
        }
    }
    SuffixCheck::Unknown
}

/// `written` eki, `case` hâlinin (herhangi bir uyum biçimiyle) yüzey biçimlerinden biri mi?
/// Okunuşu bilinmeyen (ör. parantezli ifade) öğelerde kullanılır.
pub fn suffix_belongs(case: Case, written: &str) -> bool {
    family(case).contains(&turkish_lower(written).as_str())
}

/// Bir hâlin bütün olası yüzey biçimleri (uyum/ünsüz/kaynaştırma çeşitleri).
fn family(case: Case) -> &'static [&'static str] {
    match case {
        Case::Dative => &["a", "e", "ya", "ye"],
        Case::Accusative => &["ı", "i", "u", "ü", "yı", "yi", "yu", "yü"],
        Case::Locative => &["da", "de", "ta", "te"],
        Case::Ablative => &["dan", "den", "tan", "ten"],
        Case::Genitive => &["ın", "in", "un", "ün", "nın", "nin", "nun", "nün"],
    }
}

// ---------------------------------------------------------------------------
// Soru eki
// ---------------------------------------------------------------------------

pub fn is_question_particle(key: &str) -> bool {
    matches!(key, "mi" | "mı" | "mu" | "mü")
}

/// `word` (okunuşu) sözcüğünden sonra gelmesi gereken soru eki.
pub fn expected_question_particle(word: &str) -> Option<&'static str> {
    Some(match four_way(last_vowel(word)?) {
        'ı' => "mı",
        'i' => "mi",
        'u' => "mu",
        _ => "mü",
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buyuk_kucuk_harf_zorunlu_ornekler() {
        let k = |s: &str| ident_key(s);
        assert_eq!(k("isim"), k("İSİM"));
        assert_eq!(k("isim"), k("iSİm"));
        assert_eq!(k("ISIM"), k("ısım"));
        assert_ne!(k("isim"), k("ISIM"));
        assert_ne!(k("isim"), k("ısım"));
    }

    #[test]
    fn ayrisik_i_esdeger() {
        assert_eq!(ident_key("I\u{0307}ş"), ident_key("İş"));
        assert_eq!(ident_key("İş"), "iş");
    }

    #[test]
    fn kullanici_metni_degismez() {
        // normalize yalnız NFC yapar, büyük/küçük harfe dokunmaz
        assert_eq!(normalize("İSİM Işık"), "İSİM Işık");
    }

    #[test]
    fn sayi_son_sozcuk() {
        for (n, w) in [
            ("0", "sıfır"),
            ("1", "bir"),
            ("3", "üç"),
            ("4", "dört"),
            ("5", "beş"),
            ("6", "altı"),
            ("13", "üç"),
            ("18", "sekiz"),
            ("20", "yirmi"),
            ("100", "yüz"),
            ("1000", "bin"),
            ("20000", "bin"),
            ("1000000", "milyon"),
            ("500", "yüz"),
            ("30", "otuz"),
            ("007", "yedi"),
        ] {
            assert_eq!(number_last_word(n), Some(w), "{n}");
        }
        assert_eq!(number_last_word("1a"), None);
    }

    #[test]
    fn sayilara_gelen_ekler() {
        let ek = |c, n: &str| expected_suffix(c, number_last_word(n).unwrap()).unwrap();
        assert_eq!(ek(Case::Ablative, "18"), "den");
        assert_eq!(ek(Case::Ablative, "13"), "ten"); // üç
        assert_eq!(ek(Case::Ablative, "5"), "ten"); // beş
        assert_eq!(ek(Case::Ablative, "6"), "dan"); // altı
        assert_eq!(ek(Case::Dative, "18"), "e");
        assert_eq!(ek(Case::Dative, "6"), "ya");
        assert_eq!(ek(Case::Dative, "7"), "ye"); // yedi
        assert_eq!(ek(Case::Dative, "20"), "ye"); // yirmi
        assert_eq!(ek(Case::Accusative, "4"), "ü"); // dört
        assert_eq!(ek(Case::Accusative, "6"), "yı");
        assert_eq!(ek(Case::Genitive, "2"), "nin"); // iki
        assert_eq!(ek(Case::Locative, "5"), "te");
        assert_eq!(ek(Case::Ablative, "100"), "den"); // yüz
    }

    #[test]
    fn ek_denetimi() {
        assert_eq!(
            check_suffix(Case::Ablative, "sekiz", "den"),
            SuffixCheck::Ok
        );
        assert_eq!(
            check_suffix(Case::Ablative, "sekiz", "DEN"),
            SuffixCheck::Ok
        );
        assert_eq!(
            check_suffix(Case::Ablative, "sekiz", "dan"),
            SuffixCheck::WrongForm {
                expected: "den".into()
            }
        );
        assert_eq!(
            check_suffix(Case::Ablative, "beş", "den"),
            SuffixCheck::WrongForm {
                expected: "ten".into()
            }
        );
        assert_eq!(
            check_suffix(Case::Ablative, "sekiz", "e"),
            SuffixCheck::WrongCase {
                actual: Case::Dative
            }
        );
        assert_eq!(
            check_suffix(Case::Ablative, "sekiz", "xyz"),
            SuffixCheck::Unknown
        );
    }

    #[test]
    fn turkce_isim_ekleri_zorunlu_ornekler() {
        // listeye listeyi listede listeden listenin
        assert_eq!(expected_suffix(Case::Dative, "liste").unwrap(), "ye");
        assert_eq!(expected_suffix(Case::Accusative, "liste").unwrap(), "yi");
        assert_eq!(expected_suffix(Case::Locative, "liste").unwrap(), "de");
        assert_eq!(expected_suffix(Case::Ablative, "liste").unwrap(), "den");
        assert_eq!(expected_suffix(Case::Genitive, "liste").unwrap(), "nin");
        // yaşa meyveyi evden kitapta
        assert_eq!(expected_suffix(Case::Dative, "yaş").unwrap(), "a");
        assert_eq!(expected_suffix(Case::Accusative, "meyve").unwrap(), "yi");
        assert_eq!(expected_suffix(Case::Ablative, "ev").unwrap(), "den");
        assert_eq!(expected_suffix(Case::Locative, "kitap").unwrap(), "ta");
        assert_eq!(expected_suffix(Case::Genitive, "meyveler").unwrap(), "in");
    }

    #[test]
    fn soru_eki_uyumu() {
        for (w, p) in [
            ("büyük", "mü"),
            ("küçük", "mü"),
            ("eşit", "mi"),
            ("farklı", "mı"),
            ("değil", "mi"),
            ("doğru", "mu"),
            ("yanlış", "mı"),
            ("beş", "mi"),
            ("on", "mu"),
            ("yedi", "mi"),
            ("altı", "mı"),
            ("dört", "mü"),
        ] {
            assert_eq!(expected_question_particle(w), Some(p), "{w}");
        }
        assert!(is_question_particle("mü") && !is_question_particle("me"));
    }
}

// ---------------------------------------------------------------------------
// Aşama 2: Değişken adlarına gelen eklerin çözümlenmesi (D-25, D-26)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Istisna {
    /// Son p/ç/t/k ünsüzü ünlüyle başlayan ekte yumuşar (kitap→kitabı, ağaç→ağacı).
    Yumusar,
    /// Son p/ç/t/k ünsüzü yumuşamaz (hukuk→hukuku, top→topu).
    Yusamaz,
    /// İkinci hecedeki dar ünlü düşer (şehir→şehri, akıl→aklı); düşerken varsa yumuşama da uygulanır (kayıt→kaydı).
    UnluDuser,
    /// İnce ünlülü ek alır (saat→saate, rol→rolü).
    InceEk,
    /// `su` istisnası (suya, suyu, suyun).
    Su,
}

/// Sözlüksel istisnalar tablosu (anahtar biçimiyle).
/// Bilinmeyen p/ç/t/k sözcüklerinde tahmin yapılmaz (D-26).
pub fn istisna_bul(stem_key: &str) -> Option<Istisna> {
    match stem_key {
        "kitap" | "ağaç" | "çocuk" | "renk" | "kâğıt" | "kağıt" | "yoğurt" | "yurt" | "hesap"
        | "cevap" | "sokak" | "yatak" | "bacak" | "uçak" | "bıçak" | "bardak" | "tabak"
        | "borç" | "ilaç" | "amaç" | "sonuç" | "araç" | "güç" | "uç" | "kalıp" | "dolap"
        | "köpek" | "ekmek" | "yemek" | "çiçek" | "böcek" | "ördek" | "inek" | "ayak" | "kulak"
        | "dudak" | "yanak" | "tırnak" | "parmak" | "yaprak" | "toprak" | "bayrak" | "kaynak"
        | "kaşık" | "çatal" | "yastık" | "sandık" | "fındık" | "fıstık" | "balık" | "tavuk"
        | "kurt" | "dört" | "umut" | "kanat" | "bulut" | "armut" | "nohut" | "kilit" | "şerit"
        | "yedek" => Some(Istisna::Yumusar),
        "hukuk" | "top" | "ip" | "at" | "et" | "süt" | "ok" | "kök" | "tüp" | "çöp" | "sap"
        | "hap" | "küp" | "tip" | "paket" | "bilet" | "ceket" | "market" | "devlet" | "millet"
        | "şirket" | "örnek" | "gerçek" | "istek" | "destek" | "iç" | "saç" | "maç" | "taç"
        | "kaç" | "suç" | "üç" => Some(Istisna::Yusamaz),
        "omuz" | "şehir" | "ağız" | "burun" | "akıl" | "isim" | "resim" | "fikir" | "ömür"
        | "oğul" | "gönül" | "karın" | "alın" | "beyin" | "boyun" | "kayıt" | "vakit" | "nakit"
        | "nehir" | "zehir" | "sabır" | "şükür" | "hüküm" | "kısım" | "asır" | "emir" | "kader" => {
            Some(Istisna::UnluDuser)
        }
        "saat" | "rol" | "harf" | "hal" | "hayal" | "kalp" | "alkol" | "sembol" | "kontrol"
        | "protokol" | "misal" | "kemal" | "dikkat" | "hakikat" | "sıhhat" | "seyahat" => {
            Some(Istisna::InceEk)
        }
        "su" => Some(Istisna::Su),
        _ => None,
    }
}

fn yumusat(c: char) -> char {
    match c {
        'p' => 'b',
        'ç' => 'c',
        't' => 'd',
        'k' => 'ğ',
        _ => c,
    }
}

fn sert_unsuz_bitimi(s: &str) -> bool {
    s.chars()
        .next_back()
        .is_some_and(|c| matches!(c, 'p' | 'ç' | 't' | 'k'))
}

fn unlu_dusur(stem: &str) -> Option<String> {
    let mut chars: Vec<char> = stem.chars().collect();
    if chars.len() < 3 {
        return None;
    }
    let last_c = *chars.last()?;
    let penult = chars[chars.len() - 2];
    if !is_vowel(last_c) && is_vowel(penult) {
        chars.remove(chars.len() - 2);
        if let Some(last) = chars.last_mut()
            && matches!(*last, 'p' | 'ç' | 't' | 'k')
        {
            *last = yumusat(*last);
        }
        Some(chars.into_iter().collect())
    } else {
        None
    }
}

/// Bilinen bir kök + hâl için ileri üretim (`ileri_üret(kök, ek)`).
/// D-26 gereği: bilinmeyen `p/ç/t/k` köke ünlüyle başlayan ek kesmesiz üretilmez (`None`).
pub fn forward_inflect(stem_key: &str, case: Case) -> Option<String> {
    let stem = turkish_lower(stem_key);
    let ist = istisna_bul(&stem);

    // Ünsüzle başlayan ekler (-da/-de/-ta/-te, -dan/-den/-tan/-ten)
    if matches!(case, Case::Locative | Case::Ablative) {
        let reading = match ist {
            Some(Istisna::InceEk) => {
                // saat → ince ek (-te/-ten)
                if stem.ends_with('t')
                    || stem.ends_with('p')
                    || stem.ends_with('k')
                    || stem.ends_with('ç')
                {
                    let mut r = stem.clone();
                    // ince ünlü vererek okunuşu yönlendir
                    r.pop();
                    r.push('e');
                    r.push(stem.chars().next_back().unwrap());
                    r
                } else {
                    format!("{stem}e")
                }
            }
            _ => stem.clone(),
        };
        let v = last_vowel(&reading)?;
        let d = if ends_with_voiceless(&stem) { 't' } else { 'd' };
        let a = two_way(v);
        return Some(match case {
            Case::Locative => format!("{stem}{d}{a}"),
            Case::Ablative => format!("{stem}{d}{a}n"),
            _ => unreachable!(),
        });
    }

    // Ünlüyle başlayan ekler: Yönelme, Belirtme, İlgi
    if matches!(ist, Some(Istisna::Su)) {
        return Some(match case {
            Case::Dative => "suya".into(),
            Case::Accusative => "suyu".into(),
            Case::Genitive => "suyun".into(),
            _ => unreachable!(),
        });
    }

    // Bilinmeyen p/ç/t/k sözcüklerinde kesmesiz ünlü-ek TAHMİN EDİLMEZ (D-26).
    if ist.is_none() && sert_unsuz_bitimi(&stem) {
        return None;
    }

    let mut base = stem.clone();
    let v_for_harmony = last_vowel(&stem)?;

    match ist {
        Some(Istisna::Yumusar) => {
            if let Some(last) = base.pop() {
                base.push(yumusat(last));
            }
        }
        Some(Istisna::UnluDuser) => {
            if let Some(dropped) = unlu_dusur(&stem) {
                base = dropped;
            }
        }
        _ => {}
    }

    let v = match ist {
        Some(Istisna::InceEk) => 'e',
        _ => v_for_harmony,
    };

    let vowel_end = ends_with_vowel(&base);
    let suf = match case {
        Case::Dative => format!("{}{}", if vowel_end { "y" } else { "" }, two_way(v)),
        Case::Accusative => format!("{}{}", if vowel_end { "y" } else { "" }, four_way(v)),
        Case::Genitive => format!("{}{}n", if vowel_end { "n" } else { "" }, four_way(v)),
        _ => unreachable!(),
    };
    Some(format!("{base}{suf}"))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedCandidate {
    /// Kapsamdaki değişkenin anahtar adı (`turkish_lower`).
    pub stem_key: String,
    /// `None` = yalın hâl; `Some(case)` = ilgili hâl eki.
    pub case: Option<Case>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ResolveResult {
    /// Tek geçerli yorum.
    Unique(ResolvedCandidate),
    /// Birden fazla geçerli yorum (belirsiz).
    Ambiguous(Vec<ResolvedCandidate>),
    /// Hiçbir geçerli yorum yok.
    NotFound {
        /// Bilinmeyen p/ç/t/k sözcüğü için kesme önerisi (ör. `sepet'i`).
        apostrophe_hint: Option<String>,
    },
}

/// Yüzey biçimini (`surface`) kapsamdaki bilinen değişken adları (`known_keys`) ve
/// beklenen olası hâller (`allowed_cases`: boşsa yalın + tüm 5 hâl) üzerinden çözer.
///
/// * Çoğul `-lar/-ler` ekini ayrıştırmaz; `meyveler` tanımlıysa `meyvelere` = `meyveler + e`.
/// * Tahmin yürütmez; birden fazla aday kalırsa `Ambiguous` döner.
pub fn resolve_word(
    surface: &str,
    known_keys: &[String],
    allowed_cases: &[Option<Case>],
) -> ResolveResult {
    let w = turkish_lower(surface);
    let mut candidates: Vec<ResolvedCandidate> = Vec::new();
    let allow = |c: Option<Case>| allowed_cases.is_empty() || allowed_cases.contains(&c);

    // 1. Tam eşleşme (Yalın)
    if allow(None) && known_keys.iter().any(|k| k == &w) {
        candidates.push(ResolvedCandidate {
            stem_key: w.clone(),
            case: None,
        });
    }

    // 2. Ekli eşleşme: her bilinen kök için ileri üretimle karşılaştır
    const CASES: [Case; 5] = [
        Case::Dative,
        Case::Accusative,
        Case::Locative,
        Case::Ablative,
        Case::Genitive,
    ];
    for key in known_keys {
        for &case in &CASES {
            if !allow(Some(case)) {
                continue;
            }
            if let Some(inflected) = forward_inflect(key, case)
                && inflected == w
            {
                let cand = ResolvedCandidate {
                    stem_key: key.clone(),
                    case: Some(case),
                };
                if !candidates.contains(&cand) {
                    candidates.push(cand);
                }
            }
        }
    }

    match candidates.len() {
        1 => ResolveResult::Unique(candidates.remove(0)),
        n if n > 1 => ResolveResult::Ambiguous(candidates),
        _ => {
            // Bilinmeyen p/ç/t/k sözcüğü için kesme önerisi kontrol et
            let mut hint = None;
            for key in known_keys {
                if istisna_bul(key).is_none() && sert_unsuz_bitimi(key) {
                    for &case in &CASES {
                        if !allow(Some(case)) {
                            continue;
                        }
                        if let Some(ek) = expected_suffix(case, key) {
                            let plain = format!("{key}{ek}");
                            let mut soft_stem = key.clone();
                            if let Some(last) = soft_stem.pop() {
                                soft_stem.push(yumusat(last));
                            }
                            let soft = format!("{soft_stem}{ek}");
                            if w == plain || w == soft {
                                hint = Some(format!("{key}'{ek}"));
                                break;
                            }
                        }
                    }
                }
                if hint.is_some() {
                    break;
                }
            }
            ResolveResult::NotFound {
                apostrophe_hint: hint,
            }
        }
    }
}

fn poss3_inflect(stem_key: &str) -> Option<String> {
    let stem = turkish_lower(stem_key);
    let ist = istisna_bul(&stem);
    if matches!(ist, Some(Istisna::Su)) {
        return Some("suyu".into());
    }
    if ist.is_none() && sert_unsuz_bitimi(&stem) {
        return None;
    }
    let mut base = stem.clone();
    let v_for_harmony = last_vowel(&stem)?;
    match ist {
        Some(Istisna::Yumusar) => {
            if let Some(last) = base.pop() {
                base.push(yumusat(last));
            }
        }
        Some(Istisna::UnluDuser) => {
            if let Some(dropped) = unlu_dusur(&stem) {
                base = dropped;
            }
        }
        _ => {}
    }
    let v = match ist {
        Some(Istisna::InceEk) => 'e',
        _ => v_for_harmony,
    };
    let suf = format!(
        "{}{}",
        if ends_with_vowel(&base) { "s" } else { "" },
        four_way(v)
    );
    Some(format!("{base}{suf}"))
}

/// Kayıt alan adlarını yalın, 3. tekil iyelik (`adı`, `bakiyesi`, `şehri`),
/// iyelik+belirtme (`adını`, `bakiyesini`, `şehrini`) ve iyelik+ilgi (`adresinin`, `şehrinin`)
/// biçimleriyle tekil ve deterministik olarak çözer.
pub fn resolve_field_word(surface: &str, known_keys: &[String]) -> ResolveResult {
    let w = turkish_lower(surface);
    let mut matched_stems: Vec<String> = Vec::new();
    let mut add_stem = |stem: &str| {
        if !matched_stems.iter().any(|s| s == stem) {
            matched_stems.push(stem.to_string());
        }
    };

    for key in known_keys {
        if key == &w {
            add_stem(key);
            continue;
        }
        if let Some(p3) = poss3_inflect(key) {
            if p3 == w {
                add_stem(key);
                continue;
            }
            if let Some(lv) = last_vowel(&p3) {
                let fw = four_way(lv);
                let p3_acc = format!("{p3}n{fw}");
                let p3_gen = format!("{p3}n{fw}n");
                if p3_acc == w || p3_gen == w {
                    add_stem(key);
                    continue;
                }
            }
        }
        for case in [Case::Accusative, Case::Genitive] {
            if forward_inflect(key, case).is_some_and(|inf| inf == w) {
                add_stem(key);
                break;
            }
        }
    }

    match matched_stems.len() {
        1 => ResolveResult::Unique(ResolvedCandidate {
            stem_key: matched_stems.remove(0),
            case: None,
        }),
        n if n > 1 => ResolveResult::Ambiguous(
            matched_stems
                .into_iter()
                .map(|stem_key| ResolvedCandidate {
                    stem_key,
                    case: None,
                })
                .collect(),
        ),
        _ => ResolveResult::NotFound {
            apostrophe_hint: None,
        },
    }
}

#[cfg(test)]
mod asama2_tests {
    use super::*;

    #[test]
    fn liste_tum_hal_ekleri_cozumleme() {
        let scope = vec!["liste".to_string()];
        for (w, c) in [
            ("listeye", Case::Dative),
            ("listeyi", Case::Accusative),
            ("listede", Case::Locative),
            ("listeden", Case::Ablative),
            ("listenin", Case::Genitive),
        ] {
            assert_eq!(
                resolve_word(w, &scope, &[]),
                ResolveResult::Unique(ResolvedCandidate {
                    stem_key: "liste".into(),
                    case: Some(c)
                }),
                "{w}"
            );
        }
    }

    #[test]
    fn istisna_ve_ses_olaylari_cozumleme() {
        let scope = vec![
            "kitap".into(),
            "ağaç".into(),
            "çocuk".into(),
            "şehir".into(),
            "saat".into(),
            "su".into(),
        ];
        assert_eq!(
            resolve_word("kitabı", &scope, &[Some(Case::Accusative)]),
            ResolveResult::Unique(ResolvedCandidate {
                stem_key: "kitap".into(),
                case: Some(Case::Accusative)
            })
        );
        assert_eq!(
            resolve_word("ağacı", &scope, &[Some(Case::Accusative)]),
            ResolveResult::Unique(ResolvedCandidate {
                stem_key: "ağaç".into(),
                case: Some(Case::Accusative)
            })
        );
        assert_eq!(
            resolve_word("çocuğu", &scope, &[Some(Case::Accusative)]),
            ResolveResult::Unique(ResolvedCandidate {
                stem_key: "çocuk".into(),
                case: Some(Case::Accusative)
            })
        );
        assert_eq!(
            resolve_word("şehri", &scope, &[Some(Case::Accusative)]),
            ResolveResult::Unique(ResolvedCandidate {
                stem_key: "şehir".into(),
                case: Some(Case::Accusative)
            })
        );
        assert_eq!(
            resolve_word("saate", &scope, &[Some(Case::Dative)]),
            ResolveResult::Unique(ResolvedCandidate {
                stem_key: "saat".into(),
                case: Some(Case::Dative)
            })
        );
        assert_eq!(
            resolve_word("suyu", &scope, &[Some(Case::Accusative)]),
            ResolveResult::Unique(ResolvedCandidate {
                stem_key: "su".into(),
                case: Some(Case::Accusative)
            })
        );
    }

    #[test]
    fn bilinmeyen_sert_unsuzde_tahmin_yok_kesme_onerisi_var() {
        let scope = vec!["sepet".into()];
        assert_eq!(
            resolve_word("sepedi", &scope, &[Some(Case::Accusative)]),
            ResolveResult::NotFound {
                apostrophe_hint: Some("sepet'i".into())
            }
        );
        assert_eq!(
            resolve_word("sepeti", &scope, &[Some(Case::Accusative)]),
            ResolveResult::NotFound {
                apostrophe_hint: Some("sepet'i".into())
            }
        );
        // Ama ünsüzle başlayan -de/-den deterministik olarak çözülür:
        assert_eq!(
            resolve_word("sepette", &scope, &[Some(Case::Locative)]),
            ResolveResult::Unique(ResolvedCandidate {
                stem_key: "sepet".into(),
                case: Some(Case::Locative)
            })
        );
    }

    #[test]
    fn belirsizlik_yas_ve_yasi() {
        let scope = vec!["yaş".into(), "yaşı".into()];
        match resolve_word("yaşı", &scope, &[None, Some(Case::Accusative)]) {
            ResolveResult::Ambiguous(cands) => assert_eq!(cands.len(), 2),
            other => panic!("belirsizlik bekleniyordu, gelen: {other:?}"),
        }
    }

    #[test]
    fn cogul_ek_ayristirilmaz() {
        let scope = vec!["meyve".into(), "meyveler".into()];
        assert_eq!(
            resolve_word("meyvelere", &scope, &[Some(Case::Dative)]),
            ResolveResult::Unique(ResolvedCandidate {
                stem_key: "meyveler".into(),
                case: Some(Case::Dative)
            })
        );
        let only_singular = vec!["meyve".into()];
        assert_eq!(
            resolve_word("meyvelere", &only_singular, &[Some(Case::Dative)]),
            ResolveResult::NotFound {
                apostrophe_hint: None
            }
        );
    }

    #[test]
    fn kayit_alan_iyelik_ve_hal_ekleri() {
        let alanlar = vec![
            "ad".into(),
            "yaş".into(),
            "bakiye".into(),
            "adres".into(),
            "şehir".into(),
            "ilçe".into(),
        ];
        for (yuzey, beklenen) in [
            ("ad", "ad"),
            ("adı", "ad"),
            ("adını", "ad"),
            ("yaşı", "yaş"),
            ("yaşını", "yaş"),
            ("bakiyesi", "bakiye"),
            ("bakiyesini", "bakiye"),
            ("adresi", "adres"),
            ("adresinin", "adres"),
            ("şehri", "şehir"),
            ("şehrini", "şehir"),
            ("ilçesi", "ilçe"),
            ("ilçesini", "ilçe"),
        ] {
            assert_eq!(
                resolve_field_word(yuzey, &alanlar),
                ResolveResult::Unique(ResolvedCandidate {
                    stem_key: beklenen.into(),
                    case: None,
                }),
                "{yuzey} -> {beklenen}"
            );
        }
    }
}
