//! Elle yazılmış, bağlamsız lexer. Her token bayt aralığını taşır.
//! Hatalarda durmaz: tanılama biriktirir ve devam eder.

use kadir_diagnostics::{Diagnostic, Phase, Span};

#[derive(Clone, Debug, PartialEq)]
pub enum StrPart {
    Lit(String),
    Var { text: String, span: Span },
}

#[derive(Clone, Debug, PartialEq)]
pub enum TokKind {
    /// Sözcük (anahtar sözcük veya ad). Ham yazım; karşılaştırma anahtarı parser'da.
    Word(String),
    /// Kesmeli sözcük: `Ankara'dan`.
    WordSuffix {
        word: String,
        suffix: String,
    },
    /// Sayı metni (`18` / `3.5`), isteğe bağlı kesmeli ek (`18'den`).
    Number {
        text: String,
        suffix: Option<String>,
    },
    Str(String),
    /// İçinde `{ad}` yerleştirme bulunan metin.
    TemplateStr(Vec<StrPart>),
    /// `)` sonrası kesmeli ek: `(a + b)'den`.
    Suffix(String),
    Dot,
    Comma,
    Colon,
    ColonColon,
    Question,
    LParen,
    RParen,
    LBracket,
    RBracket,
    Plus,
    Minus,
    Arrow,
    FatArrow,
    Star,
    Slash,
    SlashSlash,
    Percent,
    Eof,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Token {
    pub kind: TokKind,
    pub span: Span,
}

fn is_word_start(c: char) -> bool {
    c.is_alphabetic() || c == '_'
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || ('\u{0300}'..='\u{036F}').contains(&c)
}

fn is_apostrophe(c: char) -> bool {
    c == '\'' || c == '\u{2019}'
}

pub fn lex(src: &str) -> (Vec<Token>, Vec<Diagnostic>) {
    let chars: Vec<(usize, char)> = src.char_indices().collect();
    let n = chars.len();
    let end_of = |i: usize| if i < n { chars[i].0 } else { src.len() };
    let mut toks = Vec::new();
    let mut diags = Vec::new();
    let mut i = 0;

    macro_rules! err {
        ($code:expr, $span:expr, $($m:tt)*) => {
            diags.push(Diagnostic::error(Phase::Sozcuk, $code, $span, format!($($m)*)))
        };
    }

    while i < n {
        let (start, c) = chars[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if c == '#' {
            while i < n && chars[i].1 != '\n' {
                i += 1;
            }
            continue;
        }
        // Sözcük
        if is_word_start(c) {
            let mut j = i;
            while j < n && is_word_char(chars[j].1) {
                j += 1;
            }
            let word: String = chars[i..j].iter().map(|x| x.1).collect();
            if j + 1 < n && is_apostrophe(chars[j].1) && chars[j + 1].1.is_alphabetic() {
                let mut k = j + 1;
                while k < n && chars[k].1.is_alphabetic() {
                    k += 1;
                }
                let suffix: String = chars[j + 1..k].iter().map(|x| x.1).collect();
                toks.push(Token {
                    kind: TokKind::WordSuffix { word, suffix },
                    span: Span::new(start, end_of(k)),
                });
                i = k;
            } else {
                toks.push(Token {
                    kind: TokKind::Word(word),
                    span: Span::new(start, end_of(j)),
                });
                i = j;
            }
            continue;
        }
        // Sayı
        if c.is_ascii_digit() {
            let mut j = i;
            while j < n && chars[j].1.is_ascii_digit() {
                j += 1;
            }
            if j + 1 < n && chars[j].1 == '.' && chars[j + 1].1.is_ascii_digit() {
                j += 1;
                while j < n && chars[j].1.is_ascii_digit() {
                    j += 1;
                }
            } else if j + 1 < n && chars[j].1 == ',' && chars[j + 1].1.is_ascii_digit() {
                err!(
                    "K0103",
                    Span::new(start, end_of(j + 2)),
                    "Ondalık sayılarda virgül değil nokta kullanmalısın. Örneğin `3,5` yerine `3.5` yaz."
                );
                // sayının kendisini yine de üret; kalan kısım sonraki turda okunur
            }
            let text: String = chars[i..j].iter().map(|x| x.1).collect();
            if j < n && is_apostrophe(chars[j].1) && j + 1 < n && chars[j + 1].1.is_alphabetic() {
                let mut k = j + 1;
                while k < n && chars[k].1.is_alphabetic() {
                    k += 1;
                }
                let suffix: String = chars[j + 1..k].iter().map(|x| x.1).collect();
                toks.push(Token {
                    kind: TokKind::Number {
                        text,
                        suffix: Some(suffix),
                    },
                    span: Span::new(start, end_of(k)),
                });
                i = k;
            } else if j < n && chars[j].1.is_alphabetic() {
                let mut k = j;
                while k < n && is_word_char(chars[k].1) {
                    k += 1;
                }
                let eki: String = chars[j..k].iter().map(|x| x.1).collect();
                err!(
                    "K0104",
                    Span::new(start, end_of(k)),
                    "Sayıya gelen ekleri kesme işaretiyle ayırmalısın. Örneğin `{text}{eki}` yerine `{text}'{eki}` yaz."
                );
                toks.push(Token {
                    kind: TokKind::Number { text, suffix: None },
                    span: Span::new(start, end_of(j)),
                });
                i = k;
            } else {
                toks.push(Token {
                    kind: TokKind::Number { text, suffix: None },
                    span: Span::new(start, end_of(j)),
                });
                i = j;
            }
            continue;
        }
        // Metin
        if c == '"' {
            let mut j = i + 1;
            let mut parts: Vec<StrPart> = Vec::new();
            let mut has_vars = false;
            let mut s = String::new();
            let mut closed = false;
            while j < n {
                let (pos, ch) = chars[j];
                match ch {
                    '"' => {
                        closed = true;
                        j += 1;
                        break;
                    }
                    '\\' => {
                        let Some(&(_, e)) = chars.get(j + 1) else {
                            j += 1;
                            break;
                        };
                        let esc_span = Span::new(pos, end_of(j + 2));
                        match e {
                            'n' => s.push('\n'),
                            't' => s.push('\t'),
                            'r' => s.push('\r'),
                            '"' => s.push('"'),
                            '\\' => s.push('\\'),
                            '{' => s.push('{'),
                            '}' => s.push('}'),
                            other => err!(
                                "K0102",
                                esc_span,
                                "Metnin içinde `\\{other}` kaçış dizisini tanımıyorum. Kullanabileceklerin: \\n \\t \\r \\\" \\\\ \\{{ \\}}"
                            ),
                        }
                        j += 2;
                    }
                    '{' => {
                        if !s.is_empty() {
                            parts.push(StrPart::Lit(std::mem::take(&mut s)));
                        }
                        has_vars = true;
                        let mut k = j + 1;
                        let mut inner = String::new();
                        let mut brace_closed = false;
                        while k < n {
                            let (kpos, kch) = chars[k];
                            if kch == '}' {
                                brace_closed = true;
                                k += 1;
                                break;
                            }
                            if kch == '{' {
                                err!(
                                    "K0106",
                                    Span::new(kpos, end_of(k + 1)),
                                    "Metin yerleştirmede iç içe `{{` kullanılamaz. Düz süslü parantez için `\\{{` yaz."
                                );
                                k += 1;
                                continue;
                            }
                            if kch == '"' {
                                break;
                            }
                            inner.push(kch);
                            k += 1;
                        }
                        let vspan = Span::new(pos, end_of(k));
                        if !brace_closed {
                            err!(
                                "K0105",
                                vspan,
                                "Metnin içindeki `{{` işaretini kapatmadın. Değişken adından sonra `}}` yaz veya düz parantez için `\\{{` kullan."
                            );
                        } else {
                            let trimmed = inner.trim();
                            if trimmed.is_empty() {
                                err!(
                                    "K0107",
                                    vspan,
                                    "Metnin içinde boş `{{}}` var. Süslü parantezin içine bir değişken adı yazmalısın, örneğin `\"Merhaba {{isim}}\"`."
                                );
                            } else {
                                let mut chars_it = trimmed.chars();
                                let valid = chars_it.next().is_some_and(is_word_start)
                                    && chars_it.all(is_word_char);
                                if !valid {
                                    err!(
                                        "K0108",
                                        vspan,
                                        "`{{{trimmed}}}` geçerli bir değişken adı değil. Metin içine yalnızca tek bir değişken adı yerleştirebilirsin."
                                    );
                                } else {
                                    parts.push(StrPart::Var {
                                        text: trimmed.to_string(),
                                        span: vspan,
                                    });
                                }
                            }
                        }
                        j = k;
                    }
                    _ => {
                        s.push(ch);
                        j += 1;
                    }
                }
            }
            if !closed {
                err!(
                    "K0101",
                    Span::new(start, end_of(i + 1)),
                    "Bu metni açtın ama kapatmadın. Metnin sonuna bir `\"` işareti koymalısın."
                );
            }
            if has_vars {
                if !s.is_empty() {
                    parts.push(StrPart::Lit(s));
                }
                toks.push(Token {
                    kind: TokKind::TemplateStr(parts),
                    span: Span::new(start, end_of(j)),
                });
            } else {
                toks.push(Token {
                    kind: TokKind::Str(s),
                    span: Span::new(start, end_of(j)),
                });
            }
            i = j;
            continue;
        }
        let single = |kind: TokKind, len: usize| Token {
            kind,
            span: Span::new(start, end_of(i + len)),
        };
        match c {
            '.' => toks.push(single(TokKind::Dot, 1)),
            ',' => toks.push(single(TokKind::Comma, 1)),
            ':' => {
                if i + 1 < n && chars[i + 1].1 == ':' {
                    toks.push(single(TokKind::ColonColon, 2));
                    i += 2;
                    continue;
                }
                toks.push(single(TokKind::Colon, 1));
            }
            '?' => toks.push(single(TokKind::Question, 1)),
            '(' => toks.push(single(TokKind::LParen, 1)),
            ')' => {
                toks.push(single(TokKind::RParen, 1));
                if i + 2 < n && is_apostrophe(chars[i + 1].1) && chars[i + 2].1.is_alphabetic() {
                    let mut k = i + 2;
                    while k < n && chars[k].1.is_alphabetic() {
                        k += 1;
                    }
                    let suffix: String = chars[i + 2..k].iter().map(|x| x.1).collect();
                    toks.push(Token {
                        kind: TokKind::Suffix(suffix),
                        span: Span::new(end_of(i + 1), end_of(k)),
                    });
                    i = k;
                    continue;
                }
            }
            '[' => toks.push(single(TokKind::LBracket, 1)),
            ']' => toks.push(single(TokKind::RBracket, 1)),
            '+' => toks.push(single(TokKind::Plus, 1)),
            '-' => {
                if i + 1 < n && chars[i + 1].1 == '>' {
                    toks.push(single(TokKind::Arrow, 2));
                    i += 1;
                } else {
                    toks.push(single(TokKind::Minus, 1));
                }
            }
            '*' => toks.push(single(TokKind::Star, 1)),
            '%' => toks.push(single(TokKind::Percent, 1)),
            '/' => {
                if i + 1 < n && chars[i + 1].1 == '/' {
                    toks.push(single(TokKind::SlashSlash, 2));
                    i += 1;
                } else {
                    toks.push(single(TokKind::Slash, 1));
                }
            }
            other => {
                if other == '=' && i + 1 < n && chars[i + 1].1 == '>' {
                    toks.push(single(TokKind::FatArrow, 2));
                    i += 2;
                    continue;
                }
                let span = Span::new(start, end_of(i + 1));
                let ipucu = match other {
                    '=' => " Değer vermek için `yaş 20 olsun.` gibi yazabilirsin.",
                    '<' | '>' => " Karşılaştırmak için `yaş 18'den büyük mü?` gibi yazabilirsin.",
                    '{' | '}' => {
                        " Süslü parantez yalnızca metin içi yerleştirme (`\"Merhaba {isim}\"`) için kullanılır."
                    }
                    '\'' | '\u{2019}' => {
                        " Kesme işareti yalnızca bir sözcüğün veya sayının hemen ardından, ek için kullanılır (`18'den`)."
                    }
                    _ => "",
                };
                err!("K0100", span, "`{other}` karakterini tanıyamadım.{ipucu}");
            }
        }
        i += 1;
    }
    toks.push(Token {
        kind: TokKind::Eof,
        span: Span::new(src.len(), src.len()),
    });
    (toks, diags)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(s: &str) -> Vec<TokKind> {
        let (t, d) = lex(s);
        assert!(d.is_empty(), "beklenmeyen hata: {d:?}");
        t.into_iter().map(|t| t.kind).collect()
    }

    #[test]
    fn turkce_karakterler_ve_sayilar() {
        let k = kinds("yaş 20 olsun.");
        assert_eq!(k[0], TokKind::Word("yaş".into()));
        assert_eq!(
            k[1],
            TokKind::Number {
                text: "20".into(),
                suffix: None
            }
        );
        assert_eq!(k[2], TokKind::Word("olsun".into()));
        assert_eq!(k[3], TokKind::Dot);
    }

    #[test]
    fn kesmeli_sayi_ve_soz() {
        let k = kinds("18'den Ankara'dan 18’e");
        assert_eq!(
            k[0],
            TokKind::Number {
                text: "18".into(),
                suffix: Some("den".into())
            }
        );
        assert_eq!(
            k[1],
            TokKind::WordSuffix {
                word: "Ankara".into(),
                suffix: "dan".into()
            }
        );
        assert_eq!(
            k[2],
            TokKind::Number {
                text: "18".into(),
                suffix: Some("e".into())
            }
        );
    }

    #[test]
    fn ondalik_nokta_ve_cumle_sonu() {
        let k = kinds("3.5 3.");
        assert_eq!(
            k[0],
            TokKind::Number {
                text: "3.5".into(),
                suffix: None
            }
        );
        assert_eq!(
            k[1],
            TokKind::Number {
                text: "3".into(),
                suffix: None
            }
        );
        assert_eq!(k[2], TokKind::Dot);
    }

    #[test]
    fn ondalik_virgul_hatali() {
        let (_, d) = lex("x 3,5 olsun.");
        assert!(d.iter().any(|d| d.code == "K0103"));
    }

    #[test]
    fn metin_kacislar_ve_konum() {
        let (t, d) = lex("\"a\\nb\\\"c\" de.");
        assert!(d.is_empty());
        assert_eq!(t[0].kind, TokKind::Str("a\nb\"c".into()));
        assert_eq!(t[0].span, Span::new(0, 9));
    }

    #[test]
    fn metin_icinde_turkce_icerik_degismez() {
        let (t, _) = lex("\"İSİM ışık ÇAĞRI\"");
        assert_eq!(t[0].kind, TokKind::Str("İSİM ışık ÇAĞRI".into()));
    }

    #[test]
    fn kapanmayan_metin_ve_gecersiz_karakter() {
        let (_, d) = lex("\"abc");
        assert!(d.iter().any(|d| d.code == "K0101"));
        let (_, d) = lex("x = 5");
        assert!(
            d.iter()
                .any(|d| d.code == "K0100" && d.message.contains("olsun"))
        );
    }

    #[test]
    fn yorum_ve_cok_satir() {
        let k = kinds("# yorum\nx\n# son");
        assert_eq!(k.len(), 2);
    }

    #[test]
    fn rakamla_biten_ad() {
        let k = kinds("oyuncu1 ürün2026 sayı10");
        assert_eq!(k[0], TokKind::Word("oyuncu1".into()));
        assert_eq!(k[1], TokKind::Word("ürün2026".into()));
        assert_eq!(k[2], TokKind::Word("sayı10".into()));
    }

    #[test]
    fn sayiya_kesmesiz_ek_hatasi() {
        let (_, d) = lex("18den");
        assert!(d.iter().any(|d| d.code == "K0104"));
    }

    #[test]
    fn parantez_sonrasi_ek() {
        let k = kinds("(a)'dan");
        assert_eq!(k[3], TokKind::Suffix("dan".into()));
    }

    #[test]
    fn bolme_isleclari() {
        let k = kinds("/ // %");
        assert_eq!(
            &k[..3],
            &[TokKind::Slash, TokKind::SlashSlash, TokKind::Percent]
        );
    }
}
