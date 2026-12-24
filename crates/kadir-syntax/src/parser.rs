//! Elle yazılmış ayrıştırıcı.
//!
//! Strateji (bkz. docs/GRAMMAR.md): Türkçede yüklem sonda olduğundan önce **cümle sınırı**
//! (`.`, `:`, `?`) bulunur, sonra son sözcüğe göre kalıp seçilir, sonra kalıp ayrıştırılır.
//! Geri izleme yoktur. Hatada cümle sınırında senkronize olunur; birden çok hata raporlanır.

use crate::ast::*;
use crate::lexer::{StrPart, TokKind, Token, lex};
use kadir_diagnostics::{Diagnostic, Phase, Span};
use kadir_morphology as morph;
use morph::{Case, SuffixCheck};

/// Değişken adı olamayan sert ayrılmış sözcükler (anahtar biçimiyle).
pub const RESERVED: &[&str] = &[
    "olsun",
    "artık",
    "de",
    "tamamdır",
    "öyleyse",
    "yoksa",
    "değilse",
    "ve",
    "veya",
    "değil",
    "doğru",
    "yanlış",
    "yok",
    "boş",
    "ekle",
    "çıkar",
    "artır",
    "azalt",
    "sırala",
    "boşalt",
    "ara",
    "oku",
    "yaz",
    "sor",
    "yap",
    "dene",
    "geri",
    "ver",
    "çık",
    "geç",
    "mi",
    "mı",
    "mu",
    "mü",
];

pub fn is_reserved(key: &str) -> bool {
    RESERVED.contains(&key)
}

pub struct ParseResult {
    pub program: Program,
    pub diagnostics: Vec<Diagnostic>,
}

impl ParseResult {
    pub fn has_errors(&self) -> bool {
        self.diagnostics
            .iter()
            .any(|d| d.severity == kadir_diagnostics::Severity::Hata)
    }
}

/// Kaynak metni sözcüklere ve AST'ye çevirir.
pub fn parse(src: &str) -> ParseResult {
    let (tokens, mut diagnostics) = lex(src);
    let mut p = Parser {
        toks: &tokens,
        pos: 0,
        diags: Vec::new(),
    };
    let program = p.program();
    diagnostics.extend(p.diags);
    ParseResult {
        program,
        diagnostics,
    }
}

type PResult<T> = Result<T, Diagnostic>;

fn perr(code: &'static str, span: Span, msg: impl Into<String>) -> Diagnostic {
    Diagnostic::error(Phase::Ayristirma, code, span, msg)
}

fn key_of(t: &Token) -> Option<String> {
    match &t.kind {
        TokKind::Word(w) => Some(morph::ident_key(w)),
        _ => None,
    }
}

fn is_kw(t: &Token, kw: &str) -> bool {
    key_of(t).as_deref() == Some(kw)
}

fn entity_base_name(tok: &Token) -> Option<String> {
    match &tok.kind {
        TokKind::WordSuffix { word, .. } => Some(morph::ident_key(word)),
        TokKind::Word(w) => {
            let k = morph::ident_key(w);
            for suf in ["yu", "yü", "yı", "yi", "u", "ü", "ı", "i"] {
                if let Some(stem) = k.strip_suffix(suf)
                    && stem.chars().count() >= 3
                    && matches!(
                        stem,
                        "oyuncu"
                            | "duvar"
                            | "elma"
                            | "altın"
                            | "engel"
                            | "top"
                            | "kutu"
                            | "hedef"
                            | "dusman"
                            | "düşman"
                    )
                {
                    return Some(stem.to_string());
                }
            }
            Some(k)
        }
        TokKind::Str(s) => Some(morph::ident_key(s)),
        _ => None,
    }
}

fn describe(t: &Token) -> String {
    match &t.kind {
        TokKind::Word(w) => format!("`{w}`"),
        TokKind::WordSuffix { word, suffix } => format!("`{word}'{suffix}`"),
        TokKind::Number { text, suffix: None } => format!("`{text}`"),
        TokKind::Number {
            text,
            suffix: Some(s),
        } => format!("`{text}'{s}`"),
        TokKind::Str(_) | TokKind::TemplateStr(_) => "bir metin".into(),
        TokKind::Suffix(s) => format!("`'{s}`"),
        TokKind::Dot => "`.`".into(),
        TokKind::Comma => "`,`".into(),
        TokKind::Colon => "`:`".into(),
        TokKind::ColonColon => "`::`".into(),
        TokKind::Question => "`?`".into(),
        TokKind::LParen => "`(`".into(),
        TokKind::RParen => "`)`".into(),
        TokKind::LBracket => "`[`".into(),
        TokKind::RBracket => "`]`".into(),
        TokKind::Plus => "`+`".into(),
        TokKind::Minus => "`-`".into(),
        TokKind::Arrow => "`->`".into(),
        TokKind::FatArrow => "`=>`".into(),
        TokKind::Star => "`*`".into(),
        TokKind::Slash => "`/`".into(),
        TokKind::SlashSlash => "`//`".into(),
        TokKind::Percent => "`%`".into(),
        TokKind::Eof => "dosyanın sonu".into(),
    }
}

// ===========================================================================
// Cümle/blok düzeyi
// ===========================================================================

struct Parser<'a> {
    toks: &'a [Token],
    pos: usize,
    diags: Vec<Diagnostic>,
}

fn is_terminator(k: &TokKind) -> bool {
    matches!(k, TokKind::Dot | TokKind::Colon | TokKind::Question)
}

impl<'a> Parser<'a> {
    fn peek(&self) -> &Token {
        &self.toks[self.pos.min(self.toks.len() - 1)]
    }

    fn at_eof(&self) -> bool {
        matches!(self.peek().kind, TokKind::Eof)
    }

    fn program(&mut self) -> Program {
        let mut stmts = Vec::new();
        while !self.at_eof() {
            if let Some(s) = self.statement() {
                stmts.push(s);
            }
        }
        Program { stmts }
    }

    /// `pos`'tan itibaren ilk cümle sonlandırıcısının indeksi (parantez derinliği 0).
    fn find_terminator(&self, from: usize) -> Option<usize> {
        let mut depth = 0i32;
        for (i, tok) in self.toks.iter().enumerate().skip(from) {
            match &tok.kind {
                TokKind::LParen | TokKind::LBracket => depth += 1,
                TokKind::RParen | TokKind::RBracket => depth -= 1,
                k if is_terminator(k) && depth <= 0 => return Some(i),
                TokKind::Eof => return None,
                _ => {}
            }
        }
        None
    }

    /// Hata sonrası: bir sonraki `.` sonrasına (veya dosya sonuna) atla.
    fn skip_sentence(&mut self) {
        while !self.at_eof() {
            let k = self.peek().kind.clone();
            self.pos += 1;
            if matches!(k, TokKind::Dot) {
                break;
            }
        }
    }

    /// Bilinmeyen bir `:` açılışının gövdesini, eşleşen `tamamdır.`a kadar atlar.
    fn skip_block_body(&mut self) {
        let mut depth = 1;
        while !self.at_eof() && depth > 0 {
            let t = self.peek().clone();
            self.pos += 1;
            match t.kind {
                TokKind::Colon => depth += 1,
                TokKind::Word(ref w) if morph::ident_key(w) == "tamamdır" => {
                    depth -= 1;
                    if matches!(self.peek().kind, TokKind::Dot) {
                        self.pos += 1;
                    }
                }
                _ => {}
            }
        }
    }

    fn statement(&mut self) -> Option<Stmt> {
        let start_tok = self.peek().clone();
        // Boş cümle
        if matches!(start_tok.kind, TokKind::Dot) {
            self.diags.push(perr(
                "K0200",
                start_tok.span,
                "Burada boş bir cümle var. Fazladan bir nokta koymuş olabilirsin.",
            ));
            self.pos += 1;
            return None;
        }
        // Kapatılmamış/yersiz blok sözcükleri
        for (kw, msg) in [
            (
                "tamamdır",
                "`tamamdır.` yazdın ama kapatılacak açık bir bölüm yok.",
            ),
            (
                "yoksa",
                "`yoksa` yalnızca bir `öyleyse:` bölümünün devamı olarak yazılabilir.",
            ),
            (
                "değilse",
                "`değilse:` yalnızca bir `öyleyse:` bölümünün devamı olarak yazılabilir.",
            ),
        ] {
            if is_kw(&start_tok, kw) {
                self.diags.push(perr("K0201", start_tok.span, msg));
                self.skip_sentence();
                return None;
            }
        }
        let Some(term) = self.find_terminator(self.pos) else {
            let last = self.toks[self.toks.len().saturating_sub(2).max(self.pos)].span;
            self.diags.push(
                perr("K0202", last, "Bu cümlenin nerede bittiğini anlayamadım. Cümlenin sonuna bir nokta (`.`) koymalısın.")
            );
            self.pos = self.toks.len() - 1;
            return None;
        };
        match self.toks[term].kind {
            TokKind::Question => self.if_statement(),
            TokKind::Dot => {
                let r = self.simple_statement(term);
                self.pos = term + 1;
                match r {
                    Ok(s) => Some(s),
                    Err(d) => {
                        self.diags.push(d);
                        None
                    }
                }
            }
            TokKind::Colon => self.colon_statement(term),
            _ => unreachable!("find_terminator yalnız ., ?, : döndürür"),
        }
    }

    fn colon_statement(&mut self, term: usize) -> Option<Stmt> {
        let first = self.pos;
        let open_span = self.toks[first].span.to(self.toks[term].span);
        let slice = &self.toks[first..term];

        // `... kere şunu yap:`
        if slice.len() >= 3
            && is_kw(&slice[slice.len() - 3], "kere")
            && is_kw(&slice[slice.len() - 2], "şunu")
            && is_kw(&slice[slice.len() - 1], "yap")
        {
            let count_toks = &slice[..slice.len() - 3];
            let count = if count_toks.is_empty() {
                self.diags.push(perr(
                    "K0243",
                    open_span,
                    "`kere şunu yap:` dedin ama kaç kere yapılacağını belirtmedin. Örneğin `5 kere şunu yap:` yaz.",
                ));
                Expr {
                    kind: ExprKind::Int(0),
                    span: open_span,
                }
            } else {
                parse_value(count_toks, slice[slice.len() - 3].span).unwrap_or_else(|d| {
                    self.diags.push(d);
                    Expr {
                        kind: ExprKind::Int(0),
                        span: open_span,
                    }
                })
            };
            self.pos = term + 1;
            let body = self.block();
            let end_span = self.expect_tamamdir(open_span);
            return Some(Stmt {
                kind: StmtKind::RepeatCount { count, body },
                span: open_span.to(end_span),
            });
        }

        // `... olduğu/olmadığı sürece şunu yap:`
        if slice.len() >= 3
            && is_kw(&slice[slice.len() - 3], "sürece")
            && is_kw(&slice[slice.len() - 2], "şunu")
            && is_kw(&slice[slice.len() - 1], "yap")
        {
            let cond_part = &slice[..slice.len() - 3];
            let cond = if let Some(last_w) = cond_part.last() {
                if is_kw(last_w, "olduğu") || is_kw(last_w, "olmadığı") {
                    let negate = is_kw(last_w, "olmadığı");
                    let inner_toks = &cond_part[..cond_part.len() - 1];
                    match parse_while_condition(inner_toks, last_w.span) {
                        Ok(c) => {
                            if negate {
                                Expr {
                                    span: c.span.to(last_w.span),
                                    kind: ExprKind::Unary(UnOp::Not, Box::new(c)),
                                }
                            } else {
                                c
                            }
                        }
                        Err(d) => {
                            self.diags.push(d);
                            Expr {
                                kind: ExprKind::Bool(false),
                                span: open_span,
                            }
                        }
                    }
                } else {
                    self.diags.push(perr(
                        "K0245",
                        last_w.span,
                        "`sürece şunu yap:` kalıbından önce `olduğu` veya `olmadığı` gelmeli. Örneğin `sayı 10'dan küçük olduğu sürece şunu yap:`.",
                    ));
                    Expr {
                        kind: ExprKind::Bool(false),
                        span: open_span,
                    }
                }
            } else {
                self.diags.push(perr(
                    "K0244",
                    open_span,
                    "`sürece şunu yap:` dedin ama bir koşul vermedin. Örneğin `sayı 10'dan küçük olduğu sürece şunu yap:`.",
                ));
                Expr {
                    kind: ExprKind::Bool(false),
                    span: open_span,
                }
            };
            self.pos = term + 1;
            let body = self.block();
            let end_span = self.expect_tamamdir(open_span);
            return Some(Stmt {
                kind: StmtKind::RepeatWhile { cond, body },
                span: open_span.to(end_span),
            });
        }

        // `AD(ilgi) her birini V olarak aklında tut:`
        if slice.len() >= 6
            && is_kw(&slice[1], "her")
            && is_kw(&slice[2], "birini")
            && is_kw(&slice[slice.len() - 3], "olarak")
            && is_kw(&slice[slice.len() - 2], "aklında")
            && is_kw(&slice[slice.len() - 1], "tut")
        {
            let container = match parse_word_ref(&slice[0]) {
                Ok(w) => w,
                Err(d) => {
                    self.diags.push(d);
                    self.pos = term + 1;
                    self.skip_block_body();
                    return None;
                }
            };
            if slice.len() == 7 {
                let var = parse_ident(&slice[3]).map_err(|d| {
                    self.diags.push(d);
                });
                let Ok(var) = var else {
                    self.pos = term + 1;
                    self.skip_block_body();
                    return None;
                };
                self.pos = term + 1;
                let body = self.block();
                let end_span = self.expect_tamamdir(open_span);
                return Some(Stmt {
                    kind: StmtKind::ForEach {
                        container,
                        var,
                        val_var: None,
                        body,
                    },
                    span: open_span.to(end_span),
                });
            }
            if slice.len() == 9 && is_kw(&slice[4], "ve") {
                let Ok(var) = parse_ident(&slice[3]).map_err(|d| self.diags.push(d)) else {
                    self.pos = term + 1;
                    self.skip_block_body();
                    return None;
                };
                let Ok(val_var) = parse_ident(&slice[5]).map_err(|d| self.diags.push(d)) else {
                    self.pos = term + 1;
                    self.skip_block_body();
                    return None;
                };
                self.pos = term + 1;
                let body = self.block();
                let end_span = self.expect_tamamdir(open_span);
                return Some(Stmt {
                    kind: StmtKind::ForEach {
                        container,
                        var,
                        val_var: Some(val_var),
                        body,
                    },
                    span: open_span.to(end_span),
                });
            }
            self.diags.push(perr(
                "K0246",
                open_span,
                "`her birini ... olarak aklında tut:` kalıbında tek değişken (liste) veya `K ve V` (sözlük) yazmalısın.",
            ));
            self.pos = term + 1;
            self.skip_block_body();
            return None;
        }

        // `bir oyun oluştur:`
        if slice.len() == 3
            && is_kw(&slice[0], "bir")
            && is_kw(&slice[1], "oyun")
            && is_kw(&slice[2], "oluştur")
        {
            self.pos = term + 1;
            let body = self.block();
            let end_span = self.expect_tamamdir(open_span);
            return Some(Stmt {
                kind: StmtKind::GameApp(body),
                span: open_span.to(end_span),
            });
        }

        // `oyun her karede:`
        if slice.len() == 3
            && is_kw(&slice[0], "oyun")
            && is_kw(&slice[1], "her")
            && is_kw(&slice[2], "karede")
        {
            self.pos = term + 1;
            let body = self.block();
            let end_span = self.expect_tamamdir(open_span);
            return Some(Stmt {
                kind: StmtKind::GameLoop(body),
                span: open_span.to(end_span),
            });
        }

        // `AD oluştur:` (varlık tanımı: `konumu X ve Y olsun. boyutu W ve H olsun. rengi R olsun.`)
        if slice.len() == 2
            && is_kw(&slice[1], "oluştur")
            && let Some(name) = entity_base_name(&slice[0])
        {
            self.pos = term + 1;
            let mut x: Option<Expr> = None;
            let mut y: Option<Expr> = None;
            let mut w: Option<Expr> = None;
            let mut h: Option<Expr> = None;
            let mut color: Option<Expr> = None;
            while self.pos < self.toks.len() {
                if is_kw(&self.toks[self.pos], "tamamdır") {
                    break;
                }
                let Some(dot_pos) = self.toks[self.pos..]
                    .iter()
                    .position(|t| matches!(t.kind, TokKind::Dot))
                else {
                    break;
                };
                let abs_dot = self.pos + dot_pos;
                let sub = &self.toks[self.pos..abs_dot];
                if sub.len() >= 4
                    && is_kw(&sub[0], "konumu")
                    && is_kw(&sub[sub.len() - 1], "olsun")
                    && let Some(ve_p) = sub[1..sub.len() - 1].iter().position(|t| is_kw(t, "ve"))
                {
                    let abs_ve = 1 + ve_p;
                    x = parse_value(&sub[1..abs_ve], sub[abs_ve].span).ok();
                    y = parse_value(&sub[abs_ve + 1..sub.len() - 1], sub[sub.len() - 1].span).ok();
                } else if sub.len() >= 4
                    && is_kw(&sub[0], "boyutu")
                    && is_kw(&sub[sub.len() - 1], "olsun")
                    && let Some(ve_p) = sub[1..sub.len() - 1].iter().position(|t| is_kw(t, "ve"))
                {
                    let abs_ve = 1 + ve_p;
                    w = parse_value(&sub[1..abs_ve], sub[abs_ve].span).ok();
                    h = parse_value(&sub[abs_ve + 1..sub.len() - 1], sub[sub.len() - 1].span).ok();
                } else if sub.len() >= 3
                    && is_kw(&sub[0], "rengi")
                    && is_kw(&sub[sub.len() - 1], "olsun")
                {
                    let c_tok = &sub[1..sub.len() - 1];
                    let c_str = c_tok
                        .iter()
                        .map(|t| match &t.kind {
                            TokKind::Word(s) | TokKind::Str(s) => s.as_str(),
                            _ => "",
                        })
                        .filter(|s| !s.is_empty())
                        .collect::<Vec<_>>()
                        .join(" ");
                    color = Some(Expr {
                        kind: ExprKind::Str(c_str),
                        span: sub[1].span,
                    });
                }
                self.pos = abs_dot + 1;
            }
            let end_span = self.expect_tamamdir(open_span);
            let zero = || Expr {
                kind: ExprKind::Int(0),
                span: open_span,
            };
            let def_sz = || Expr {
                kind: ExprKind::Int(48),
                span: open_span,
            };
            return Some(Stmt {
                kind: StmtKind::GameEntity {
                    name,
                    x: Box::new(x.unwrap_or_else(zero)),
                    y: Box::new(y.unwrap_or_else(zero)),
                    w: Box::new(w.unwrap_or_else(def_sz)),
                    h: Box::new(h.unwrap_or_else(def_sz)),
                    color: Box::new(color.unwrap_or_else(|| Expr {
                        kind: ExprKind::Str("mavi".to_string()),
                        span: open_span,
                    })),
                },
                span: open_span.to(end_span),
            });
        }

        // `bir masaüstü uygulaması oluştur:` / `bir mobil uygulama oluştur:`
        if slice.len() == 4
            && is_kw(&slice[0], "bir")
            && (is_kw(&slice[1], "masaüstü") || is_kw(&slice[1], "mobil"))
            && (is_kw(&slice[2], "uygulaması") || is_kw(&slice[2], "uygulama"))
            && is_kw(&slice[3], "oluştur")
        {
            self.pos = term + 1;
            let body = self.block();
            let end_span = self.expect_tamamdir(open_span);
            return Some(Stmt {
                kind: StmtKind::GuiApp { name: None, body },
                span: open_span.to(end_span),
            });
        }

        // `"Kaydet" düğmesine tıklandığında:`
        if slice.len() >= 3
            && is_kw(&slice[slice.len() - 2], "düğmesine")
            && is_kw(&slice[slice.len() - 1], "tıklandığında")
        {
            let button = match parse_value(&slice[..slice.len() - 2], slice[slice.len() - 2].span) {
                Ok(v) => v,
                Err(d) => {
                    self.diags.push(d);
                    self.pos = term + 1;
                    self.skip_block_body();
                    return None;
                }
            };
            self.pos = term + 1;
            let body = self.block();
            let end_span = self.expect_tamamdir(open_span);
            return Some(Stmt {
                kind: StmtKind::GuiOnClick { button, body },
                span: open_span.to(end_span),
            });
        }

        // `uygulama açıldığında:` / `uygulama arka plana geçtiğinde:` / `uygulama tekrar açıldığında:` / `uygulama kapatıldığında:`
        if slice.len() >= 2 && is_kw(&slice[0], "uygulama") {
            let kind = if slice.len() == 2 && is_kw(&slice[1], "açıldığında") {
                Some(GuiLifecycleKind::OnOpen)
            } else if slice.len() == 4
                && is_kw(&slice[1], "arka")
                && is_kw(&slice[2], "plana")
                && is_kw(&slice[3], "geçtiğinde")
            {
                Some(GuiLifecycleKind::OnBackground)
            } else if slice.len() == 3
                && is_kw(&slice[1], "tekrar")
                && is_kw(&slice[2], "açıldığında")
            {
                Some(GuiLifecycleKind::OnResume)
            } else if slice.len() == 2 && is_kw(&slice[1], "kapatıldığında") {
                Some(GuiLifecycleKind::OnClose)
            } else {
                None
            };
            if let Some(k) = kind {
                self.pos = term + 1;
                let body = self.block();
                let end_span = self.expect_tamamdir(open_span);
                return Some(Stmt {
                    kind: StmtKind::GuiLifecycle { kind: k, body },
                    span: open_span.to(end_span),
                });
            }
        }

        // `"/yol" adresine GET isteği geldiğinde:`
        if slice.len() == 5
            && is_kw(&slice[1], "adresine")
            && is_kw(&slice[3], "isteği")
            && is_kw(&slice[4], "geldiğinde")
            && let TokKind::Str(path) = &slice[0].kind
            && let TokKind::Word(m) = &slice[2].kind
        {
            let method = m.to_ascii_uppercase();
            let path = path.clone();
            self.pos = term + 1;
            let body = self.block();
            let end_span = self.expect_tamamdir(open_span);
            return Some(Stmt {
                kind: StmtKind::HttpRoute { method, path, body },
                span: open_span.to(end_span),
            });
        }

        // `şunu dene:`
        if slice.len() == 2 && is_kw(&slice[0], "şunu") && is_kw(&slice[1], "dene") {
            self.pos = term + 1;
            let try_body = self.block();
            let err_var = self.parse_catch_header(open_span)?;
            let catch_body = self.block();
            let end_span = self.expect_tamamdir(open_span);
            return Some(Stmt {
                kind: StmtKind::Try {
                    try_body,
                    err_var,
                    catch_body,
                },
                span: open_span.to(end_span),
            });
        }

        // `[sabit|değişken] AD [,] [artık] bir iş olarak [PARAM] alıp: ... tamamdır.`
        if slice.len() >= 6
            && is_kw(&slice[slice.len() - 1], "alıp")
            && let Some(bir_pos) = slice.iter().position(|t| is_kw(t, "bir"))
            && bir_pos + 2 < slice.len()
            && is_kw(&slice[bir_pos + 1], "iş")
            && is_kw(&slice[bir_pos + 2], "olarak")
        {
            match parse_closure_colon_header(slice, open_span) {
                Ok((var_name, is_const, is_update, params)) => {
                    self.pos = term + 1;
                    let body = self.block();
                    let end_span = self.expect_tamamdir(open_span);
                    let closure_expr = Expr {
                        kind: ExprKind::Closure {
                            params,
                            body: ClosureBody::Block(body),
                        },
                        span: open_span.to(end_span),
                    };
                    let kind = if is_update {
                        StmtKind::Update {
                            name: var_name,
                            value: closure_expr,
                        }
                    } else {
                        StmtKind::Define {
                            name: var_name,
                            value: closure_expr,
                            is_const,
                        }
                    };
                    return Some(Stmt {
                        kind,
                        span: open_span.to(end_span),
                    });
                }
                Err(d) => {
                    self.diags.push(d);
                    self.pos = term + 1;
                    self.skip_block_body();
                    return None;
                }
            }
        }

        // `İFADE eşle:`
        if slice.len() >= 2 && is_kw(&slice[slice.len() - 1], "eşle") {
            let scrutinee = match parse_value(&slice[..slice.len() - 1], open_span) {
                Ok(v) => v,
                Err(d) => {
                    self.diags.push(d);
                    self.pos = term + 1;
                    self.skip_block_body();
                    return None;
                }
            };
            self.pos = term + 1;
            let arms = self.parse_match_arms(open_span);
            let end_span = self.expect_tamamdir(open_span);
            return Some(Stmt {
                kind: StmtKind::Match { scrutinee, arms },
                span: open_span.to(end_span),
            });
        }

        // `durum AD[T, H] [tanımla]: ... tamamdır.`
        if slice.len() >= 2 && is_kw(&slice[0], "durum") {
            let name_slice = if slice.len() >= 3 && is_kw(&slice[slice.len() - 1], "tanımla") {
                &slice[1..slice.len() - 1]
            } else {
                &slice[1..]
            };
            let (name, type_params) = match parse_ident_with_type_params(name_slice, open_span) {
                Ok(v) => v,
                Err(d) => {
                    self.diags.push(d);
                    self.pos = term + 1;
                    self.skip_block_body();
                    return None;
                }
            };
            self.pos = term + 1;
            let variants = self.parse_enum_def_variants(open_span);
            let end_span = self.expect_tamamdir(open_span);
            return Some(Stmt {
                kind: StmtKind::EnumDef {
                    name,
                    type_params,
                    variants,
                },
                span: open_span.to(end_span),
            });
        }

        // `AD[,] [MODÜL kütüphanesindeki] DURUM'un VARYANT durumunu oluştur:`
        if let Some((var, module, enum_type, variant)) = self.try_parse_enum_create_header(slice) {
            self.pos = term + 1;
            let fields = self.parse_record_fields_block(open_span);
            let end_span = self.expect_tamamdir(open_span);
            return Some(Stmt {
                kind: StmtKind::EnumCreate {
                    var,
                    module,
                    enum_type,
                    variant,
                    fields,
                },
                span: open_span.to(end_span),
            });
        }

        // `AD[T, H] diye bir tür tanımla:`
        if slice.len() >= 5
            && is_kw(&slice[slice.len() - 4], "diye")
            && is_kw(&slice[slice.len() - 3], "bir")
            && is_kw(&slice[slice.len() - 2], "tür")
            && is_kw(&slice[slice.len() - 1], "tanımla")
        {
            let (name, type_params) =
                match parse_ident_with_type_params(&slice[..slice.len() - 4], open_span) {
                    Ok(v) => v,
                    Err(d) => {
                        self.diags.push(d);
                        self.pos = term + 1;
                        self.skip_block_body();
                        return None;
                    }
                };
            self.pos = term + 1;
            let fields = self.parse_record_def_fields(open_span);
            let end_span = self.expect_tamamdir(open_span);
            return Some(Stmt {
                kind: StmtKind::RecordDef {
                    name,
                    type_params,
                    fields,
                },
                span: open_span.to(end_span),
            });
        }

        // `AD diye [bir | MODÜL kütüphanesindeki] TÜR[args] oluştur:`
        if slice.len() >= 5
            && is_kw(&slice[1], "diye")
            && is_kw(&slice[slice.len() - 1], "oluştur")
            && (is_kw(&slice[2], "bir")
                || (slice.len() >= 6 && is_kw(&slice[3], "kütüphanesindeki")))
            && !is_kw(&slice[slice.len() - 2], "iş")
            && !is_kw(&slice[slice.len() - 2], "durumunu")
            && !is_kw(&slice[slice.len() - 2], "durumu")
        {
            let var = match parse_ident(&slice[0]) {
                Ok(id) => id,
                Err(d) => {
                    self.diags.push(d);
                    self.pos = term + 1;
                    self.skip_block_body();
                    return None;
                }
            };
            let (module, record_type, type_args) = if is_kw(&slice[2], "bir") {
                match parse_type_name_and_args(&slice[3..slice.len() - 1], open_span) {
                    Ok((rt, ta)) => (None, rt, ta),
                    Err(d) => {
                        self.diags.push(d);
                        self.pos = term + 1;
                        self.skip_block_body();
                        return None;
                    }
                }
            } else if slice.len() >= 6 && is_kw(&slice[3], "kütüphanesindeki") {
                match (
                    parse_ident(&slice[2]),
                    parse_type_name_and_args(&slice[4..slice.len() - 1], open_span),
                ) {
                    (Ok(m), Ok((rt, ta))) => (Some(m), rt, ta),
                    (Err(d), _) | (_, Err(d)) => {
                        self.diags.push(d);
                        self.pos = term + 1;
                        self.skip_block_body();
                        return None;
                    }
                }
            } else {
                self.diags.push(perr(
                    "K0298",
                    open_span,
                    "Kayıt oluşturma başlığını anlayamadım. Örneğin `kadir diye bir kişi oluştur:` yaz.",
                ));
                self.pos = term + 1;
                self.skip_block_body();
                return None;
            };
            self.pos = term + 1;
            let fields = self.parse_record_fields_block(open_span);
            let end_span = self.expect_tamamdir(open_span);
            return Some(Stmt {
                kind: StmtKind::RecordCreate {
                    var,
                    module,
                    record_type,
                    type_args,
                    fields,
                },
                span: open_span.to(end_span),
            });
        }

        // `AD[T, H] diye bir iş oluştur:`
        if slice.len() >= 5
            && is_kw(&slice[slice.len() - 4], "diye")
            && is_kw(&slice[slice.len() - 3], "bir")
            && is_kw(&slice[slice.len() - 2], "iş")
            && is_kw(&slice[slice.len() - 1], "oluştur")
        {
            let (name, type_params) =
                match parse_ident_with_type_params(&slice[..slice.len() - 4], open_span) {
                    Ok(v) => v,
                    Err(d) => {
                        self.diags.push(d);
                        self.pos = term + 1;
                        self.skip_block_body();
                        return None;
                    }
                };
            self.pos = term + 1;
            let params = self.try_parse_params();
            let body = self.block();
            let end_span = self.expect_tamamdir(open_span);
            return Some(Stmt {
                kind: StmtKind::FuncDef {
                    name,
                    type_params,
                    params,
                    body,
                },
                span: open_span.to(end_span),
            });
        }

        // Tanınmayan blok açılışı
        self.diags.push(perr(
            "K0203",
            open_span,
            "Bu bölümü nasıl başlatacağını anlayamadım. Tanıdığım bölüm başlıkları: `…mü? öyleyse:`, `… kere şunu yap:` ve `… olduğu sürece şunu yap:`.",
        ));
        self.pos = term + 1;
        self.skip_block_body();
        None
    }

    fn parse_catch_header(&mut self, open_span: Span) -> Option<Ident> {
        let Some(term) = self.find_terminator(self.pos) else {
            self.diags.push(perr(
                "K0265",
                open_span,
                "`şunu dene:` bloğunun ardından `bir hata çıkarsa, hatayı sorun olarak aklında tut:` yazmalısın.",
            ));
            return None;
        };
        if !matches!(self.toks[term].kind, TokKind::Colon) {
            self.diags.push(perr(
                "K0265",
                self.toks[term].span,
                "`bir hata çıkarsa, hatayı sorun olarak aklında tut:` satırı `:` ile bitmelidir.",
            ));
            self.pos = term + 1;
            return None;
        }
        let slice = &self.toks[self.pos..term];
        self.pos = term + 1;
        // `bir hata çıkarsa [,] hatayı AD olarak aklında tut`
        if slice.len() < 8
            || !is_kw(&slice[0], "bir")
            || !is_kw(&slice[1], "hata")
            || !is_kw(&slice[2], "çıkarsa")
        {
            self.diags.push(perr(
                "K0265",
                open_span,
                "`şunu dene:` bloğunun ardından `bir hata çıkarsa, hatayı sorun olarak aklında tut:` yazmalısın.",
            ));
            return None;
        }
        let mut idx = 3;
        if idx < slice.len() && matches!(slice[idx].kind, TokKind::Comma) {
            idx += 1;
        }
        let rest = &slice[idx..];
        if rest.len() != 5
            || !is_kw(&rest[0], "hatayı")
            || !is_kw(&rest[2], "olarak")
            || !is_kw(&rest[3], "aklında")
            || !is_kw(&rest[4], "tut")
        {
            self.diags.push(perr(
                "K0265",
                slice[0].span,
                "Hata yakalama başlığını anlayamadım. `bir hata çıkarsa, hatayı sorun olarak aklında tut:` yaz.",
            ));
            return None;
        }
        match parse_ident(&rest[1]) {
            Ok(id) => Some(id),
            Err(d) => {
                self.diags.push(d);
                None
            }
        }
    }

    /// İş gövdesinin başında `... al.` parametre bildirimi varsa okur.
    fn try_parse_params(&mut self) -> Vec<FuncParam> {
        let Some(term) = self.find_terminator(self.pos) else {
            return Vec::new();
        };
        if !matches!(self.toks[term].kind, TokKind::Dot) || term <= self.pos {
            return Vec::new();
        }
        let last_tok = &self.toks[term - 1];
        if !is_kw(last_tok, "al") {
            return Vec::new();
        }
        let slice = &self.toks[self.pos..term];
        self.pos = term + 1;
        if slice.len() < 3 {
            self.diags.push(perr(
                "K0260",
                slice[0].span,
                "Parametre bildirimi eksik. Örneğin `birinci ve ikinci sayıları al.` veya `x sayıyı al.` yaz.",
            ));
            return Vec::new();
        }
        let body_toks = &slice[..slice.len() - 1];
        // Parantez/köşeli parantez derinliği 0'daki `ve` veya `,` ile böl
        let mut chunks: Vec<&[Token]> = Vec::new();
        let mut depth = 0i32;
        let mut start = 0usize;
        for (i, tok) in body_toks.iter().enumerate() {
            match tok.kind {
                TokKind::LParen | TokKind::LBracket => depth += 1,
                TokKind::RParen | TokKind::RBracket => depth = (depth - 1).max(0),
                _ if depth == 0 && (is_kw(tok, "ve") || matches!(tok.kind, TokKind::Comma)) => {
                    chunks.push(&body_toks[start..i]);
                    start = i + 1;
                }
                _ => {}
            }
        }
        chunks.push(&body_toks[start..]);

        // Türlü parametre biçimi mi? (ör. `x T değeri`, `girdi T listesi`, `f (T -> U) değeri`)
        let is_typed = chunks.len() > 1 && chunks.iter().all(|c| c.len() >= 2)
            || (chunks.len() == 1 && chunks[0].len() >= 3);
        let hint_k = key_of(&slice[slice.len() - 2]).unwrap_or_default();
        let is_hint_tok = matches!(
            hint_k.as_str(),
            "sayıyı"
                | "değeri"
                | "metni"
                | "listeyi"
                | "sözlüğü"
                | "öğeyi"
                | "işini"
                | "sayıları"
                | "değerleri"
                | "metinleri"
                | "listeleri"
                | "sözlükleri"
                | "öğeleri"
                | "işleri"
        );
        // Eğer eski türsüz kalıp ise (`a ve b sayıları al.` veya `x sayıyı al.`) eski yolu kullan
        let looks_untyped = is_hint_tok
            && chunks.last().is_some_and(|c| c.len() == 2)
            && chunks[..chunks.len() - 1].iter().all(|c| c.len() == 1);

        if is_typed && !looks_untyped {
            let mut params = Vec::new();
            for ch in chunks {
                if ch.len() < 2 {
                    self.diags.push(perr(
                        "K0260",
                        ch.first().map(|t| t.span).unwrap_or(slice[0].span),
                        "Türlü parametrede ad ve tür belirtmelisin (ör. `x T değeri al.`).",
                    ));
                    continue;
                }
                let Ok(name) = parse_ident(&ch[0]) else {
                    if let Err(d) = parse_ident(&ch[0]) {
                        self.diags.push(d);
                    }
                    continue;
                };
                if params.iter().any(|p: &FuncParam| p.name.key == name.key) {
                    self.diags.push(perr(
                        "K0261",
                        name.span,
                        format!("`{}` parametresi birden fazla kez yazılmış.", name.text),
                    ));
                    continue;
                }
                let last_ch_k = key_of(&ch[ch.len() - 1]).unwrap_or_default();
                let type_slice = if ch.len() >= 3
                    && matches!(
                        last_ch_k.as_str(),
                        "değeri" | "sayıyı" | "metni" | "işini" | "öğeyi"
                    ) {
                    &ch[1..ch.len() - 1]
                } else {
                    &ch[1..]
                };
                let sp = type_slice
                    .first()
                    .and_then(|f| type_slice.last().map(|l| f.span.to(l.span)))
                    .unwrap_or(name.span);
                match parse_type_expr(type_slice, sp) {
                    Ok(ty) => params.push(FuncParam { name, ty: Some(ty) }),
                    Err(d) => self.diags.push(d),
                }
            }
            return params;
        }

        let hint_tok = &slice[slice.len() - 2];
        let is_singular = matches!(
            hint_k.as_str(),
            "sayıyı" | "değeri" | "metni" | "listeyi" | "sözlüğü" | "öğeyi"
        );
        let is_plural = matches!(
            hint_k.as_str(),
            "sayıları" | "değerleri" | "metinleri" | "listeleri" | "sözlükleri" | "öğeleri"
        );
        if !is_singular && !is_plural {
            self.diags.push(perr(
                "K0260",
                hint_tok.span,
                "Parametre listesinin sonunda `sayıyı`/`sayıları`, `değeri`/`değerleri` gibi bir sözcük olmalı.",
            ));
            return Vec::new();
        }
        let mut params = Vec::new();
        let param_toks = &slice[..slice.len() - 2];
        let mut expect_name = true;
        for t in param_toks {
            if expect_name {
                match parse_ident(t) {
                    Ok(id) => {
                        if params.iter().any(|p: &FuncParam| p.name.key == id.key) {
                            self.diags.push(perr(
                                "K0261",
                                id.span,
                                format!("`{}` parametresi birden fazla kez yazılmış.", id.text),
                            ));
                        } else {
                            params.push(FuncParam { name: id, ty: None });
                        }
                    }
                    Err(d) => self.diags.push(d),
                }
                expect_name = false;
            } else if is_kw(t, "ve") || matches!(t.kind, TokKind::Comma) {
                expect_name = true;
            } else {
                self.diags.push(perr(
                    "K0260",
                    t.span,
                    "Parametre adları `ve` veya `,` ile ayrılmalıdır.",
                ));
                break;
            }
        }
        if expect_name {
            self.diags.push(perr(
                "K0260",
                hint_tok.span,
                "Parametre adından sonra fazladan `ve` ya da `,` kalmış.",
            ));
        }
        if params.len() == 1 && is_plural {
            self.diags.push(perr(
                "K0260",
                hint_tok.span,
                format!("Tek parametre için `{hint_k}` yerine tekil biçimi (ör. `sayıyı`) kullanmalısın."),
            ));
        } else if params.len() > 1 && is_singular {
            self.diags.push(perr(
                "K0260",
                hint_tok.span,
                format!("Birden fazla parametre için `{hint_k}` yerine çoğul biçimi (ör. `sayıları`) kullanmalısın."),
            ));
        }
        params
    }

    fn expect_tamamdir(&mut self, open_span: Span) -> Span {
        let mut end_span = self.toks[self.pos.saturating_sub(1)].span;
        if is_kw(self.peek(), "tamamdır") {
            end_span = self.peek().span;
            self.pos += 1;
            if matches!(self.peek().kind, TokKind::Dot) {
                end_span = self.peek().span;
                self.pos += 1;
            } else {
                let s = self.peek().span;
                self.diags.push(perr(
                    "K0215",
                    s,
                    "`tamamdır` kelimesinden sonra nokta (`.`) koymalısın: `tamamdır.`",
                ));
            }
        } else {
            self.diags.push(perr(
                "K0216",
                open_span,
                "Bu işlemin nerede biteceğini anlayamadım. Açtığın bölümü `tamamdır.` ile kapatmalısın.",
            ));
        }
        end_span
    }

    fn simple_statement(&mut self, term: usize) -> PResult<Stmt> {
        let first = self.pos;
        let last = term - 1; // son sözcük
        let span = self.toks[first].span.to(self.toks[term].span);
        if term == first {
            unreachable!("boş cümle önceden elendi");
        }
        let last_tok = &self.toks[last];
        if is_kw(last_tok, "oluştur")
            && let Some((var, module, enum_type, variant)) =
                self.try_parse_enum_create_header(&self.toks[first..term])
        {
            return Ok(Stmt {
                kind: StmtKind::EnumCreate {
                    var,
                    module,
                    enum_type,
                    variant,
                    fields: Vec::new(),
                },
                span,
            });
        }
        if is_kw(last_tok, "de") {
            let body = &self.toks[first..last];
            if body.is_empty() {
                return Err(perr(
                    "K0204",
                    span,
                    "`de` dedin ama neyi söyleyeceğimi belirtmedin. Örneğin `\"Merhaba\" de.` yaz.",
                ));
            }
            let value = parse_value(body, last_tok.span)?;
            return Ok(Stmt {
                kind: StmtKind::Say(value),
                span,
            });
        }
        if is_kw(last_tok, "olsun") && last >= first + 3 && is_kw(&self.toks[first], "pencerenin") {
            if is_kw(&self.toks[first + 1], "başlığı") {
                let title = parse_value(&self.toks[first + 2..last], last_tok.span)?;
                return Ok(Stmt {
                    kind: StmtKind::GameWindowProp {
                        title: Some(title),
                        width: None,
                        height: None,
                    },
                    span,
                });
            }
            if is_kw(&self.toks[first + 1], "genişliği") {
                let w = parse_value(&self.toks[first + 2..last], last_tok.span)?;
                return Ok(Stmt {
                    kind: StmtKind::GameWindowProp {
                        title: None,
                        width: Some(w),
                        height: None,
                    },
                    span,
                });
            }
            if is_kw(&self.toks[first + 1], "yüksekliği") {
                let h = parse_value(&self.toks[first + 2..last], last_tok.span)?;
                return Ok(Stmt {
                    kind: StmtKind::GameWindowProp {
                        title: None,
                        width: None,
                        height: Some(h),
                    },
                    span,
                });
            }
        }
        if is_kw(last_tok, "başlat") && last == first + 1 && is_kw(&self.toks[first], "oyunu") {
            return Ok(Stmt {
                kind: StmtKind::GameStart,
                span,
            });
        }
        if is_kw(last_tok, "durdur") && last == first + 1 && is_kw(&self.toks[first], "oyunu") {
            return Ok(Stmt {
                kind: StmtKind::GameStop,
                span,
            });
        }
        if is_kw(last_tok, "temizle")
            && last >= first + 3
            && is_kw(&self.toks[first], "ekranı")
            && is_kw(&self.toks[last - 1], "renkle")
        {
            let c_toks = &self.toks[first + 1..last - 1];
            let color = if c_toks.iter().all(|t| matches!(t.kind, TokKind::Word(_))) {
                let s = c_toks
                    .iter()
                    .filter_map(|t| match &t.kind {
                        TokKind::Word(w) => Some(w.as_str()),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
                    .join(" ");
                Expr {
                    kind: ExprKind::Str(s),
                    span: c_toks[0].span,
                }
            } else {
                parse_value(c_toks, self.toks[last - 1].span)?
            };
            return Ok(Stmt {
                kind: StmtKind::GameClear(color),
                span,
            });
        }
        if is_kw(last_tok, "çiz") {
            if last == first + 1
                && let Some(name) = entity_base_name(&self.toks[first])
            {
                return Ok(Stmt {
                    kind: StmtKind::GameDrawEntity(name),
                    span,
                });
            }
            if last >= first + 3
                && is_kw(&self.toks[last - 2], "yazısını")
                && is_kw(&self.toks[last - 1], "ekrana")
            {
                let text = parse_value(&self.toks[first..last - 2], self.toks[last - 2].span)?;
                return Ok(Stmt {
                    kind: StmtKind::GameDrawText {
                        text,
                        x: None,
                        y: None,
                    },
                    span,
                });
            }
        }
        if is_kw(last_tok, "ettir")
            && last >= first + 6
            && is_kw(&self.toks[last - 1], "hareket")
            && is_kw(&self.toks[last - 2], "kadar")
            && is_kw(&self.toks[first + 2], "doğru")
            && let Some(name) = entity_base_name(&self.toks[first])
        {
            let dir = if is_kw(&self.toks[first + 1], "sağa") {
                GameDir::Right
            } else if is_kw(&self.toks[first + 1], "sola") {
                GameDir::Left
            } else if is_kw(&self.toks[first + 1], "yukarı") {
                GameDir::Up
            } else if is_kw(&self.toks[first + 1], "aşağı") {
                GameDir::Down
            } else {
                return Err(perr(
                    "K0298",
                    self.toks[first + 1].span,
                    "Yön olarak `sağa`, `sola`, `yukarı` veya `aşağı` yaz.",
                ));
            };
            let amount = parse_value(&self.toks[first + 3..last - 2], self.toks[last - 2].span)?;
            return Ok(Stmt {
                kind: StmtKind::GameMoveEntity { name, dir, amount },
                span,
            });
        }
        if is_kw(last_tok, "çal") && last >= first + 2 && is_kw(&self.toks[last - 1], "sesini") {
            let sound = parse_value(&self.toks[first..last - 1], self.toks[last - 1].span)?;
            return Ok(Stmt {
                kind: StmtKind::GamePlaySound(sound),
                span,
            });
        }
        if is_kw(last_tok, "olsun") && last >= first + 2 {
            if is_kw(&self.toks[first], "başlığı") {
                let title = parse_value(&self.toks[first + 1..last], last_tok.span)?;
                return Ok(Stmt {
                    kind: StmtKind::GuiWindowProp {
                        title: Some(title),
                        width: None,
                        height: None,
                    },
                    span,
                });
            }
            if is_kw(&self.toks[first], "genişliği") {
                let w = parse_value(&self.toks[first + 1..last], last_tok.span)?;
                return Ok(Stmt {
                    kind: StmtKind::GuiWindowProp {
                        title: None,
                        width: Some(w),
                        height: None,
                    },
                    span,
                });
            }
            if is_kw(&self.toks[first], "yüksekliği") {
                let h = parse_value(&self.toks[first + 1..last], last_tok.span)?;
                return Ok(Stmt {
                    kind: StmtKind::GuiWindowProp {
                        title: None,
                        width: None,
                        height: Some(h),
                    },
                    span,
                });
            }
            if self.toks[first..=last]
                .iter()
                .any(|t| is_kw(t, "oluştur") || is_kw(t, "ipucu"))
                && self.toks[first..=last].iter().any(|t| is_kw(t, "metin"))
            {
                return self.gui_text_input_statement(first, last, span);
            }
        }
        if is_kw(last_tok, "olsun") {
            return self.olsun_statement(first, last, span);
        }
        if is_kw(last_tok, "ekle") && last >= first + 2 {
            if is_kw(&self.toks[last - 1], "yazısı") {
                let text = parse_value(&self.toks[first..last - 1], self.toks[last - 1].span)?;
                return Ok(Stmt {
                    kind: StmtKind::GuiAddWidget {
                        kind: GuiWidgetKind::Label,
                        text,
                        hint: None,
                    },
                    span,
                });
            }
            if is_kw(&self.toks[last - 1], "düğmesi") {
                let text = parse_value(&self.toks[first..last - 1], self.toks[last - 1].span)?;
                return Ok(Stmt {
                    kind: StmtKind::GuiAddWidget {
                        kind: GuiWidgetKind::Button,
                        text,
                        hint: None,
                    },
                    span,
                });
            }
            if last >= first + 3
                && is_kw(&self.toks[last - 2], "onay")
                && is_kw(&self.toks[last - 1], "kutusu")
            {
                let text = parse_value(&self.toks[first..last - 2], self.toks[last - 2].span)?;
                return Ok(Stmt {
                    kind: StmtKind::GuiAddWidget {
                        kind: GuiWidgetKind::Checkbox,
                        text,
                        hint: None,
                    },
                    span,
                });
            }
        }
        if is_kw(last_tok, "ekle") {
            let target = parse_word_ref(&self.toks[first])?;
            let body = &self.toks[first + 1..last];
            if body.len() >= 3
                && is_kw(&body[body.len() - 2], "dosyasının")
                && is_kw(&body[body.len() - 1], "sonuna")
            {
                let path = parse_value(&body[..body.len() - 2], body[body.len() - 2].span)?;
                return Ok(Stmt {
                    kind: StmtKind::FileWrite {
                        content: target,
                        path,
                        append: true,
                    },
                    span,
                });
            }
            if body.len() >= 2 && is_kw(&body[body.len() - 1], "dosyasına") {
                let path = parse_value(&body[..body.len() - 1], body[body.len() - 1].span)?;
                return Ok(Stmt {
                    kind: StmtKind::FileWrite {
                        content: target,
                        path,
                        append: true,
                    },
                    span,
                });
            }
            if body.is_empty() {
                return Err(perr(
                    "K0247",
                    span,
                    "Listeye ne ekleyeceğini belirtmedin. Örneğin `meyvelere \"elma\" ekle.` yaz.",
                ));
            }
            let item = parse_value(body, last_tok.span)?;
            return Ok(Stmt {
                kind: StmtKind::ListPush { target, item },
                span,
            });
        }
        if is_kw(last_tok, "yaz") {
            let content = parse_word_ref(&self.toks[first])?;
            let body = &self.toks[first + 1..last];
            if body.len() >= 2
                && (is_kw(&body[body.len() - 1], "dosyasına")
                    || is_kw(&body[body.len() - 1], "dosyaya"))
            {
                let path = parse_value(&body[..body.len() - 1], body[body.len() - 1].span)?;
                return Ok(Stmt {
                    kind: StmtKind::FileWrite {
                        content,
                        path,
                        append: false,
                    },
                    span,
                });
            }
            return Err(perr(
                "K0271",
                span,
                "Dosyaya yazma biçimini anlayamadım. Örneğin `notları \"sonuç.txt\" dosyasına yaz.` yaz.",
            ));
        }
        if is_kw(last_tok, "sil") {
            let body = &self.toks[first..last];
            if body.len() >= 2
                && (is_kw(&body[body.len() - 1], "dosyasını")
                    || is_kw(&body[body.len() - 1], "dosyayı"))
            {
                let path = parse_value(&body[..body.len() - 1], body[body.len() - 1].span)?;
                return Ok(Stmt {
                    kind: StmtKind::PathDelete {
                        path,
                        is_dir: false,
                    },
                    span,
                });
            }
            if body.len() >= 2
                && (is_kw(&body[body.len() - 1], "klasörünü")
                    || is_kw(&body[body.len() - 1], "klasörü"))
            {
                let path = parse_value(&body[..body.len() - 1], body[body.len() - 1].span)?;
                return Ok(Stmt {
                    kind: StmtKind::PathDelete { path, is_dir: true },
                    span,
                });
            }
            return Err(perr(
                "K0272",
                span,
                "Silme biçimini anlayamadım. Örneğin `\"eski.txt\" dosyasını sil.` veya `\"yedek\" klasörünü sil.` yaz.",
            ));
        }
        if is_kw(last_tok, "kopyala") {
            return self.file_copy_statement(first, last, span);
        }
        if is_kw(last_tok, "oluştur") {
            let body = &self.toks[first..last];
            if body.len() == 2 && is_kw(&body[0], "web") && is_kw(&body[1], "sunucusu") {
                return Ok(Stmt {
                    kind: StmtKind::HttpServerNew,
                    span,
                });
            }
            if body.len() >= 2
                && (is_kw(&body[body.len() - 1], "klasörünü")
                    || is_kw(&body[body.len() - 1], "klasörü"))
            {
                let path = parse_value(&body[..body.len() - 1], body[body.len() - 1].span)?;
                return Ok(Stmt {
                    kind: StmtKind::DirCreate { path },
                    span,
                });
            }
            return Err(perr(
                "K0273",
                span,
                "Klasör oluşturma biçimini anlayamadım. Örneğin `\"yedek\" klasörünü oluştur.` yaz.",
            ));
        }
        if is_kw(last_tok, "çıkar") {
            let target = parse_word_ref(&self.toks[first])?;
            let body = &self.toks[first + 1..last];
            if body.is_empty() {
                return Err(perr(
                    "K0248",
                    span,
                    "Listeden ne çıkaracağını belirtmedin. Örneğin `meyvelerden \"elma\" çıkar.` yaz.",
                ));
            }
            if is_kw(&body[body.len() - 1], "elemanını") {
                let idx_toks = &body[..body.len() - 1];
                if idx_toks.is_empty() {
                    return Err(perr(
                        "K0248",
                        span,
                        "Kaçıncı elemanı çıkaracağını belirtmedin. Örneğin `meyvelerin 2'nci elemanını çıkar.` yaz.",
                    ));
                }
                let index = parse_ordinal_or_expr(idx_toks, body[body.len() - 1].span)?;
                return Ok(Stmt {
                    kind: StmtKind::ListRemoveAt { target, index },
                    span,
                });
            }
            let item = parse_value(body, last_tok.span)?;
            return Ok(Stmt {
                kind: StmtKind::ListRemoveVal { target, item },
                span,
            });
        }
        if is_kw(last_tok, "sırala") {
            let target = parse_word_ref(&self.toks[first])?;
            let mid = &self.toks[first + 1..last];
            let descending = if mid.is_empty() {
                false
            } else if mid.len() == 2 && is_kw(&mid[0], "büyükten") && is_kw(&mid[1], "küçüğe")
            {
                true
            } else {
                return Err(perr(
                    "K0249",
                    span,
                    "Sıralama biçimini anlayamadım. `meyveleri sırala.` veya `meyveleri büyükten küçüğe sırala.` yaz.",
                ));
            };
            return Ok(Stmt {
                kind: StmtKind::ListSort { target, descending },
                span,
            });
        }
        if is_kw(last_tok, "boşalt") {
            if last != first + 1 {
                return Err(perr(
                    "K0250",
                    span,
                    "`boşalt` cümlesi yalnızca liste adını alır. Örneğin `meyveleri boşalt.` yaz.",
                ));
            }
            let target = parse_word_ref(&self.toks[first])?;
            return Ok(Stmt {
                kind: StmtKind::ListClear { target },
                span,
            });
        }
        if is_kw(last_tok, "çevir") {
            let slice = &self.toks[first..last];
            // `AD [metnini] büyük harfe çevir.` / `AD [metnini] küçük harfe çevir.`
            if slice.len() >= 3
                && is_kw(&slice[slice.len() - 1], "harfe")
                && (is_kw(&slice[slice.len() - 2], "büyük")
                    || is_kw(&slice[slice.len() - 2], "küçük"))
            {
                let kind = if is_kw(&slice[slice.len() - 2], "büyük") {
                    TextTransformKind::Upper
                } else {
                    TextTransformKind::Lower
                };
                let pre = &slice[..slice.len() - 2];
                if pre.len() == 1 || (pre.len() == 2 && is_kw(&pre[1], "metnini")) {
                    let target = parse_word_ref(&pre[0])?;
                    return Ok(Stmt {
                        kind: StmtKind::TextTransform { target, kind },
                        span,
                    });
                }
            }
            return Err(perr(
                "K0277",
                span,
                "Harf dönüştürme biçimini anlayamadım. Örneğin `isim metnini büyük harfe çevir.` yaz.",
            ));
        }
        if is_kw(last_tok, "temizle") {
            let slice = &self.toks[first..last];
            // `AD [metninin] boşluklarını temizle.`
            if slice.len() >= 2 && is_kw(&slice[slice.len() - 1], "boşluklarını") {
                let pre = &slice[..slice.len() - 1];
                if pre.len() == 1 || (pre.len() == 2 && is_kw(&pre[1], "metninin")) {
                    let target = parse_word_ref(&pre[0])?;
                    return Ok(Stmt {
                        kind: StmtKind::TextTransform {
                            target,
                            kind: TextTransformKind::Trim,
                        },
                        span,
                    });
                }
            }
            return Err(perr(
                "K0278",
                span,
                "Boşluk temizleme biçimini anlayamadım. Örneğin `isim metninin boşluklarını temizle.` yaz.",
            ));
        }
        if is_kw(last_tok, "koy") {
            // `AD içindeki ESKİ yerine YENİ koy.`
            let slice = &self.toks[first..last];
            if slice.len() >= 5
                && is_kw(&slice[1], "içindeki")
                && let Some(yerine_pos) = slice[2..].iter().position(|t| is_kw(t, "yerine"))
            {
                let abs_yerine = 2 + yerine_pos;
                if abs_yerine > 2 && abs_yerine + 1 < slice.len() {
                    let target = parse_word_ref(&slice[0])?;
                    let old = parse_value(&slice[2..abs_yerine], slice[abs_yerine].span)?;
                    let new = parse_value(&slice[abs_yerine + 1..], last_tok.span)?;
                    return Ok(Stmt {
                        kind: StmtKind::TextReplace { target, old, new },
                        span,
                    });
                }
            }
            return Err(perr(
                "K0279",
                span,
                "Metin değiştirme biçimini anlayamadım. Örneğin `metin içindeki \"eski\" yerine \"yeni\" koy.` yaz.",
            ));
        }
        if is_kw(last_tok, "göster") {
            if last == first + 1 && is_kw(&self.toks[first], "pencereyi") {
                return Ok(Stmt {
                    kind: StmtKind::GuiRun,
                    span,
                });
            }
            if last >= first + 2 && is_kw(&self.toks[last - 1], "mesajını") {
                let msg = parse_value(&self.toks[first..last - 1], self.toks[last - 1].span)?;
                return Ok(Stmt {
                    kind: StmtKind::GuiMessage(msg),
                    span,
                });
            }
        }
        if is_kw(last_tok, "başlat") && last == first + 1 && is_kw(&self.toks[first], "uygulamayı")
        {
            return Ok(Stmt {
                kind: StmtKind::GuiRun,
                span,
            });
        }
        if is_kw(last_tok, "yap")
            && last >= first + 3
            && is_kw(&self.toks[first], "uygulamanın")
            && is_kw(&self.toks[first + 1], "adını")
        {
            let title = parse_value(&self.toks[first + 2..last], last_tok.span)?;
            return Ok(Stmt {
                kind: StmtKind::GuiWindowProp {
                    title: Some(title),
                    width: None,
                    height: None,
                },
                span,
            });
        }
        if is_kw(last_tok, "olsun") && last >= first + 3 && is_kw(&self.toks[first], "pencerenin") {
            if is_kw(&self.toks[first + 1], "başlığı") {
                let title = parse_value(&self.toks[first + 2..last], last_tok.span)?;
                return Ok(Stmt {
                    kind: StmtKind::GameWindowProp {
                        title: Some(title),
                        width: None,
                        height: None,
                    },
                    span,
                });
            }
            if is_kw(&self.toks[first + 1], "genişliği") {
                let w = parse_value(&self.toks[first + 2..last], last_tok.span)?;
                return Ok(Stmt {
                    kind: StmtKind::GameWindowProp {
                        title: None,
                        width: Some(w),
                        height: None,
                    },
                    span,
                });
            }
            if is_kw(&self.toks[first + 1], "yüksekliği") {
                let h = parse_value(&self.toks[first + 2..last], last_tok.span)?;
                return Ok(Stmt {
                    kind: StmtKind::GameWindowProp {
                        title: None,
                        width: None,
                        height: Some(h),
                    },
                    span,
                });
            }
        }
        if is_kw(last_tok, "başlat") && last == first + 1 && is_kw(&self.toks[first], "oyunu") {
            return Ok(Stmt {
                kind: StmtKind::GameStart,
                span,
            });
        }
        if is_kw(last_tok, "durdur") && last == first + 1 && is_kw(&self.toks[first], "oyunu") {
            return Ok(Stmt {
                kind: StmtKind::GameStop,
                span,
            });
        }
        if is_kw(last_tok, "temizle")
            && last >= first + 3
            && is_kw(&self.toks[first], "ekranı")
            && is_kw(&self.toks[last - 1], "renkle")
        {
            let c_toks = &self.toks[first + 1..last - 1];
            let color = if c_toks.iter().all(|t| matches!(t.kind, TokKind::Word(_))) {
                let s = c_toks
                    .iter()
                    .filter_map(|t| match &t.kind {
                        TokKind::Word(w) => Some(w.as_str()),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
                    .join(" ");
                Expr {
                    kind: ExprKind::Str(s),
                    span: c_toks[0].span,
                }
            } else {
                parse_value(c_toks, self.toks[last - 1].span)?
            };
            return Ok(Stmt {
                kind: StmtKind::GameClear(color),
                span,
            });
        }
        if is_kw(last_tok, "çiz") {
            if last == first + 1
                && let Some(name) = entity_base_name(&self.toks[first])
            {
                return Ok(Stmt {
                    kind: StmtKind::GameDrawEntity(name),
                    span,
                });
            }
            if last >= first + 3
                && is_kw(&self.toks[last - 2], "yazısını")
                && is_kw(&self.toks[last - 1], "ekrana")
            {
                let text = parse_value(&self.toks[first..last - 2], self.toks[last - 2].span)?;
                return Ok(Stmt {
                    kind: StmtKind::GameDrawText {
                        text,
                        x: None,
                        y: None,
                    },
                    span,
                });
            }
        }
        if is_kw(last_tok, "ettir")
            && last >= first + 6
            && is_kw(&self.toks[last - 1], "hareket")
            && is_kw(&self.toks[last - 2], "kadar")
            && is_kw(&self.toks[first + 2], "doğru")
            && let Some(name) = entity_base_name(&self.toks[first])
        {
            let dir = if is_kw(&self.toks[first + 1], "sağa") {
                GameDir::Right
            } else if is_kw(&self.toks[first + 1], "sola") {
                GameDir::Left
            } else if is_kw(&self.toks[first + 1], "yukarı") {
                GameDir::Up
            } else if is_kw(&self.toks[first + 1], "aşağı") {
                GameDir::Down
            } else {
                return Err(perr(
                    "K0298",
                    self.toks[first + 1].span,
                    "Yön olarak `sağa`, `sola`, `yukarı` veya `aşağı` yaz.",
                ));
            };
            let amount = parse_value(&self.toks[first + 3..last - 2], self.toks[last - 2].span)?;
            return Ok(Stmt {
                kind: StmtKind::GameMoveEntity { name, dir, amount },
                span,
            });
        }
        if is_kw(last_tok, "çal") && last >= first + 2 && is_kw(&self.toks[last - 1], "sesini") {
            let sound = parse_value(&self.toks[first..last - 1], self.toks[last - 1].span)?;
            return Ok(Stmt {
                kind: StmtKind::GamePlaySound(sound),
                span,
            });
        }
        if is_kw(last_tok, "olsun") && last >= first + 2 {
            if is_kw(&self.toks[first], "başlığı") {
                let title = parse_value(&self.toks[first + 1..last], last_tok.span)?;
                return Ok(Stmt {
                    kind: StmtKind::GuiWindowProp {
                        title: Some(title),
                        width: None,
                        height: None,
                    },
                    span,
                });
            }
            if is_kw(&self.toks[first], "genişliği") {
                let w = parse_value(&self.toks[first + 1..last], last_tok.span)?;
                return Ok(Stmt {
                    kind: StmtKind::GuiWindowProp {
                        title: None,
                        width: Some(w),
                        height: None,
                    },
                    span,
                });
            }
            if is_kw(&self.toks[first], "yüksekliği") {
                let h = parse_value(&self.toks[first + 1..last], last_tok.span)?;
                return Ok(Stmt {
                    kind: StmtKind::GuiWindowProp {
                        title: None,
                        width: None,
                        height: Some(h),
                    },
                    span,
                });
            }
        }
        if is_kw(last_tok, "ekle") && last >= first + 2 {
            if is_kw(&self.toks[last - 1], "yazısı") {
                let text = parse_value(&self.toks[first..last - 1], self.toks[last - 1].span)?;
                return Ok(Stmt {
                    kind: StmtKind::GuiAddWidget {
                        kind: GuiWidgetKind::Label,
                        text,
                        hint: None,
                    },
                    span,
                });
            }
            if is_kw(&self.toks[last - 1], "düğmesi") {
                let text = parse_value(&self.toks[first..last - 1], self.toks[last - 1].span)?;
                return Ok(Stmt {
                    kind: StmtKind::GuiAddWidget {
                        kind: GuiWidgetKind::Button,
                        text,
                        hint: None,
                    },
                    span,
                });
            }
            if last >= first + 3
                && is_kw(&self.toks[last - 2], "onay")
                && is_kw(&self.toks[last - 1], "kutusu")
            {
                let text = parse_value(&self.toks[first..last - 2], self.toks[last - 2].span)?;
                return Ok(Stmt {
                    kind: StmtKind::GuiAddWidget {
                        kind: GuiWidgetKind::Checkbox,
                        text,
                        hint: None,
                    },
                    span,
                });
            }
        }
        if is_kw(last_tok, "olsun")
            && self.toks[first..=last]
                .iter()
                .any(|t| is_kw(t, "oluştur") || is_kw(t, "ipucu"))
            && self.toks[first..=last].iter().any(|t| is_kw(t, "metin"))
        {
            return self.gui_text_input_statement(first, last, span);
        }
        if is_kw(last_tok, "oluştur")
            && last >= first + 3
            && is_kw(&self.toks[last - 2], "metin")
            && is_kw(&self.toks[last - 1], "alanı")
        {
            let text = parse_value(&self.toks[first..last - 2], self.toks[last - 2].span)?;
            return Ok(Stmt {
                kind: StmtKind::GuiAddWidget {
                    kind: GuiWidgetKind::TextInput,
                    text,
                    hint: None,
                },
                span,
            });
        }
        if is_kw(last_tok, "durdur")
            && last == first + 2
            && is_kw(&self.toks[first], "web")
            && is_kw(&self.toks[first + 1], "sunucusunu")
        {
            return Ok(Stmt {
                kind: StmtKind::HttpServerStop,
                span,
            });
        }
        if is_kw(last_tok, "başlat")
            && self.toks[first..=last]
                .first()
                .is_some_and(|t| is_kw(t, "web"))
        {
            return self.http_serve_statement(first, last, span);
        }
        if is_kw(last_tok, "gönder") {
            if self.toks[first..=last].iter().any(|t| is_kw(t, "yanıtını")) {
                return self.http_reply_statement(first, last, span);
            }
            if self.toks[first..=last]
                .get(1)
                .is_some_and(|t| is_kw(t, "bağlantısına"))
            {
                let conn = parse_word_ref(&self.toks[first])?;
                let msg = parse_value(&self.toks[first + 2..last], last_tok.span)?;
                return Ok(Stmt {
                    kind: StmtKind::WsSend { conn, msg },
                    span,
                });
            }
        }
        if is_kw(last_tok, "kapat")
            && last == first + 2
            && is_kw(&self.toks[first + 1], "bağlantısını")
        {
            let conn = parse_word_ref(&self.toks[first])?;
            return Ok(Stmt {
                kind: StmtKind::WsClose { conn },
                span,
            });
        }
        if is_kw(last_tok, "kapat")
            && last == first + 2
            && is_kw(&self.toks[first + 1], "veritabanını")
        {
            let db = parse_word_ref(&self.toks[first])?;
            return Ok(Stmt {
                kind: StmtKind::DbClose { db },
                span,
            });
        }
        if is_kw(last_tok, "çalıştır")
            && self.toks[first..=last]
                .get(1)
                .is_some_and(|t| is_kw(t, "üzerinde"))
        {
            return self.db_exec_statement(first, last, span);
        }
        if (is_kw(last_tok, "başlat")
            || is_kw(last_tok, "onayla")
            || (is_kw(last_tok, "al") && last >= first + 3 && is_kw(&self.toks[last - 1], "geri")))
            && self.toks[first..=last]
                .get(1)
                .is_some_and(|t| is_kw(t, "üzerinde"))
            && self.toks[first..=last]
                .get(2)
                .is_some_and(|t| is_kw(t, "işlemi"))
        {
            let db = parse_word_ref(&self.toks[first])?;
            let op = if is_kw(last_tok, "başlat") {
                DbTxOp::Begin
            } else if is_kw(last_tok, "onayla") {
                DbTxOp::Commit
            } else {
                DbTxOp::Rollback
            };
            return Ok(Stmt {
                kind: StmtKind::DbTx { db, op },
                span,
            });
        }
        if is_kw(last_tok, "tut") {
            if let Some(res) = self.try_list_higher_order_statement(first, last, span) {
                return res;
            }
            // `veritabanına "uygulama.db" dosyası üzerinden bağlan, bağlantıyı AD olarak aklında tut.`
            if is_kw(&self.toks[first], "veritabanına")
                && self.toks[first..=last].iter().any(|t| is_kw(t, "bağlan"))
            {
                return self.db_connect_statement(first, last, span);
            }
            // `DB üzerinde SQL [PARAMS parametreleriyle] sorgula, sonucu AD olarak aklında tut.`
            if self.toks[first..=last]
                .get(1)
                .is_some_and(|t| is_kw(t, "üzerinde"))
                && self.toks[first..=last].iter().any(|t| is_kw(t, "sorgula"))
            {
                return self.db_query_statement(first, last, span);
            }
            // `web sunucusunu PORT numaralı kapıda arka planda başlat, kapıyı AD olarak aklında tut.`
            if is_kw(&self.toks[first], "web")
                && self.toks[first..=last].iter().any(|t| is_kw(t, "başlat"))
            {
                return self.http_serve_statement(first, last, span);
            }
            // `"URL" adresine ... isteği gönder, yanıtı AD olarak aklında tut.`
            if self.toks[first..=last].iter().any(|t| is_kw(t, "isteği"))
                && self.toks[first..=last].iter().any(|t| is_kw(t, "gönder"))
            {
                return self.http_request_statement(first, last, span);
            }
            // `CEVAP durum kodunu / içeriğini AD olarak aklında tut.`
            if self.toks[first..=last]
                .iter()
                .any(|t| is_kw(t, "kodunu") || is_kw(t, "içeriğini"))
                && !self.toks[first..=last].iter().any(|t| is_kw(t, "oku"))
            {
                return self.http_resp_field_statement(first, last, span);
            }
            // `"ws://..." adresine WebSocket bağlantısı kur, bağlantıyı AD olarak aklında tut.`
            if self.toks[first..=last]
                .iter()
                .any(|t| is_kw(t, "websocket"))
                && self.toks[first..=last].iter().any(|t| is_kw(t, "kur"))
            {
                return self.ws_connect_statement(first, last, span);
            }
            // `WS bağlantısından mesaj al, sonucu AD olarak aklında tut.`
            if self.toks[first..=last]
                .get(1)
                .is_some_and(|t| is_kw(t, "bağlantısından"))
            {
                return self.ws_recv_statement(first, last, span);
            }
            // `METİN [metnini] JSON olarak çöz, [sonucu] AD olarak aklında tut.`
            if self.toks[first..=last].iter().any(|t| is_kw(t, "çöz"))
                && self.toks[first..=last].iter().any(|t| is_kw(t, "json"))
            {
                return self.json_parse_statement(first, last, span);
            }
            // `AD metne çevir, [sonucu] S olarak aklında tut.`
            if self.toks[first..=last].iter().any(|t| is_kw(t, "çevir"))
                && self.toks[first..=last].iter().any(|t| is_kw(t, "metne"))
            {
                return self.json_stringify_statement(first, last, span);
            }
            // `şu anki tarihi/saati/zaman dilimini AD olarak aklında tut.`
            if is_kw(&self.toks[first], "şu")
                && self.toks.get(first + 1).is_some_and(|t| is_kw(t, "anki"))
            {
                return self.now_time_statement(first, last, span);
            }
            // `AD N gün/saat ekle, sonucu X olarak aklında tut.`
            if self.toks[first..=last].iter().any(|t| is_kw(t, "ekle"))
                && self.toks[first..=last]
                    .iter()
                    .any(|t| is_kw(t, "gün") || is_kw(t, "saat"))
            {
                return self.time_add_statement(first, last, span);
            }
            // `T1 ile T2 arasındaki gün farkını X olarak aklında tut.`
            if self.toks[first..=last]
                .iter()
                .any(|t| is_kw(t, "arasındaki"))
                && self.toks[first..=last].iter().any(|t| is_kw(t, "farkını"))
            {
                return self.date_diff_statement(first, last, span);
            }
            // `AD [metnini] AYIRAÇ ile böl, sonucu SONUC olarak aklında tut.`
            if self.toks[first..=last].iter().any(|t| is_kw(t, "böl")) {
                return self.text_split_statement(first, last, span);
            }
            // `... dosyasını oku, içeriğini X olarak aklında tut.`
            if self.toks[first..=last]
                .iter()
                .any(|t| is_kw(t, "dosyasını") || is_kw(t, "dosyayı"))
                && self.toks[first..=last].iter().any(|t| is_kw(t, "oku"))
            {
                return self.file_read_statement(first, last, span);
            }
            // `... klasörünün içindekileri [listele,] ... X olarak aklında tut.`
            if self.toks[first..=last]
                .iter()
                .any(|t| is_kw(t, "klasörünün") || is_kw(t, "klasörünü"))
                && self.toks[first..=last]
                    .iter()
                    .any(|t| is_kw(t, "içindekileri") || is_kw(t, "listele"))
            {
                return self.dir_list_statement(first, last, span);
            }
            // `[MODÜL kütüphanesindeki] AD[T] işini ... yap, sonucu X olarak aklında tut.` vs `... diye sor, cevabı X ... tut.`
            if has_isini_func_call(&self.toks[first..=last]).is_some() {
                return self.func_call_statement(first, last, span);
            }
            return self.ask_statement(first, last, span);
        }
        if is_kw(last_tok, "kullan")
            && ((last >= first + 2 && is_kw(&self.toks[last - 1], "kütüphanesini"))
                || (last >= first + 4
                    && is_kw(&self.toks[last - 1], "olarak")
                    && is_kw(&self.toks[last - 3], "kütüphanesini")))
        {
            return self.module_use_statement(first, last, span);
        }
        if is_kw(last_tok, "aç")
            && last == first + 3
            && is_kw(&self.toks[first + 2], "dışarıya")
            && (is_kw(&self.toks[first + 1], "işini") || is_kw(&self.toks[first + 1], "türünü"))
        {
            let kind = if is_kw(&self.toks[first + 1], "işini") {
                ExportKind::Func
            } else {
                ExportKind::Record
            };
            let name = parse_ident(&self.toks[first])?;
            return Ok(Stmt {
                kind: StmtKind::Export { kind, name },
                span,
            });
        }
        if is_kw(last_tok, "yap") {
            if has_isini_func_call(&self.toks[first..=last]).is_some() {
                return self.func_call_statement(first, last, span);
            }
            if self.toks[first..=last].iter().any(|t| is_kw(t, "adını")) {
                return self.file_rename_statement(first, last, span);
            }
        }
        if term - first == 2 && is_kw(&self.toks[first], "işten") && is_kw(last_tok, "çık") {
            return Ok(Stmt {
                kind: StmtKind::Return(None),
                span,
            });
        }
        if term - first >= 3
            && is_kw(&self.toks[last - 2], "sonucunu")
            && is_kw(&self.toks[last - 1], "geri")
            && is_kw(last_tok, "ver")
        {
            let val = parse_value(&self.toks[first..last - 2], self.toks[last - 2].span)?;
            return Ok(Stmt {
                kind: StmtKind::Return(Some(val)),
                span,
            });
        }
        if is_kw(last_tok, "artır") || is_kw(last_tok, "azalt") {
            let subtract = is_kw(last_tok, "azalt");
            return self.adjust_statement(first, last, span, subtract);
        }
        if term - first == 2 && is_kw(&self.toks[first], "döngüden") && is_kw(last_tok, "çık") {
            return Ok(Stmt {
                kind: StmtKind::Break,
                span,
            });
        }
        if term - first == 2 && is_kw(&self.toks[first], "sonrakine") && is_kw(last_tok, "geç") {
            return Ok(Stmt {
                kind: StmtKind::Continue,
                span,
            });
        }
        // Tanınmayan kalıp
        let ilk = describe(&self.toks[first]);
        Err(perr(
            "K0205",
            span,
            format!(
                "Bu cümleyi anlayamadım ({ilk} ile başlıyor, `{}` ile bitiyor). Tanıdığım cümleler: `AD DEĞER olsun.`, `AD artık DEĞER olsun.`, `AD MİKTAR artır/azalt.`, `DEĞER de.`, `döngüden çık.`, `sonrakine geç.` ve `öyleyse:`/`şunu yap:` bölümleri.",
                match &last_tok.kind {
                    TokKind::Word(w) => w.clone(),
                    _ => describe(last_tok).replace('`', ""),
                }
            ),
        ))
    }

    fn gui_text_input_statement(&self, first: usize, last: usize, span: Span) -> PResult<Stmt> {
        let slice = &self.toks[first..=last];
        let Some(ol_pos) = slice.iter().position(|t| is_kw(t, "oluştur")) else {
            return Err(perr(
                "K0296",
                span,
                "`metin alanı oluştur` kalıbını anlayamadım.",
            ));
        };
        if ol_pos < 3 || !is_kw(&slice[ol_pos - 2], "metin") || !is_kw(&slice[ol_pos - 1], "alanı")
        {
            return Err(perr(
                "K0296",
                span,
                "`\"ad\" metin alanı oluştur, ipucu \"...\" olsun.` yaz.",
            ));
        }
        let text = parse_value(&slice[..ol_pos - 2], slice[ol_pos - 2].span)?;
        let mut idx = ol_pos + 1;
        if idx < slice.len() && matches!(slice[idx].kind, TokKind::Comma) {
            idx += 1;
        }
        let rest = &slice[idx..];
        if rest.len() >= 3 && is_kw(&rest[0], "ipucu") && is_kw(&rest[rest.len() - 1], "olsun") {
            let hint = parse_value(&rest[1..rest.len() - 1], rest[0].span)?;
            return Ok(Stmt {
                kind: StmtKind::GuiAddWidget {
                    kind: GuiWidgetKind::TextInput,
                    text,
                    hint: Some(hint),
                },
                span,
            });
        }
        Err(perr(
            "K0296",
            span,
            "Metin alanı ipucunu anlayamadım. `, ipucu \"...\" olsun.` yaz.",
        ))
    }

    fn db_connect_statement(&self, first: usize, last: usize, span: Span) -> PResult<Stmt> {
        let slice = &self.toks[first..=last];
        let Some(dos_pos) = slice.iter().position(|t| is_kw(t, "dosyası")) else {
            return Err(perr(
                "K0293",
                span,
                "Veritabanı bağlantı biçimini anlayamadım. Örneğin `veritabanına \"uygulama.db\" dosyası üzerinden bağlan, bağlantıyı db olarak aklında tut.` yaz.",
            ));
        };
        let Some(bag_pos) = slice.iter().position(|t| is_kw(t, "bağlan")) else {
            return Err(perr("K0293", span, "`bağlan` kelimesi eksik."));
        };
        let path = parse_value(&slice[1..dos_pos], slice[dos_pos].span)?;
        let mut idx = bag_pos + 1;
        if idx < slice.len() && matches!(slice[idx].kind, TokKind::Comma) {
            idx += 1;
        }
        let rest = &slice[idx..];
        let rest_no_prefix = if rest.len() == 5 && is_kw(&rest[0], "bağlantıyı") {
            &rest[1..]
        } else {
            rest
        };
        if rest_no_prefix.len() == 4
            && is_kw(&rest_no_prefix[1], "olarak")
            && is_kw(&rest_no_prefix[2], "aklında")
            && is_kw(&rest_no_prefix[3], "tut")
        {
            let target = parse_ident(&rest_no_prefix[0])?;
            return Ok(Stmt {
                kind: StmtKind::DbConnect { path, target },
                span,
            });
        }
        Err(perr(
            "K0293",
            span,
            "Bağlantıyı nasıl saklayacağını anlayamadım.",
        ))
    }

    fn db_exec_statement(&self, first: usize, last: usize, span: Span) -> PResult<Stmt> {
        let slice = &self.toks[first..last];
        let db = parse_word_ref(&slice[0])?;
        let mid = &slice[2..];
        let (sql, params) =
            if let Some(par_pos) = mid.iter().position(|t| is_kw(t, "parametreleriyle")) {
                let Some(sql_pos) = mid[..par_pos].iter().position(|t| is_kw(t, "sql")) else {
                    return Err(perr("K0294", span, "`SQL` kelimesi eksik."));
                };
                let sql = parse_value(&mid[..sql_pos], mid[sql_pos].span)?;
                let mut p_start = sql_pos + 1;
                if p_start < par_pos
                    && (is_kw(&mid[p_start], "komutunu") || is_kw(&mid[p_start], "sorgusunu"))
                {
                    p_start += 1;
                }
                let params = parse_value(&mid[p_start..par_pos], mid[par_pos].span)?;
                (sql, Some(params))
            } else {
                let end = if mid.len() >= 2
                    && (is_kw(&mid[mid.len() - 1], "komutunu")
                        || is_kw(&mid[mid.len() - 1], "sorgusunu"))
                {
                    mid.len() - 1
                } else {
                    mid.len()
                };
                let end2 = if end >= 2 && is_kw(&mid[end - 1], "sql") {
                    end - 1
                } else {
                    end
                };
                let sql = parse_value(&mid[..end2], span)?;
                (sql, None)
            };
        Ok(Stmt {
            kind: StmtKind::DbExec { db, sql, params },
            span,
        })
    }

    fn db_query_statement(&self, first: usize, last: usize, span: Span) -> PResult<Stmt> {
        let slice = &self.toks[first..=last];
        let db = parse_word_ref(&slice[0])?;
        let Some(sor_pos) = slice.iter().position(|t| is_kw(t, "sorgula")) else {
            return Err(perr("K0295", span, "`sorgula` kelimesi eksik."));
        };
        let mid = &slice[2..sor_pos];
        let (sql, params) =
            if let Some(par_pos) = mid.iter().position(|t| is_kw(t, "parametreleriyle")) {
                let Some(sql_pos) = mid[..par_pos].iter().position(|t| is_kw(t, "sql")) else {
                    return Err(perr("K0295", span, "`SQL` kelimesi eksik."));
                };
                let sql = parse_value(&mid[..sql_pos], mid[sql_pos].span)?;
                let mut p_start = sql_pos + 1;
                if p_start < par_pos && is_kw(&mid[p_start], "sorgusunu") {
                    p_start += 1;
                }
                let params = parse_value(&mid[p_start..par_pos], mid[par_pos].span)?;
                (sql, Some(params))
            } else {
                let end = if mid.len() >= 2 && is_kw(&mid[mid.len() - 1], "sorgusunu") {
                    mid.len() - 1
                } else {
                    mid.len()
                };
                let end2 = if end >= 2 && is_kw(&mid[end - 1], "sql") {
                    end - 1
                } else {
                    end
                };
                let sql = parse_value(&mid[..end2], span)?;
                (sql, None)
            };
        let mut idx = sor_pos + 1;
        if idx < slice.len() && matches!(slice[idx].kind, TokKind::Comma) {
            idx += 1;
        }
        let rest = &slice[idx..];
        let rest_no_prefix = if rest.len() == 5 && is_kw(&rest[0], "sonucu") {
            &rest[1..]
        } else {
            rest
        };
        if rest_no_prefix.len() == 4
            && is_kw(&rest_no_prefix[1], "olarak")
            && is_kw(&rest_no_prefix[2], "aklında")
            && is_kw(&rest_no_prefix[3], "tut")
        {
            let target = parse_ident(&rest_no_prefix[0])?;
            return Ok(Stmt {
                kind: StmtKind::DbQuery {
                    db,
                    sql,
                    params,
                    target,
                },
                span,
            });
        }
        Err(perr(
            "K0295",
            span,
            "Sorgu sonucunu nasıl saklayacağını anlayamadım.",
        ))
    }

    fn http_request_statement(&self, first: usize, last: usize, span: Span) -> PResult<Stmt> {
        let slice = &self.toks[first..=last];
        let Some(adr_pos) = slice.iter().position(|t| is_kw(t, "adresine")) else {
            return Err(perr("K0287", span, "`adresine` kelimesi eksik."));
        };
        let Some(ist_pos) = slice.iter().position(|t| is_kw(t, "isteği")) else {
            return Err(perr("K0287", span, "`isteği` kelimesi eksik."));
        };
        let Some(gon_pos) = slice.iter().position(|t| is_kw(t, "gönder")) else {
            return Err(perr("K0287", span, "`gönder` kelimesi eksik."));
        };
        if adr_pos == 0 || ist_pos <= adr_pos + 1 {
            return Err(perr(
                "K0287",
                span,
                "HTTP isteği biçimini anlayamadım. Örneğin `\"http://...\" adresine GET isteği gönder, yanıtı cevap olarak aklında tut.` yaz.",
            ));
        }
        let url = parse_value(&slice[..adr_pos], slice[adr_pos].span)?;
        let TokKind::Word(m_word) = &slice[ist_pos - 1].kind else {
            return Err(perr(
                "K0287",
                slice[ist_pos - 1].span,
                "HTTP yöntemi (GET/POST/...) bekliyordum.",
            ));
        };
        let method = m_word.to_ascii_uppercase();
        let mid = &slice[adr_pos + 1..ist_pos - 1];
        let (body, is_json) = if mid.is_empty() {
            (None, false)
        } else if mid.len() >= 2 && is_kw(&mid[mid.len() - 1], "ile") {
            let b = parse_value(&mid[..mid.len() - 1], mid[mid.len() - 1].span)?;
            (Some(b), false)
        } else if mid.len() >= 3
            && is_kw(&mid[mid.len() - 2], "json")
            && is_kw(&mid[mid.len() - 1], "ile")
        {
            let b = parse_value(&mid[..mid.len() - 2], mid[mid.len() - 2].span)?;
            (Some(b), true)
        } else {
            return Err(perr(
                "K0287",
                mid[0].span,
                "İstek gövdesini `GOVDE ile` biçiminde yazmalısın.",
            ));
        };
        let mut idx = gon_pos + 1;
        if idx < slice.len() && matches!(slice[idx].kind, TokKind::Comma) {
            idx += 1;
        }
        let rest = &slice[idx..];
        let rest_no_prefix =
            if rest.len() == 5 && (is_kw(&rest[0], "yanıtı") || is_kw(&rest[0], "sonucu")) {
                &rest[1..]
            } else {
                rest
            };
        if rest_no_prefix.len() == 4
            && is_kw(&rest_no_prefix[1], "olarak")
            && is_kw(&rest_no_prefix[2], "aklında")
            && is_kw(&rest_no_prefix[3], "tut")
        {
            let target = parse_ident(&rest_no_prefix[0])?;
            return Ok(Stmt {
                kind: StmtKind::HttpRequest {
                    method,
                    url,
                    body,
                    is_json,
                    target,
                },
                span,
            });
        }
        Err(perr(
            "K0287",
            span,
            "Yanıtı nasıl saklayacağını anlayamadım. `, yanıtı cevap olarak aklında tut.` yaz.",
        ))
    }

    fn http_resp_field_statement(&self, first: usize, last: usize, span: Span) -> PResult<Stmt> {
        let slice = &self.toks[first..=last];
        let resp = parse_word_ref(&slice[0])?;
        let (is_status, rest_start) = if slice.len() >= 3
            && is_kw(&slice[1], "durum")
            && is_kw(&slice[2], "kodunu")
        {
            (true, 3)
        } else if slice.len() >= 2 && is_kw(&slice[1], "içeriğini") {
            (false, 2)
        } else {
            return Err(perr(
                "K0288",
                span,
                "`cevabın durum kodunu X olarak aklında tut.` veya `cevabın içeriğini X olarak aklında tut.` yaz.",
            ));
        };
        let rest = &slice[rest_start..];
        if rest.len() == 4
            && is_kw(&rest[1], "olarak")
            && is_kw(&rest[2], "aklında")
            && is_kw(&rest[3], "tut")
        {
            let target = parse_ident(&rest[0])?;
            return Ok(Stmt {
                kind: StmtKind::HttpRespField {
                    resp,
                    is_status,
                    target,
                },
                span,
            });
        }
        Err(perr(
            "K0288",
            span,
            "Değeri nasıl saklayacağını anlayamadım.",
        ))
    }

    fn http_reply_statement(&self, first: usize, last: usize, span: Span) -> PResult<Stmt> {
        let slice = &self.toks[first..last];
        let Some(yan_pos) = slice.iter().position(|t| is_kw(t, "yanıtını")) else {
            return Err(perr("K0289", span, "`yanıtını` kelimesi eksik."));
        };
        if let Some(dur_pos) = slice[..yan_pos].iter().position(|t| is_kw(t, "durumuyla")) {
            let status = parse_value(&slice[..dur_pos], slice[dur_pos].span)?;
            let body = parse_value(&slice[dur_pos + 1..yan_pos], slice[yan_pos].span)?;
            return Ok(Stmt {
                kind: StmtKind::HttpReply {
                    status: Some(status),
                    body,
                },
                span,
            });
        }
        let body = parse_value(&slice[..yan_pos], slice[yan_pos].span)?;
        Ok(Stmt {
            kind: StmtKind::HttpReply { status: None, body },
            span,
        })
    }

    fn http_serve_statement(&self, first: usize, last: usize, span: Span) -> PResult<Stmt> {
        let slice = &self.toks[first..=last];
        let Some(bas_pos) = slice.iter().position(|t| is_kw(t, "başlat")) else {
            return Err(perr("K0290", span, "`başlat` kelimesi eksik."));
        };
        let Some(num_pos) = slice[..bas_pos].iter().position(|t| is_kw(t, "numaralı")) else {
            return Err(perr(
                "K0290",
                span,
                "`web sunucusunu PORT numaralı kapıda başlat.` yazmalısın.",
            ));
        };
        if num_pos < 3 || !is_kw(&slice[1], "sunucusunu") {
            return Err(perr(
                "K0290",
                span,
                "`web sunucusunu PORT numaralı kapıda başlat.` yazmalısın.",
            ));
        }
        let port = parse_value(&slice[2..num_pos], slice[num_pos].span)?;
        let rest = &slice[bas_pos + 1..];
        let port_out = if rest.is_empty() {
            None
        } else {
            let mut r = rest;
            if matches!(r.first().map(|t| &t.kind), Some(TokKind::Comma)) {
                r = &r[1..];
            }
            if r.len() == 5
                && is_kw(&r[0], "kapıyı")
                && is_kw(&r[2], "olarak")
                && is_kw(&r[3], "aklında")
                && is_kw(&r[4], "tut")
            {
                Some(parse_ident(&r[1])?)
            } else {
                return Err(perr(
                    "K0290",
                    span,
                    "`, kapıyı kapi olarak aklında tut.` biçimini kullan.",
                ));
            }
        };
        Ok(Stmt {
            kind: StmtKind::HttpServe { port, port_out },
            span,
        })
    }

    fn ws_connect_statement(&self, first: usize, last: usize, span: Span) -> PResult<Stmt> {
        let slice = &self.toks[first..=last];
        let Some(adr_pos) = slice.iter().position(|t| is_kw(t, "adresine")) else {
            return Err(perr("K0291", span, "`adresine` kelimesi eksik."));
        };
        let Some(kur_pos) = slice.iter().position(|t| is_kw(t, "kur")) else {
            return Err(perr("K0291", span, "`kur` kelimesi eksik."));
        };
        let url = parse_value(&slice[..adr_pos], slice[adr_pos].span)?;
        let mut idx = kur_pos + 1;
        if idx < slice.len() && matches!(slice[idx].kind, TokKind::Comma) {
            idx += 1;
        }
        let rest = &slice[idx..];
        let rest_no_prefix = if rest.len() == 5 && is_kw(&rest[0], "bağlantıyı") {
            &rest[1..]
        } else {
            rest
        };
        if rest_no_prefix.len() == 4
            && is_kw(&rest_no_prefix[1], "olarak")
            && is_kw(&rest_no_prefix[2], "aklında")
            && is_kw(&rest_no_prefix[3], "tut")
        {
            let target = parse_ident(&rest_no_prefix[0])?;
            return Ok(Stmt {
                kind: StmtKind::WsConnect { url, target },
                span,
            });
        }
        Err(perr(
            "K0291",
            span,
            "Bağlantıyı nasıl saklayacağını anlayamadım.",
        ))
    }

    fn ws_recv_statement(&self, first: usize, last: usize, span: Span) -> PResult<Stmt> {
        let slice = &self.toks[first..=last];
        let conn = parse_word_ref(&slice[0])?;
        let Some(al_pos) = slice.iter().position(|t| is_kw(t, "al")) else {
            return Err(perr("K0292", span, "`al` kelimesi eksik."));
        };
        let mut idx = al_pos + 1;
        if idx < slice.len() && matches!(slice[idx].kind, TokKind::Comma) {
            idx += 1;
        }
        let rest = &slice[idx..];
        let rest_no_prefix = if rest.len() == 5 && is_kw(&rest[0], "sonucu") {
            &rest[1..]
        } else {
            rest
        };
        if rest_no_prefix.len() == 4
            && is_kw(&rest_no_prefix[1], "olarak")
            && is_kw(&rest_no_prefix[2], "aklında")
            && is_kw(&rest_no_prefix[3], "tut")
        {
            let target = parse_ident(&rest_no_prefix[0])?;
            return Ok(Stmt {
                kind: StmtKind::WsRecv { conn, target },
                span,
            });
        }
        Err(perr(
            "K0292",
            span,
            "Mesajı nasıl saklayacağını anlayamadım.",
        ))
    }

    fn json_parse_statement(&self, first: usize, last: usize, span: Span) -> PResult<Stmt> {
        let slice = &self.toks[first..=last];
        let Some(coz_pos) = slice.iter().position(|t| is_kw(t, "çöz")) else {
            return Err(perr("K0285", span, "`çöz` kelimesi eksik."));
        };
        if coz_pos < 3
            || !is_kw(&slice[coz_pos - 1], "olarak")
            || !is_kw(&slice[coz_pos - 2], "json")
        {
            return Err(perr(
                "K0285",
                span,
                "JSON çözme biçimini anlayamadım. Örneğin `\"{\\\"a\\\":1}\" metnini JSON olarak çöz, sonucu veri olarak aklında tut.` yaz.",
            ));
        }
        let mut expr_end = coz_pos - 2;
        if expr_end > 1 && is_kw(&slice[expr_end - 1], "metnini") {
            expr_end -= 1;
        }
        if expr_end == 0 {
            return Err(perr("K0285", span, "Çözülecek JSON metnini belirtmedin."));
        }
        let text = parse_value(&slice[..expr_end], slice[expr_end].span)?;
        let mut idx = coz_pos + 1;
        if idx < slice.len() && matches!(slice[idx].kind, TokKind::Comma) {
            idx += 1;
        }
        let rest = &slice[idx..];
        let rest_no_prefix = if rest.len() == 5 && is_kw(&rest[0], "sonucu") {
            &rest[1..]
        } else {
            rest
        };
        if rest_no_prefix.len() == 4
            && is_kw(&rest_no_prefix[1], "olarak")
            && is_kw(&rest_no_prefix[2], "aklında")
            && is_kw(&rest_no_prefix[3], "tut")
        {
            let target = parse_ident(&rest_no_prefix[0])?;
            return Ok(Stmt {
                kind: StmtKind::JsonParse { text, target },
                span,
            });
        }
        Err(perr(
            "K0285",
            span,
            "JSON sonucunu nasıl saklayacağını anlayamadım. `, sonucu veri olarak aklında tut.` yaz.",
        ))
    }

    fn json_stringify_statement(&self, first: usize, last: usize, span: Span) -> PResult<Stmt> {
        let slice = &self.toks[first..=last];
        let Some(cevir_pos) = slice.iter().position(|t| is_kw(t, "çevir")) else {
            return Err(perr("K0286", span, "`çevir` kelimesi eksik."));
        };
        if cevir_pos < 2 || !is_kw(&slice[cevir_pos - 1], "metne") {
            return Err(perr(
                "K0286",
                span,
                "Metne çevirme biçimini anlayamadım. Örneğin `veriyi metne çevir, sonucu metin_json olarak aklında tut.` yaz.",
            ));
        }
        let json = parse_word_ref(&slice[0])?;
        let mut idx = cevir_pos + 1;
        if idx < slice.len() && matches!(slice[idx].kind, TokKind::Comma) {
            idx += 1;
        }
        let rest = &slice[idx..];
        let rest_no_prefix = if rest.len() == 5 && is_kw(&rest[0], "sonucu") {
            &rest[1..]
        } else {
            rest
        };
        if rest_no_prefix.len() == 4
            && is_kw(&rest_no_prefix[1], "olarak")
            && is_kw(&rest_no_prefix[2], "aklında")
            && is_kw(&rest_no_prefix[3], "tut")
        {
            let target = parse_ident(&rest_no_prefix[0])?;
            return Ok(Stmt {
                kind: StmtKind::JsonStringify { json, target },
                span,
            });
        }
        Err(perr(
            "K0286",
            span,
            "Metin sonucunu nasıl saklayacağını anlayamadım. `, sonucu s olarak aklında tut.` yaz.",
        ))
    }

    fn now_time_statement(&self, first: usize, last: usize, span: Span) -> PResult<Stmt> {
        let slice = &self.toks[first..=last];
        let (kind, rest_start) = if slice.len() >= 3 && is_kw(&slice[2], "tarihi") {
            (NowTimeKind::Date, 3)
        } else if slice.len() >= 3 && is_kw(&slice[2], "saati") {
            (NowTimeKind::Time, 3)
        } else if slice.len() >= 4 && is_kw(&slice[2], "zaman") && is_kw(&slice[3], "dilimini") {
            (NowTimeKind::TimeZone, 4)
        } else {
            return Err(perr(
                "K0282",
                span,
                "`şu anki` sonrasında `tarihi`, `saati` veya `zaman dilimini` yazmalısın.",
            ));
        };
        let rest = &slice[rest_start..];
        if rest.len() == 4
            && is_kw(&rest[1], "olarak")
            && is_kw(&rest[2], "aklında")
            && is_kw(&rest[3], "tut")
        {
            let target = parse_ident(&rest[0])?;
            return Ok(Stmt {
                kind: StmtKind::NowTime { kind, target },
                span,
            });
        }
        Err(perr(
            "K0282",
            span,
            "Zaman bilgisini nasıl saklayacağını anlayamadım. Örneğin `şu anki tarihi tarih olarak aklında tut.` yaz.",
        ))
    }

    fn time_add_statement(&self, first: usize, last: usize, span: Span) -> PResult<Stmt> {
        let slice = &self.toks[first..=last];
        let Some(ekle_pos) = slice.iter().position(|t| is_kw(t, "ekle")) else {
            return Err(perr("K0283", span, "`ekle` kelimesi eksik."));
        };
        if ekle_pos < 3
            || (!is_kw(&slice[ekle_pos - 1], "gün") && !is_kw(&slice[ekle_pos - 1], "saat"))
        {
            return Err(perr(
                "K0283",
                span,
                "`ekle` öncesinde `gün` veya `saat` yazmalısın. Örneğin `tarihe 5 gün ekle, sonucu yeni_tarih olarak aklında tut.`.",
            ));
        }
        let is_hours = is_kw(&slice[ekle_pos - 1], "saat");
        let target = parse_word_ref(&slice[0])?;
        let amount = parse_value(&slice[1..ekle_pos - 1], slice[ekle_pos - 1].span)?;
        let mut idx = ekle_pos + 1;
        if idx < slice.len() && matches!(slice[idx].kind, TokKind::Comma) {
            idx += 1;
        }
        let rest = &slice[idx..];
        let rest_no_prefix = if rest.len() == 5 && is_kw(&rest[0], "sonucu") {
            &rest[1..]
        } else {
            rest
        };
        if rest_no_prefix.len() == 4
            && is_kw(&rest_no_prefix[1], "olarak")
            && is_kw(&rest_no_prefix[2], "aklında")
            && is_kw(&rest_no_prefix[3], "tut")
        {
            let result = parse_ident(&rest_no_prefix[0])?;
            return Ok(Stmt {
                kind: StmtKind::TimeAdd {
                    target,
                    amount,
                    is_hours,
                    result,
                },
                span,
            });
        }
        Err(perr(
            "K0283",
            span,
            "Sonucu nasıl saklayacağını anlayamadım. `, sonucu yeni_tarih olarak aklında tut.` yaz.",
        ))
    }

    fn date_diff_statement(&self, first: usize, last: usize, span: Span) -> PResult<Stmt> {
        let slice = &self.toks[first..=last];
        let Some(ile_pos) = slice.iter().position(|t| is_kw(t, "ile")) else {
            return Err(perr("K0284", span, "`ile` kelimesi eksik."));
        };
        let Some(ara_pos) = slice.iter().position(|t| is_kw(t, "arasındaki")) else {
            return Err(perr("K0284", span, "`arasındaki` kelimesi eksik."));
        };
        if ile_pos == 0 || ara_pos <= ile_pos + 1 {
            return Err(perr(
                "K0284",
                span,
                "Tarih farkı biçimini anlayamadım. Örneğin `t1 ile t2 arasındaki gün farkını fark olarak aklında tut.` yaz.",
            ));
        }
        let t1 = parse_value(&slice[..ile_pos], slice[ile_pos].span)?;
        let t2 = parse_value(&slice[ile_pos + 1..ara_pos], slice[ara_pos].span)?;
        let mut idx = ara_pos + 1;
        if idx < slice.len() && is_kw(&slice[idx], "gün") {
            idx += 1;
        }
        if idx < slice.len() && is_kw(&slice[idx], "farkını") {
            idx += 1;
        }
        let rest = &slice[idx..];
        if rest.len() == 4
            && is_kw(&rest[1], "olarak")
            && is_kw(&rest[2], "aklında")
            && is_kw(&rest[3], "tut")
        {
            let result = parse_ident(&rest[0])?;
            return Ok(Stmt {
                kind: StmtKind::DateDiff { t1, t2, result },
                span,
            });
        }
        Err(perr(
            "K0284",
            span,
            "Tarih farkını nasıl saklayacağını anlayamadım. `t1 ile t2 arasındaki gün farkını fark olarak aklında tut.` yaz.",
        ))
    }

    fn text_split_statement(&self, first: usize, last: usize, span: Span) -> PResult<Stmt> {
        let slice = &self.toks[first..=last];
        let Some(bol_pos) = slice.iter().position(|t| is_kw(t, "böl")) else {
            return Err(perr(
                "K0280",
                span,
                "Metin bölme biçimini anlayamadım. Örneğin `metin metnini \",\" ile böl, sonucu parcalar olarak aklında tut.` yaz.",
            ));
        };
        if bol_pos < 3 || !is_kw(&slice[bol_pos - 1], "ile") {
            return Err(perr(
                "K0280",
                span,
                "`böl` öncesinde `AYIRAÇ ile` yazmalısın.",
            ));
        }
        let target = parse_word_ref(&slice[0])?;
        let sep_start = if is_kw(&slice[1], "metnini") { 2 } else { 1 };
        if sep_start >= bol_pos - 1 {
            return Err(perr("K0280", span, "Bölme ayracını belirtmedin."));
        }
        let sep = parse_value(&slice[sep_start..bol_pos - 1], slice[bol_pos - 1].span)?;
        let mut idx = bol_pos + 1;
        if idx < slice.len() && matches!(slice[idx].kind, TokKind::Comma) {
            idx += 1;
        }
        let rest = &slice[idx..];
        let rest_no_prefix = if rest.len() == 5 && is_kw(&rest[0], "sonucu") {
            &rest[1..]
        } else {
            rest
        };
        if rest_no_prefix.len() == 4
            && is_kw(&rest_no_prefix[1], "olarak")
            && is_kw(&rest_no_prefix[2], "aklında")
            && is_kw(&rest_no_prefix[3], "tut")
        {
            let result = parse_ident(&rest_no_prefix[0])?;
            return Ok(Stmt {
                kind: StmtKind::TextSplit {
                    target,
                    sep,
                    result,
                },
                span,
            });
        }
        Err(perr(
            "K0280",
            span,
            "Bölünen parçaları nasıl saklayacağını anlayamadım. `, sonucu parcalar olarak aklında tut.` yaz.",
        ))
    }

    fn file_read_statement(&self, first: usize, last: usize, span: Span) -> PResult<Stmt> {
        let slice = &self.toks[first..=last];
        let Some(oku_pos) = slice.iter().position(|t| is_kw(t, "oku")) else {
            return Err(perr(
                "K0270",
                span,
                "Dosya okuma cümlesini anlayamadım. Örneğin `\"notlar.txt\" dosyasını oku, içeriğini notlar olarak aklında tut.` yaz.",
            ));
        };
        if oku_pos < 2
            || (!is_kw(&slice[oku_pos - 1], "dosyasını") && !is_kw(&slice[oku_pos - 1], "dosyayı"))
        {
            return Err(perr(
                "K0270",
                slice[oku_pos].span,
                "`oku` kelimesinden önce `dosyasını` yazmalısın.",
            ));
        }
        let path = parse_value(&slice[..oku_pos - 1], slice[oku_pos - 1].span)?;
        let mut idx = oku_pos + 1;
        if idx < slice.len() && matches!(slice[idx].kind, TokKind::Comma) {
            idx += 1;
        }
        let rest = &slice[idx..];
        // `[içeriğini | sonucu] AD olarak aklında tut`
        if rest.len() == 5
            && (is_kw(&rest[0], "içeriğini") || is_kw(&rest[0], "sonucu"))
            && is_kw(&rest[2], "olarak")
            && is_kw(&rest[3], "aklında")
            && is_kw(&rest[4], "tut")
        {
            let target = parse_ident(&rest[1])?;
            return Ok(Stmt {
                kind: StmtKind::FileRead { path, target },
                span,
            });
        }
        Err(perr(
            "K0270",
            span,
            "Dosya içeriğini nasıl saklayacağını anlayamadım. `\"notlar.txt\" dosyasını oku, içeriğini notlar olarak aklında tut.` yaz.",
        ))
    }

    fn dir_list_statement(&self, first: usize, last: usize, span: Span) -> PResult<Stmt> {
        let slice = &self.toks[first..=last];
        let Some(k_pos) = slice
            .iter()
            .position(|t| is_kw(t, "klasörünün") || is_kw(t, "klasörünü"))
        else {
            return Err(perr(
                "K0274",
                span,
                "Klasör listeleme biçimini anlayamadım. Örneğin `\"Belgeler\" klasörünün içindekileri listele, sonucu dosyalar olarak aklında tut.` yaz.",
            ));
        };
        if k_pos == 0 {
            return Err(perr(
                "K0274",
                span,
                "Listelenecek klasör yolunu belirtmedin.",
            ));
        }
        let path = parse_value(&slice[..k_pos], slice[k_pos].span)?;
        let mut idx = k_pos + 1;
        if idx < slice.len() && is_kw(&slice[idx], "içindekileri") {
            idx += 1;
        }
        if idx < slice.len() && is_kw(&slice[idx], "listele") {
            idx += 1;
        }
        if idx < slice.len() && matches!(slice[idx].kind, TokKind::Comma) {
            idx += 1;
        }
        let rest = &slice[idx..];
        let rest_no_prefix =
            if rest.len() == 5 && (is_kw(&rest[0], "sonucu") || is_kw(&rest[0], "listeyi")) {
                &rest[1..]
            } else {
                rest
            };
        if rest_no_prefix.len() == 4
            && is_kw(&rest_no_prefix[1], "olarak")
            && is_kw(&rest_no_prefix[2], "aklında")
            && is_kw(&rest_no_prefix[3], "tut")
        {
            let target = parse_ident(&rest_no_prefix[0])?;
            return Ok(Stmt {
                kind: StmtKind::DirList { path, target },
                span,
            });
        }
        Err(perr(
            "K0274",
            span,
            "Klasör listesini nasıl saklayacağını anlayamadım. `\"Belgeler\" klasörünün içindekileri listele, sonucu dosyalar olarak aklında tut.` yaz.",
        ))
    }

    fn file_copy_statement(&self, first: usize, last: usize, span: Span) -> PResult<Stmt> {
        let slice = &self.toks[first..last];
        let Some(dosya_pos) = slice
            .iter()
            .position(|t| is_kw(t, "dosyasını") || is_kw(t, "dosyayı"))
        else {
            return Err(perr(
                "K0275",
                span,
                "Dosya kopyalama biçimini anlayamadım. Örneğin `\"notlar.txt\" dosyasını \"yedek.txt\" konumuna kopyala.` yaz.",
            ));
        };
        if dosya_pos == 0 {
            return Err(perr(
                "K0275",
                span,
                "Kopyalanacak kaynak dosyayı belirtmedin.",
            ));
        }
        let src = parse_value(&slice[..dosya_pos], slice[dosya_pos].span)?;
        let dst_slice = &slice[dosya_pos + 1..];
        if dst_slice.len() >= 2
            && (is_kw(&dst_slice[dst_slice.len() - 1], "konumuna")
                || is_kw(&dst_slice[dst_slice.len() - 1], "dosyasına")
                || is_kw(&dst_slice[dst_slice.len() - 1], "konuma"))
        {
            let dst = parse_value(
                &dst_slice[..dst_slice.len() - 1],
                dst_slice[dst_slice.len() - 1].span,
            )?;
            return Ok(Stmt {
                kind: StmtKind::FileCopy { src, dst },
                span,
            });
        }
        Err(perr(
            "K0275",
            span,
            "Hedef dosya konumunu anlayamadım. Örneğin `\"notlar.txt\" dosyasını \"yedek.txt\" konumuna kopyala.` yaz.",
        ))
    }

    fn file_rename_statement(&self, first: usize, last: usize, span: Span) -> PResult<Stmt> {
        let slice = &self.toks[first..last];
        let Some(ad_pos) = slice.iter().position(|t| is_kw(t, "adını")) else {
            return Err(perr(
                "K0276",
                span,
                "Yeniden adlandırma biçimini anlayamadım. Örneğin `\"eski.txt\" dosyasının adını \"yeni.txt\" yap.` yaz.",
            ));
        };
        if ad_pos < 2
            || (!is_kw(&slice[ad_pos - 1], "dosyasının")
                && !is_kw(&slice[ad_pos - 1], "klasörünün"))
        {
            return Err(perr(
                "K0276",
                slice[ad_pos].span,
                "`adını` kelimesinden önce `dosyasının` veya `klasörünün` yazmalısın.",
            ));
        }
        let old = parse_value(&slice[..ad_pos - 1], slice[ad_pos - 1].span)?;
        let new = parse_value(&slice[ad_pos + 1..], slice[ad_pos].span)?;
        Ok(Stmt {
            kind: StmtKind::FileRename { old, new },
            span,
        })
    }

    fn func_call_statement(&self, first: usize, last: usize, span: Span) -> PResult<Stmt> {
        let slice = &self.toks[first..=last];
        let isini_pos = has_isini_func_call(slice)
            .ok_or_else(|| perr("K0262", span, "İş çağrısında `işini` sözcüğü eksik."))?;
        let (module, name, type_args) =
            if slice.get(1).is_some_and(|t| is_kw(t, "kütüphanesindeki")) {
                let (n, ta) = parse_type_name_and_args(&slice[2..isini_pos], span)?;
                (Some(parse_ident(&slice[0])?), n, ta)
            } else {
                let (n, ta) = parse_type_name_and_args(&slice[..isini_pos], span)?;
                (None, n, ta)
            };
        let arg_start = isini_pos + 1;
        // `[MODÜL kütüphanesindeki] AD işini [A1 ve A2 ile] yap[, sonucu X olarak aklında tut]`
        let Some(yap_pos) = slice.iter().position(|t| is_kw(t, "yap")) else {
            return Err(perr("K0262", span, "İş çağrısında `yap` kelimesi eksik."));
        };
        let mut args = Vec::new();
        let arg_part = &slice[arg_start..yap_pos];
        if !arg_part.is_empty() {
            let ile_pos = arg_part.len() - 1;
            if !is_kw(&arg_part[ile_pos], "ile") {
                return Err(perr(
                    "K0262",
                    arg_part[ile_pos].span,
                    "İş argümanlarından sonra `ile` yazmalısın. Örneğin `topla işini 10 ve 20 ile yap.`",
                ));
            }
            let raw_args = &arg_part[..ile_pos];
            if raw_args.is_empty() {
                return Err(perr(
                    "K0262",
                    arg_part[ile_pos].span,
                    "`ile` öncesinde argüman vermedin.",
                ));
            }
            // Parantez/köşeli parantez derinliği 0'daki `ve` bağlaçlarından böl
            let mut depth = 0i32;
            let mut start_i = 0;
            for (idx, tok) in raw_args.iter().enumerate() {
                match tok.kind {
                    TokKind::LParen | TokKind::LBracket => depth += 1,
                    TokKind::RParen | TokKind::RBracket => depth -= 1,
                    _ if depth == 0 && is_kw(tok, "ve") => {
                        if idx == start_i {
                            return Err(perr(
                                "K0262",
                                tok.span,
                                "Argüman listesinde eksik değer var.",
                            ));
                        }
                        args.push(parse_value(&raw_args[start_i..idx], tok.span)?);
                        start_i = idx + 1;
                    }
                    _ => {}
                }
            }
            if start_i >= raw_args.len() {
                return Err(perr(
                    "K0262",
                    arg_part[ile_pos].span,
                    "`ve` kelimesinden sonra bir argüman daha yazmalısın.",
                ));
            }
            args.push(parse_value(&raw_args[start_i..], arg_part[ile_pos].span)?);
        }

        let rest = &slice[yap_pos + 1..];
        let result_into = if rest.is_empty() {
            None
        } else {
            let mut r = rest;
            if matches!(r.first().map(|t| &t.kind), Some(TokKind::Comma)) {
                r = &r[1..];
            }
            if r.len() != 5
                || !is_kw(&r[0], "sonucu")
                || !is_kw(&r[2], "olarak")
                || !is_kw(&r[3], "aklında")
                || !is_kw(&r[4], "tut")
            {
                return Err(perr(
                    "K0263",
                    span,
                    "İş sonucunu kaydetme biçimini anlayamadım. `, sonucu toplam olarak aklında tut.` yaz.",
                ));
            }
            Some(parse_ident(&r[1])?)
        };

        Ok(Stmt {
            kind: StmtKind::FuncCall {
                module,
                name,
                type_args,
                args,
                result_into,
            },
            span,
        })
    }

    fn ask_statement(&self, first: usize, last: usize, span: Span) -> PResult<Stmt> {
        let slice = &self.toks[first..=last];
        // `... diye sor, cevabı AD olarak [biçim] aklında tut.`
        let Some(sor_pos) = slice.iter().position(|t| is_kw(t, "sor")) else {
            return Err(perr(
                "K0255",
                span,
                "`aklında tut.` kalıbını anlayamadım. Örneğin `\"Adın ne?\" diye sor, cevabı isim olarak aklında tut.` yaz.",
            ));
        };
        if sor_pos < 2 || !is_kw(&slice[sor_pos - 1], "diye") {
            return Err(perr(
                "K0255",
                slice[sor_pos].span,
                "`sor` kelimesinden önce `diye` yazmalısın: `\"Adın ne?\" diye sor, ...`.",
            ));
        }
        let prompt = parse_value(&slice[..sor_pos - 1], slice[sor_pos - 1].span)?;
        let mut idx = sor_pos + 1;
        if idx < slice.len() && matches!(slice[idx].kind, TokKind::Comma) {
            idx += 1;
        }
        let rest = &slice[idx..];
        // `cevabı AD olarak [...] aklında tut`
        if rest.len() < 5
            || !is_kw(&rest[0], "cevabı")
            || !is_kw(&rest[2], "olarak")
            || !is_kw(&rest[rest.len() - 2], "aklında")
            || !is_kw(&rest[rest.len() - 1], "tut")
        {
            return Err(perr(
                "K0255",
                span,
                "Cevabı kaydetme biçimini anlayamadım. `cevabı isim olarak aklında tut.` veya `cevabı yaş olarak tam sayı biçiminde aklında tut.` yaz.",
            ));
        }
        let target = parse_ident(&rest[1])?;
        let mid = &rest[3..rest.len() - 2];
        let kind = if mid.is_empty() {
            AskKind::Metin
        } else if mid.len() == 3
            && is_kw(&mid[0], "tam")
            && is_kw(&mid[1], "sayı")
            && is_kw(&mid[2], "biçiminde")
        {
            AskKind::Tam
        } else if mid.len() == 3
            && is_kw(&mid[0], "ondalıklı")
            && is_kw(&mid[1], "sayı")
            && is_kw(&mid[2], "biçiminde")
        {
            AskKind::Ondalik
        } else if (mid.len() == 2 && is_kw(&mid[0], "doğru-yanlış") && is_kw(&mid[1], "biçiminde"))
            || (mid.len() == 4
                && is_kw(&mid[0], "doğru")
                && is_kw(&mid[1], "veya")
                && is_kw(&mid[2], "yanlış")
                && is_kw(&mid[3], "biçiminde"))
        {
            AskKind::Mantik
        } else {
            return Err(perr(
                "K0256",
                mid[0].span,
                "Bu girdi türünü tanımıyorum. Kullanabileceklerin: `tam sayı biçiminde`, `ondalıklı sayı biçiminde` veya `doğru veya yanlış biçiminde`.",
            ));
        };
        Ok(Stmt {
            kind: StmtKind::Ask {
                prompt,
                target,
                kind,
            },
            span,
        })
    }

    fn adjust_statement(
        &self,
        first: usize,
        last: usize,
        span: Span,
        subtract: bool,
    ) -> PResult<Stmt> {
        let fiil = if subtract { "azalt" } else { "artır" };
        let tok = &self.toks[first];
        let target = match &tok.kind {
            TokKind::Word(w) => {
                let key = morph::ident_key(w);
                if is_reserved(&key) {
                    return Err(perr(
                        "K0206",
                        tok.span,
                        format!(
                            "`{w}` kelimesi KADİR'de özel bir anlam taşıyor; değişken adı olarak kullanamazsın."
                        ),
                    ));
                }
                WordRef::Word(Ident {
                    text: morph::normalize(w),
                    key,
                    span: tok.span,
                })
            }
            TokKind::WordSuffix { word, suffix } => {
                let key = morph::ident_key(word);
                if is_reserved(&key) {
                    return Err(perr(
                        "K0206",
                        tok.span,
                        format!(
                            "`{word}` kelimesi KADİR'de özel bir anlam taşıyor; değişken adı olarak kullanamazsın."
                        ),
                    ));
                }
                WordRef::Apostrophe {
                    word: Ident {
                        text: morph::normalize(word),
                        key,
                        span: tok.span,
                    },
                    suffix: suffix.clone(),
                    span: tok.span,
                }
            }
            _ => {
                return Err(perr(
                    "K0242",
                    tok.span,
                    format!(
                        "`{fiil}` cümlesi bir değişken adıyla başlamalı ama {} ile başlıyor. Örneğin `sayıyı 1 {fiil}.` yaz.",
                        describe(tok)
                    ),
                ));
            }
        };
        let body = &self.toks[first + 1..last];
        if body.is_empty() {
            let ad = match &target {
                WordRef::Word(id) => id.text.clone(),
                WordRef::Apostrophe { word, suffix, .. } => format!("{}'{}", word.text, suffix),
            };
            return Err(perr(
                "K0242",
                span,
                format!(
                    "`{ad}` {fiil}mamı söyledin ama ne kadar {fiil}acağımı belirtmedin. Örneğin `{ad} 1 {fiil}.` yazabilirsin."
                ),
            ));
        }
        let amount = parse_value(body, self.toks[last].span)?;
        Ok(Stmt {
            kind: StmtKind::Adjust {
                target,
                amount,
                subtract,
            },
            span,
        })
    }

    fn olsun_statement(&mut self, first: usize, last: usize, span: Span) -> PResult<Stmt> {
        // 1. `AD[İNDEX] [,] DEĞER olsun.`
        if matches!(self.toks[first].kind, TokKind::Word(_))
            && matches!(
                self.toks.get(first + 1).map(|t| &t.kind),
                Some(TokKind::LBracket)
            )
        {
            let target = parse_ident(&self.toks[first])?;
            let mut depth = 0i32;
            let mut close_idx = None;
            for (j, tok) in self.toks.iter().enumerate().take(last).skip(first + 1) {
                match tok.kind {
                    TokKind::LBracket => depth += 1,
                    TokKind::RBracket => {
                        depth -= 1;
                        if depth == 0 {
                            close_idx = Some(j);
                            break;
                        }
                    }
                    _ => {}
                }
            }
            let Some(close) = close_idx else {
                return Err(perr(
                    "K0251",
                    self.toks[first + 1].span,
                    "`[` açtın ama `]` ile kapatmadın.",
                ));
            };
            if close + 1 < last {
                let idx_toks = &self.toks[first + 2..close];
                if idx_toks.is_empty() {
                    return Err(perr(
                        "K0251",
                        self.toks[first + 1].span,
                        "`[]` içine bir sıra veya anahtar yazmalısın.",
                    ));
                }
                let index = parse_value(idx_toks, self.toks[close].span)?;
                let mut val_start = close + 1;
                if val_start < last && matches!(self.toks[val_start].kind, TokKind::Comma) {
                    val_start += 1;
                }
                let val_toks = &self.toks[val_start..last];
                if val_toks.is_empty() {
                    return Err(perr("K0209", span, "Yeni değeri belirtmedin."));
                }
                let value = parse_value(val_toks, self.toks[last].span)?;
                return Ok(Stmt {
                    kind: StmtKind::IndexAssign {
                        target,
                        index,
                        value,
                    },
                    span,
                });
            }
        }

        // 2. `AD(ilgi) SIRA elemanı [,] DEĞER olsun.`
        if let Some(el_pos) = (first + 1..last).find(|&j| is_kw(&self.toks[j], "elemanı")) {
            let target = parse_word_ref(&self.toks[first])?;
            let idx_toks = &self.toks[first + 1..el_pos];
            if idx_toks.is_empty() {
                return Err(perr(
                    "K0252",
                    span,
                    "Kaçıncı elemanı değiştireceğini belirtmedin. Örneğin `meyvelerin 2'nci elemanı \"kiraz\" olsun.`",
                ));
            }
            let index = parse_ordinal_or_expr(idx_toks, self.toks[el_pos].span)?;
            let mut val_start = el_pos + 1;
            if val_start < last && matches!(self.toks[val_start].kind, TokKind::Comma) {
                val_start += 1;
            }
            let val_toks = &self.toks[val_start..last];
            if val_toks.is_empty() {
                return Err(perr("K0209", span, "Yeni değeri belirtmedin."));
            }
            let value = parse_value(val_toks, self.toks[last].span)?;
            return Ok(Stmt {
                kind: StmtKind::ListSetAt {
                    target,
                    index,
                    value,
                },
                span,
            });
        }

        self.define_statement(first, last, span)
    }

    fn define_statement(&mut self, first: usize, last: usize, span: Span) -> PResult<Stmt> {
        let mut cursor = first;
        let mut is_const = false;
        let mut has_mut_kw = false;
        let mut leading_update = false;
        if cursor + 1 < last && is_kw(&self.toks[cursor], "sabit") {
            is_const = true;
            has_mut_kw = true;
            cursor += 1;
        } else if cursor + 1 < last && is_kw(&self.toks[cursor], "değişken") {
            has_mut_kw = true;
            cursor += 1;
        } else if cursor + 1 < last && is_kw(&self.toks[cursor], "artık") {
            leading_update = true;
            cursor += 1;
        }
        let name_tok = &self.toks[cursor];
        // Kayıt alanı güncelleme: `kadir'in [adresinin ...] yaşı artık 26 olsun.`
        if let TokKind::WordSuffix { suffix, .. } = &name_tok.kind
            && is_genitive_suffix(suffix)
            && let Some(artik_pos) = self.toks[first..last]
                .iter()
                .position(|t| is_kw(t, "artık"))
            && artik_pos >= 2
        {
            let target = parse_word_ref(name_tok)?;
            let mut chain = Vec::new();
            for t in &self.toks[first + 1..first + artik_pos] {
                chain.push(parse_word_ref(t)?);
            }
            let body = &self.toks[first + artik_pos + 1..last];
            if body.is_empty() {
                return Err(perr(
                    "K0209",
                    span,
                    "Alan güncellemesinde `artık` sonrasında yeni değeri yazmalısın.",
                ));
            }
            let value = parse_value(body, self.toks[last].span)?;
            return Ok(Stmt {
                kind: StmtKind::FieldUpdate {
                    target,
                    chain,
                    value,
                },
                span,
            });
        }
        let name = match &name_tok.kind {
            TokKind::Word(w) => {
                let key = morph::ident_key(w);
                if is_reserved(&key) {
                    return Err(perr(
                        "K0206",
                        name_tok.span,
                        format!(
                            "`{w}` kelimesi KADİR'de özel bir anlam taşıyor; değişken adı olarak kullanamazsın."
                        ),
                    ));
                }
                Ident {
                    text: morph::normalize(w),
                    key,
                    span: name_tok.span,
                }
            }
            TokKind::WordSuffix { word, suffix } => {
                return Err(perr(
                    "K0207",
                    name_tok.span,
                    format!(
                        "Değişken tanımlarken ad yalın olmalı; `{word}'{suffix}` ek almış. Adı `{word}` olarak yaz."
                    ),
                ));
            }
            _ => {
                return Err(perr(
                    "K0208",
                    name_tok.span,
                    format!(
                        "`olsun` cümlesi bir değişken adıyla başlamalı ama {} ile başlıyor. Örneğin `yaş 20 olsun.` yaz.",
                        describe(name_tok)
                    ),
                ));
            }
        };
        let mut i = cursor + 1;
        if i < last && matches!(self.toks[i].kind, TokKind::Comma) {
            i += 1;
        }
        let mut is_update = leading_update;
        if i < last && is_kw(&self.toks[i], "artık") {
            if has_mut_kw {
                return Err(perr(
                    "K0208",
                    self.toks[i].span,
                    "Yeni tanımlamada `artık` kullanamazsın; güncelleme için `ad artık değer olsun.` yaz.",
                ));
            }
            is_update = true;
            i += 1;
            if i < last && matches!(self.toks[i].kind, TokKind::Comma) {
                i += 1;
            }
        }
        let body = &self.toks[i..last];
        if body.is_empty() {
            return Err(perr(
                "K0209",
                span,
                format!(
                    "`{}` için bir değer belirtmedin. Örneğin `{} 20 olsun.` yaz.",
                    name.text, name.text
                ),
            ));
        }
        let value = parse_value(body, self.toks[last].span)?;
        let kind = if is_update {
            StmtKind::Update { name, value }
        } else {
            StmtKind::Define {
                name,
                value,
                is_const,
            }
        };
        Ok(Stmt { kind, span })
    }

    fn module_use_statement(&self, first: usize, last: usize, span: Span) -> PResult<Stmt> {
        let (path_slice, alias_tok) = if last >= first + 4
            && is_kw(&self.toks[last - 1], "olarak")
            && is_kw(&self.toks[last - 3], "kütüphanesini")
        {
            (&self.toks[first..last - 3], Some(&self.toks[last - 2]))
        } else {
            (&self.toks[first..last - 1], None)
        };
        if path_slice.is_empty() {
            return Err(perr(
                "K0301",
                span,
                "Modül adı eksik. Örneğin `matematik kütüphanesini kullan.` yaz.",
            ));
        }
        if path_slice.len() == 1
            && let TokKind::Str(s) = &path_slice[0].kind
        {
            if s.trim().is_empty() {
                return Err(perr("K0301", path_slice[0].span, "Paket yolu boş olamaz."));
            }
            let Some(a_tok) = alias_tok else {
                return Err(perr(
                    "K0301",
                    span,
                    format!(
                        "Tırnaklı kütüphane kullanımında takma ad vermelisin. Örneğin `\"{s}\" kütüphanesini mat olarak kullan.` yaz."
                    ),
                ));
            };
            let name = parse_ident(a_tok)?;
            return Ok(Stmt {
                kind: StmtKind::ModuleUse {
                    path: s.clone(),
                    name,
                    quoted: true,
                },
                span,
            });
        }
        let mut path = String::new();
        let mut last_ident: Option<Ident> = None;
        for (idx, tok) in path_slice.iter().enumerate() {
            if idx % 2 == 0 {
                let id = parse_ident(tok)?;
                path.push_str(&id.text);
                last_ident = Some(id);
            } else if matches!(tok.kind, TokKind::Slash) {
                path.push('/');
            } else {
                return Err(perr(
                    "K0301",
                    tok.span,
                    "Modül yolunu `matematik` veya `araçlar/dosyalar` biçiminde yazmalısın; tireli paket adlarını tırnak içinde ve takma adla (`\"ornek-matematik\" kütüphanesini mat olarak kullan.`) yaz.",
                ));
            }
        }
        let name = if let Some(a_tok) = alias_tok {
            parse_ident(a_tok)?
        } else {
            let Some(li) = last_ident else {
                return Err(perr("K0301", span, "Modül adı geçersiz."));
            };
            li
        };
        if path.ends_with('/') {
            return Err(perr("K0301", span, "Modül yolu `/` ile bitemez."));
        }
        Ok(Stmt {
            kind: StmtKind::ModuleUse {
                path,
                name,
                quoted: false,
            },
            span,
        })
    }

    fn parse_record_def_fields(&mut self, open_span: Span) -> Vec<RecordFieldDef> {
        let mut fields = Vec::new();
        loop {
            if self.at_eof() || is_kw(self.peek(), "tamamdır") {
                break;
            }
            let Some(term) = self.find_terminator(self.pos) else {
                self.diags.push(perr(
                    "K0297",
                    self.peek().span,
                    "Tür alanı tanımı `.` ile bitmelidir. Örneğin `ad metin türünde olsun.`",
                ));
                break;
            };
            if !matches!(self.toks[term].kind, TokKind::Dot) {
                self.diags.push(perr(
                    "K0297",
                    self.toks[term].span,
                    "Tür alanı tanımı `.` ile bitmelidir.",
                ));
                self.pos = term + 1;
                continue;
            }
            let slice = &self.toks[self.pos..term];
            let fspan = self.toks[self.pos].span.to(self.toks[term].span);
            self.pos = term + 1;
            if slice.len() < 4
                || !is_kw(&slice[slice.len() - 2], "türünde")
                || !is_kw(&slice[slice.len() - 1], "olsun")
            {
                self.diags.push(perr(
                    "K0297",
                    fspan,
                    "Tür alanı tanımını anlayamadım. Örneğin `yaş tam sayı türünde olsun.` yaz.",
                ));
                continue;
            }
            let name = match parse_ident(&slice[0]) {
                Ok(id) => id,
                Err(d) => {
                    self.diags.push(d);
                    continue;
                }
            };
            match parse_type_expr(&slice[1..slice.len() - 2], fspan) {
                Ok(ty) => fields.push(RecordFieldDef {
                    name,
                    ty,
                    span: fspan,
                }),
                Err(d) => self.diags.push(d),
            }
        }
        if fields.is_empty() && self.diags.is_empty() {
            self.diags.push(perr(
                "K0297",
                open_span,
                "Tür tanımında en az bir alan bulunmalıdır.",
            ));
        }
        fields
    }

    fn try_parse_enum_create_header(
        &self,
        slice: &[Token],
    ) -> Option<(Ident, Option<Ident>, Ident, Ident)> {
        let n = slice.len();
        if n < 5 || !is_kw(&slice[n - 1], "oluştur") || !is_kw(&slice[n - 2], "durumunu") {
            return None;
        }
        let var = parse_ident(&slice[0]).ok()?;
        let mut idx = 1;
        if idx < n && matches!(slice[idx].kind, TokKind::Comma) {
            idx += 1;
        }
        if idx + 1 < n && is_kw(&slice[idx], "diye") && is_kw(&slice[idx + 1], "bir") {
            idx += 2;
        }
        let mut module = None;
        if idx + 2 < n - 2 && is_kw(&slice[idx + 1], "kütüphanesindeki") {
            module = Some(parse_ident(&slice[idx]).ok()?);
            idx += 2;
        }
        if idx + 2 != n - 2 {
            return None;
        }
        let enum_tok = &slice[idx];
        let enum_type = match &enum_tok.kind {
            TokKind::WordSuffix { word, suffix } if is_genitive_suffix(suffix) => Ident {
                text: morph::normalize(word),
                key: morph::ident_key(word),
                span: enum_tok.span,
            },
            _ => return None,
        };
        let variant = parse_variant_ident(&slice[idx + 1]).ok()?;
        Some((var, module, enum_type, variant))
    }

    fn try_list_higher_order_statement(
        &self,
        first: usize,
        last: usize,
        span: Span,
    ) -> Option<PResult<Stmt>> {
        // `LİSTEYİ [INIT başlangıcıyla] CLOSURE ile süz|dönüştür|katla, sonucu AD olarak aklında tut.`
        let mut depth = 0i32;
        let mut comma_pos = None;
        for (i, tok) in self.toks.iter().enumerate().take(last + 1).skip(first) {
            match tok.kind {
                TokKind::LParen | TokKind::LBracket => depth += 1,
                TokKind::RParen | TokKind::RBracket => depth = (depth - 1).max(0),
                TokKind::Comma if depth == 0 => comma_pos = Some(i),
                _ => {}
            }
        }
        let cp = comma_pos?;
        let tail = &self.toks[cp + 1..=last];
        if tail.len() != 5
            || !is_kw(&tail[0], "sonucu")
            || !is_kw(&tail[2], "olarak")
            || !is_kw(&tail[3], "aklında")
            || !is_kw(&tail[4], "tut")
        {
            return None;
        }
        if cp <= first + 2 {
            return None;
        }
        let verb_tok = &self.toks[cp - 1];
        let is_filter = is_kw(verb_tok, "süz");
        let is_map = is_kw(verb_tok, "dönüştür");
        let is_fold = is_kw(verb_tok, "katla");
        if !is_filter && !is_map && !is_fold {
            return None;
        }
        let result_var = match parse_ident(&tail[1]) {
            Ok(id) => id,
            Err(e) => return Some(Err(e)),
        };
        let target = match parse_word_ref(&self.toks[first]) {
            Ok(w) => w,
            Err(e) => return Some(Err(e)),
        };
        // Sondaki `ile` anahtarını derinlik 0'da bul
        let mut depth = 0i32;
        let mut ile_pos = None;
        for (i, tok) in self.toks.iter().enumerate().take(cp - 1).skip(first + 1) {
            match tok.kind {
                TokKind::LParen | TokKind::LBracket => depth += 1,
                TokKind::RParen | TokKind::RBracket => depth = (depth - 1).max(0),
                TokKind::Word(_) if depth == 0 && is_kw(tok, "ile") => ile_pos = Some(i),
                _ => {}
            }
        }
        let Some(ip) = ile_pos else {
            return Some(Err(perr(
                "K0291",
                verb_tok.span,
                "`süz` / `dönüştür` / `katla` öncesinde `ile` yazmalısın.",
            )));
        };

        if is_fold {
            let mut depth = 0i32;
            let mut bas_pos = None;
            for (i, tok) in self.toks.iter().enumerate().take(ip).skip(first + 1) {
                match tok.kind {
                    TokKind::LParen | TokKind::LBracket => depth += 1,
                    TokKind::RParen | TokKind::RBracket => depth = (depth - 1).max(0),
                    TokKind::Word(_) if depth == 0 && is_kw(tok, "başlangıcıyla") => {
                        bas_pos = Some(i);
                        break;
                    }
                    _ => {}
                }
            }
            let Some(bp) = bas_pos else {
                return Some(Err(perr(
                    "K0291",
                    verb_tok.span,
                    "`katla` için başlangıç değerini `<değer> başlangıcıyla` şeklinde belirtmelisin.",
                )));
            };
            let init = match parse_value(&self.toks[first + 1..bp], self.toks[bp].span) {
                Ok(v) => v,
                Err(e) => return Some(Err(e)),
            };
            let folder = match parse_value(&self.toks[bp + 1..ip], self.toks[ip].span) {
                Ok(v) => v,
                Err(e) => return Some(Err(e)),
            };
            return Some(Ok(Stmt {
                kind: StmtKind::ListFold {
                    target,
                    init,
                    folder,
                    result_var,
                },
                span,
            }));
        }

        let fn_expr = match parse_value(&self.toks[first + 1..ip], self.toks[ip].span) {
            Ok(v) => v,
            Err(e) => return Some(Err(e)),
        };
        let kind = if is_filter {
            StmtKind::ListFilter {
                target,
                pred: fn_expr,
                result_var,
            }
        } else {
            StmtKind::ListMap {
                target,
                mapper: fn_expr,
                result_var,
            }
        };
        Some(Ok(Stmt { kind, span }))
    }

    fn find_fat_arrow_head(&self, from: usize) -> Option<usize> {
        let mut depth = 0i32;
        for (i, tok) in self.toks.iter().enumerate().skip(from) {
            match &tok.kind {
                TokKind::LParen | TokKind::LBracket => depth += 1,
                TokKind::RParen | TokKind::RBracket => depth = (depth - 1).max(0),
                TokKind::FatArrow if depth == 0 => return Some(i),
                TokKind::Dot | TokKind::Colon | TokKind::Question | TokKind::Eof if depth == 0 => {
                    return None;
                }
                TokKind::Word(w) if depth == 0 && morph::ident_key(w) == "tamamdır" => {
                    return None;
                }
                _ => {}
            }
        }
        None
    }

    fn parse_match_arms(&mut self, open_span: Span) -> Vec<MatchArm> {
        let mut arms = Vec::new();
        while !self.at_eof() {
            if is_kw(self.peek(), "tamamdır") {
                break;
            }
            let Some(arrow_idx) = self.find_fat_arrow_head(self.pos) else {
                self.diags.push(perr(
                    "K0299",
                    self.peek().span,
                    "`eşle:` bloğunda her kol `DESEN =>` ile başlamalıdır (ör. `Şekil::Nokta =>` veya `_ =>`).",
                ));
                self.skip_block_body();
                break;
            };
            let pat_slice = &self.toks[self.pos..arrow_idx];
            let pat_span = if pat_slice.is_empty() {
                self.toks[arrow_idx].span
            } else {
                pat_slice[0].span.to(pat_slice[pat_slice.len() - 1].span)
            };
            let pattern = match parse_pattern(pat_slice, pat_span) {
                Ok(p) => p,
                Err(d) => {
                    self.diags.push(d);
                    self.pos = arrow_idx + 1;
                    while !self.at_eof()
                        && !is_kw(self.peek(), "tamamdır")
                        && self.find_fat_arrow_head(self.pos).is_none()
                    {
                        self.pos += 1;
                    }
                    continue;
                }
            };
            self.pos = arrow_idx + 1;
            let mut body = Vec::new();
            while !self.at_eof() && !is_kw(self.peek(), "tamamdır") {
                if self.find_fat_arrow_head(self.pos).is_some() {
                    break;
                }
                if let Some(s) = self.statement() {
                    body.push(s);
                }
            }
            if body.is_empty() {
                self.diags.push(perr(
                    "K0299",
                    pat_span,
                    "Eşleştirme kolunun gövdesi boş olamaz; `=>` sonrasında en az bir cümle yaz.",
                ));
            }
            let end_sp = body.last().map(|s| s.span).unwrap_or(pat_span);
            arms.push(MatchArm {
                pattern,
                body,
                span: pat_span.to(end_sp),
            });
        }
        if arms.is_empty() {
            self.diags.push(perr(
                "K0299",
                open_span,
                "Bir `eşle:` bloğu en az bir eşleştirme kolu içermelidir.",
            ));
        }
        arms
    }

    fn parse_enum_def_variants(&mut self, open_span: Span) -> Vec<EnumVariantDef> {
        let mut variants = Vec::new();
        while !self.at_eof() {
            let t = self.peek().clone();
            if let TokKind::Word(ref w) = t.kind
                && morph::ident_key(w) == "tamamdır"
            {
                break;
            }
            let v_name = match parse_ident(&t) {
                Ok(id) => id,
                Err(d) => {
                    self.diags.push(d);
                    self.pos += 1;
                    continue;
                }
            };
            self.pos += 1;
            let mut fields = Vec::new();
            let mut end_sp = v_name.span;
            if matches!(self.peek().kind, TokKind::LParen) {
                let lp_sp = self.peek().span;
                self.pos += 1;
                while !self.at_eof() && !matches!(self.peek().kind, TokKind::RParen) {
                    let f_tok = self.peek().clone();
                    let f_name = match parse_ident(&f_tok) {
                        Ok(id) => id,
                        Err(d) => {
                            self.diags.push(d);
                            self.pos += 1;
                            break;
                        }
                    };
                    self.pos += 1;
                    if !matches!(self.peek().kind, TokKind::Colon) {
                        self.diags.push(perr(
                            "K0281",
                            self.peek().span,
                            format!(
                                "`{}` alanı için `:` ile tür belirtmelisin. Örneğin `{}: tam sayı`.",
                                f_name.text, f_name.text
                            ),
                        ));
                        break;
                    }
                    self.pos += 1;
                    let ty_start = self.pos;
                    while !self.at_eof()
                        && !matches!(self.peek().kind, TokKind::Comma | TokKind::RParen)
                    {
                        self.pos += 1;
                    }
                    let ty_slice = &self.toks[ty_start..self.pos];
                    if ty_slice.is_empty() {
                        self.diags.push(perr(
                            "K0282",
                            f_name.span,
                            format!("`{}` alanının türünü belirtmedin.", f_name.text),
                        ));
                    } else {
                        match parse_type_expr(ty_slice, f_name.span) {
                            Ok(ty) => fields.push(RecordFieldDef {
                                span: f_name.span.to(ty_slice.last().unwrap().span),
                                name: f_name,
                                ty,
                            }),
                            Err(d) => self.diags.push(d),
                        }
                    }
                    if matches!(self.peek().kind, TokKind::Comma) {
                        self.pos += 1;
                    }
                }
                if matches!(self.peek().kind, TokKind::RParen) {
                    end_sp = self.peek().span;
                    self.pos += 1;
                } else {
                    self.diags.push(perr(
                        "K0283",
                        lp_sp,
                        "Durum alanları listesini `)` ile kapatmalısın.",
                    ));
                }
            }
            variants.push(EnumVariantDef {
                span: v_name.span.to(end_sp),
                name: v_name,
                fields,
            });
        }
        if variants.is_empty() {
            self.diags.push(perr(
                "K0280",
                open_span,
                "Bir `durum` tanımı en az bir durum içermelidir.",
            ));
        }
        variants
    }

    fn parse_record_fields_block(&mut self, open_span: Span) -> Vec<RecordFieldInit> {
        let mut fields = Vec::new();
        loop {
            if self.at_eof() || is_kw(self.peek(), "tamamdır") {
                break;
            }
            let Some(term) = self.find_terminator(self.pos) else {
                self.diags.push(perr(
                    "K0298",
                    self.peek().span,
                    "Kayıt alanı ataması `.` veya `:` ile bitmelidir.",
                ));
                break;
            };
            let slice_start = self.pos;
            let fspan = self.toks[slice_start].span.to(self.toks[term].span);
            if matches!(self.toks[term].kind, TokKind::Colon) {
                // İç içe kayıt oluşturma: `ALAN diye [bir | MODÜL kütüphanesindeki] TÜR oluştur:`
                let slice = &self.toks[slice_start..term];
                self.pos = term + 1;
                if slice.len() >= 5
                    && is_kw(&slice[1], "diye")
                    && is_kw(&slice[slice.len() - 1], "oluştur")
                {
                    let field_ref = match parse_word_ref(&slice[0]) {
                        Ok(w) => w,
                        Err(d) => {
                            self.diags.push(d);
                            self.skip_block_body();
                            continue;
                        }
                    };
                    let (module, record_type) = if is_kw(&slice[2], "bir") && slice.len() == 5 {
                        match parse_ident(&slice[3]) {
                            Ok(rt) => (None, rt),
                            Err(d) => {
                                self.diags.push(d);
                                self.skip_block_body();
                                continue;
                            }
                        }
                    } else if slice.len() == 6 && is_kw(&slice[3], "kütüphanesindeki") {
                        match (parse_ident(&slice[2]), parse_ident(&slice[4])) {
                            (Ok(m), Ok(rt)) => (Some(m), rt),
                            (Err(d), _) | (_, Err(d)) => {
                                self.diags.push(d);
                                self.skip_block_body();
                                continue;
                            }
                        }
                    } else {
                        self.diags.push(perr(
                            "K0298",
                            fspan,
                            "İç içe kayıt oluşturma başlığını anlayamadım.",
                        ));
                        self.skip_block_body();
                        continue;
                    };
                    let nested_fields = self.parse_record_fields_block(fspan);
                    let end_sp = self.expect_tamamdir(fspan);
                    fields.push(RecordFieldInit {
                        field_ref,
                        value: RecordFieldInitValue::Nested {
                            module,
                            record_type,
                            fields: nested_fields,
                        },
                        span: fspan.to(end_sp),
                    });
                } else {
                    self.diags.push(perr(
                        "K0298",
                        fspan,
                        "Kayıt içinde beklenmeyen blok açılışı.",
                    ));
                    self.skip_block_body();
                }
                continue;
            }
            if !matches!(self.toks[term].kind, TokKind::Dot) {
                self.diags.push(perr(
                    "K0298",
                    self.toks[term].span,
                    "Kayıt alanı ataması `.` ile bitmelidir.",
                ));
                self.pos = term + 1;
                continue;
            }
            let slice = &self.toks[slice_start..term];
            self.pos = term + 1;
            if slice.len() < 3 || !is_kw(&slice[slice.len() - 1], "olsun") {
                self.diags.push(perr(
                    "K0298",
                    fspan,
                    "Kayıt alanı ataması `olsun.` ile bitmelidir. Örneğin `adı \"Kadir\" olsun.`",
                ));
                continue;
            }
            let field_ref = match parse_word_ref(&slice[0]) {
                Ok(w) => w,
                Err(d) => {
                    self.diags.push(d);
                    continue;
                }
            };
            let mut val_start = 1usize;
            if val_start < slice.len() - 1 && matches!(slice[val_start].kind, TokKind::Comma) {
                val_start += 1;
            }
            let val_toks = &slice[val_start..slice.len() - 1];
            if val_toks.is_empty() {
                self.diags.push(perr("K0298", fspan, "Alan değeri eksik."));
                continue;
            }
            match parse_value(val_toks, self.toks[term].span) {
                Ok(expr) => fields.push(RecordFieldInit {
                    field_ref,
                    value: RecordFieldInitValue::Expr(expr),
                    span: fspan,
                }),
                Err(d) => self.diags.push(d),
            }
        }
        let _ = open_span;
        fields
    }

    // -----------------------------------------------------------------------
    // Koşul zinciri
    // -----------------------------------------------------------------------

    fn if_statement(&mut self) -> Option<Stmt> {
        let open_span = self.peek().span;
        let mut arms: Vec<IfArm> = Vec::new();
        let mut otherwise = None;
        let mut first_arm = true;
        loop {
            // pos: koşulun ilk sözcüğünde
            let arm_start = self.peek().span;
            let Some(q) = self
                .find_terminator(self.pos)
                .filter(|&q| matches!(self.toks[q].kind, TokKind::Question))
            else {
                self.diags.push(perr(
                    "K0210",
                    arm_start,
                    "`yoksa` dedin ama bir koşul vermedin. `yoksa yaş 13'ten büyük mü? öyleyse:` gibi yazmalısın. Koşulsuz kol için `değilse:` kullan.",
                ));
                self.skip_block_body();
                return None;
            };
            let cond_toks = &self.toks[self.pos..q];
            let cond = parse_condition(cond_toks, self.toks[q].span).unwrap_or_else(|d| {
                self.diags.push(d);
                Expr {
                    kind: ExprKind::Bool(false),
                    span: arm_start,
                }
            });
            self.pos = q + 1;
            // `öyleyse :`
            let ok_oy = is_kw(self.peek(), "öyleyse");
            if ok_oy {
                self.pos += 1;
                if matches!(self.peek().kind, TokKind::Colon) {
                    self.pos += 1;
                } else {
                    let s = self.peek().span;
                    self.diags.push(perr(
                        "K0211",
                        s,
                        "`öyleyse` kelimesinden sonra iki nokta (`:`) koymalısın.",
                    ));
                }
            } else {
                let s = self.toks[q].span;
                self.diags.push(perr("K0212", s, "Koşuldan sonra `öyleyse:` yazmalısın. Örneğin `yaş 18'den büyük mü? öyleyse:`."));
            }
            let body = self.block();
            let arm_span = arm_start.to(self.toks[self.pos.saturating_sub(1)].span);
            arms.push(IfArm {
                cond,
                body,
                span: arm_span,
            });
            let _ = first_arm;
            first_arm = false;

            if is_kw(self.peek(), "yoksa") {
                self.pos += 1;
                continue;
            }
            break;
        }
        if is_kw(self.peek(), "değilse") {
            self.pos += 1;
            if matches!(self.peek().kind, TokKind::Colon) {
                self.pos += 1;
            } else {
                let s = self.peek().span;
                self.diags.push(perr(
                    "K0213",
                    s,
                    "`değilse` kelimesinden sonra iki nokta (`:`) koymalısın.",
                ));
            }
            otherwise = Some(self.block());
            for kw in ["yoksa", "değilse"] {
                if is_kw(self.peek(), kw) {
                    let s = self.peek().span;
                    self.diags.push(perr("K0214", s, format!("`değilse:` bölümünden sonra `{kw}` gelemez. Her koşul zincirinde en fazla bir `değilse:` olur ve en sonda durur.")));
                    self.pos += 1;
                    if matches!(self.peek().kind, TokKind::Colon) {
                        self.pos += 1;
                    }
                    let _ = self.block();
                }
            }
        }
        // `tamamdır.`
        let mut end_span = self.toks[self.pos.saturating_sub(1)].span;
        if is_kw(self.peek(), "tamamdır") {
            end_span = self.peek().span;
            self.pos += 1;
            if matches!(self.peek().kind, TokKind::Dot) {
                end_span = self.peek().span;
                self.pos += 1;
            } else {
                let s = self.peek().span;
                self.diags.push(perr(
                    "K0215",
                    s,
                    "`tamamdır` kelimesinden sonra nokta (`.`) koymalısın: `tamamdır.`",
                ));
            }
        } else {
            self.diags.push(perr(
                "K0216",
                open_span,
                "Bu işlemin nerede biteceğini anlayamadım. Açtığın bölümü `tamamdır.` ile kapatmalısın.",
            ));
        }
        Some(Stmt {
            kind: StmtKind::If { arms, otherwise },
            span: open_span.to(end_span),
        })
    }

    fn block(&mut self) -> Vec<Stmt> {
        let mut out = Vec::new();
        loop {
            if self.at_eof() {
                break;
            }
            let t = self.peek();
            if is_kw(t, "tamamdır")
                || is_kw(t, "yoksa")
                || is_kw(t, "değilse")
                || (is_kw(t, "bir")
                    && self
                        .toks
                        .get(self.pos + 1)
                        .is_some_and(|n| is_kw(n, "hata"))
                    && self
                        .toks
                        .get(self.pos + 2)
                        .is_some_and(|n| is_kw(n, "çıkarsa")))
            {
                break;
            }
            if let Some(s) = self.statement() {
                out.push(s);
            }
        }
        out
    }
}

// ===========================================================================
// Koşul ve ifade ayrıştırma (belirli bir token dilimi üzerinde)
// ===========================================================================

/// `?` öncesi koşul: sonda soru eki olmalı ve önceki sözcüğe uymalı.
fn parse_condition(toks: &[Token], question: Span) -> PResult<Expr> {
    let Some(particle) = toks.last() else {
        return Err(perr(
            "K0220",
            question,
            "`?` işaretinden önce bir koşul yazmalısın. Örneğin `yaş 18'den büyük mü?`.",
        ));
    };
    let pk = key_of(particle).filter(|k| morph::is_question_particle(k));
    let Some(pk) = pk else {
        return Err(perr(
            "K0221",
            particle.span,
            "Koşul sorusu bir soru ekiyle (mi, mı, mu, mü) bitmeli. Örneğin `yaş 18'den büyük mü?`.",
        ));
    };
    if toks.len() < 2 {
        return Err(perr(
            "K0220",
            particle.span,
            "Soru ekinden önce bir koşul yazmalısın.",
        ));
    }
    let prev = &toks[toks.len() - 2];
    let reading_word: Option<(String, String)> = match &prev.kind {
        TokKind::Word(w) => {
            // Rakamla biten adlarda okunuş: sondaki rakamlar sayı gibi okunur (oyuncu1 → "bir").
            let digits: String = w
                .chars()
                .rev()
                .take_while(|c| c.is_ascii_digit())
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
            if !digits.is_empty() {
                morph::number_last_word(&digits).map(|r| (r.to_string(), w.clone()))
            } else {
                Some((w.clone(), w.clone()))
            }
        }
        TokKind::Number { text, suffix: None } => {
            let reading = match text.split_once('.') {
                Some((_, frac)) => morph::decimal_last_word(frac),
                None => morph::number_last_word(text),
            };
            reading.map(|r| (r.to_string(), text.clone()))
        }
        _ => None,
    };
    let Some((reading, shown)) = reading_word else {
        return Err(perr(
            "K0222",
            particle.span,
            "Soru eki bir sözcükten ya da sayıdan hemen sonra gelmeli (`büyük mü?`). Bu yüzden önceki öğeye göre ek seçemedim.",
        ));
    };
    let Some(expected) = morph::expected_question_particle(&reading) else {
        return Err(perr(
            "K0222",
            particle.span,
            format!("`{shown}` içinde ünlü bulamadım; soru ekinin uyumunu belirleyemedim."),
        ));
    };
    if pk != expected {
        return Err(perr(
            "K0223",
            particle.span,
            format!("Burada \"{shown} {expected}?\" yazmalısın. Soru eki, kendisinden önceki kelimenin son ünlüsüne uymalı."),
        ).with_help(format!("`{} {}` yerine `{shown} {expected}` yaz.", shown, key_of(particle).unwrap())));
    }
    let body = &toks[..toks.len() - 1];
    let mut ep = ExprParser {
        t: body,
        i: 0,
        end_span: particle.span,
        warnings: Vec::new(),
    };
    let e = ep.cond_or(true)?;
    ep.expect_end("koşul")?;
    Ok(e)
}

/// `olduğu sürece` öncesi koşul (soru eki yok).
fn parse_while_condition(toks: &[Token], end_span: Span) -> PResult<Expr> {
    if toks.is_empty() {
        return Err(perr(
            "K0244",
            end_span,
            "`olduğu sürece` öncesinde bir koşul yazmalısın. Örneğin `sayı 10'dan küçük olduğu sürece şunu yap:`.",
        ));
    }
    let mut ep = ExprParser {
        t: toks,
        i: 0,
        end_span,
        warnings: Vec::new(),
    };
    let e = ep.cond_or(true)?;
    ep.expect_end("koşul")?;
    Ok(e)
}

/// `de` / `olsun` cümlelerinin değeri: tüm dilimi tüketmeli.
fn parse_value(toks: &[Token], end_span: Span) -> PResult<Expr> {
    let mut ep = ExprParser {
        t: toks,
        i: 0,
        end_span,
        warnings: Vec::new(),
    };
    let e = ep.cond_or(false)?;
    ep.expect_end("ifade")?;
    Ok(e)
}

struct ExprParser<'a> {
    t: &'a [Token],
    i: usize,
    end_span: Span,
    #[allow(dead_code)]
    warnings: Vec<Diagnostic>,
}

fn mk(kind: ExprKind, span: Span) -> Expr {
    Expr { kind, span }
}

impl<'a> ExprParser<'a> {
    fn peek(&self) -> Option<&'a Token> {
        self.t.get(self.i)
    }

    #[allow(clippy::type_complexity)]
    fn try_parse_enum_init_head(
        &self,
        start: usize,
    ) -> Option<(Option<Ident>, Ident, Vec<TypeExpr>, Ident, usize)> {
        let first_id = parse_ident(self.t.get(start)?).ok()?;
        let mut idx = start + 1;
        let (module, enum_type) =
            if matches!(self.t.get(idx).map(|x| &x.kind), Some(TokKind::ColonColon))
                && matches!(
                    self.t.get(idx + 2).map(|x| &x.kind),
                    Some(TokKind::ColonColon | TokKind::LBracket)
                )
            {
                let second_id = parse_ident(self.t.get(idx + 1)?).ok()?;
                idx += 2;
                (Some(first_id), second_id)
            } else {
                (None, first_id)
            };
        let type_args = if matches!(self.t.get(idx).map(|x| &x.kind), Some(TokKind::LBracket)) {
            let mut depth = 0i32;
            let mut close_idx = None;
            for (k, tok) in self.t.iter().enumerate().skip(idx) {
                match tok.kind {
                    TokKind::LBracket => depth += 1,
                    TokKind::RBracket => {
                        depth -= 1;
                        if depth == 0 {
                            close_idx = Some(k);
                            break;
                        }
                    }
                    _ => {}
                }
            }
            let end_b = close_idx?;
            let sp = self.t[idx].span.to(self.t[end_b].span);
            let targs = parse_type_arg_list(&self.t[idx + 1..end_b], sp).ok()?;
            idx = end_b + 1;
            targs
        } else {
            Vec::new()
        };
        if !matches!(self.t.get(idx).map(|x| &x.kind), Some(TokKind::ColonColon)) {
            return None;
        }
        let variant = parse_variant_ident(self.t.get(idx + 1)?).ok()?;
        Some((module, enum_type, type_args, variant, idx + 2))
    }

    fn expect_end(&self, what: &str) -> PResult<()> {
        match self.peek() {
            None => Ok(()),
            Some(t) => Err(perr(
                "K0230",
                t.span,
                format!(
                    "Bu {what}nin {} kısmını anlayamadım. Cümle kalıbına uymayan fazladan bir öğe var.",
                    describe(t)
                ),
            )),
        }
    }

    fn peek_kw(&self, kw: &str) -> bool {
        self.peek().is_some_and(|t| is_kw(t, kw))
    }

    // --- mantıksal ---------------------------------------------------------

    fn cond_or(&mut self, require_pred: bool) -> PResult<Expr> {
        let mut left = self.cond_and(require_pred)?;
        while self.peek_kw("veya") {
            self.i += 1;
            let right = self.cond_and(require_pred)?;
            let span = left.span.to(right.span);
            left = mk(
                ExprKind::Binary(BinOp::Or, Box::new(left), Box::new(right)),
                span,
            );
        }
        Ok(left)
    }

    fn cond_and(&mut self, require_pred: bool) -> PResult<Expr> {
        let mut left = self.clause(require_pred)?;
        while self.peek_kw("ve") {
            self.i += 1;
            let right = self.clause(require_pred)?;
            let span = left.span.to(right.span);
            left = mk(
                ExprKind::Binary(BinOp::And, Box::new(left), Box::new(right)),
                span,
            );
        }
        Ok(left)
    }

    /// `(` ile başlayan öğe, kapanışından sonra `ve`/`veya`/son geliyorsa gruplanmış koşuldur.
    fn is_grouped_cond(&self) -> bool {
        if !matches!(self.peek().map(|t| &t.kind), Some(TokKind::LParen)) {
            return false;
        }
        let mut depth = 0;
        for j in self.i..self.t.len() {
            match self.t[j].kind {
                TokKind::LParen => depth += 1,
                TokKind::RParen => {
                    depth -= 1;
                    if depth == 0 {
                        return match self.t.get(j + 1) {
                            None => true,
                            Some(n) => is_kw(n, "ve") || is_kw(n, "veya"),
                        };
                    }
                }
                TokKind::Word(_) if depth == 1 && is_kw(&self.t[j], "alıp") => return false,
                _ => {}
            }
        }
        false
    }

    fn clause(&mut self, require_pred: bool) -> PResult<Expr> {
        if self.is_grouped_cond() {
            let open = self.t[self.i].span;
            self.i += 1;
            let inner = self.cond_or(require_pred)?;
            match self.peek() {
                Some(t) if matches!(t.kind, TokKind::RParen) => {
                    let sp = open.to(t.span);
                    self.i += 1;
                    return Ok(Expr {
                        kind: inner.kind,
                        span: sp,
                    });
                }
                _ => {
                    return Err(perr(
                        "K0231",
                        open,
                        "Bu parantezi açtın ama kapatmadın. Sonuna `)` koymalısın.",
                    ));
                }
            }
        }
        // `klavyede TUS basılı`
        if is_kw(&self.t[self.i], "klavyede") {
            let start_sp = self.t[self.i].span;
            if let Some(bas_rel) = self.t[self.i + 1..]
                .iter()
                .take(8)
                .position(|t| is_kw(t, "basılı"))
            {
                let bas_abs = self.i + 1 + bas_rel;
                let tus_str = self.t[self.i + 1..bas_abs]
                    .iter()
                    .map(|t| match &t.kind {
                        TokKind::Word(w) | TokKind::Str(w) => w.as_str(),
                        _ => "",
                    })
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join(" ");
                let sp = start_sp.to(self.t[bas_abs].span);
                self.i = bas_abs + 1;
                let e = mk(
                    ExprKind::GameKeyDown(Box::new(mk(ExprKind::Str(tus_str), sp))),
                    sp,
                );
                return self.maybe_negate(e);
            }
        }
        // `A ile B çarpışıyor`
        if self.t.get(self.i + 1).is_some_and(|t| is_kw(t, "ile"))
            && self
                .t
                .get(self.i + 3)
                .is_some_and(|t| is_kw(t, "çarpışıyor"))
            && let (Some(a), Some(b)) = (
                entity_base_name(&self.t[self.i]),
                entity_base_name(&self.t[self.i + 2]),
            )
        {
            let sp = self.t[self.i].span.to(self.t[self.i + 3].span);
            self.i += 4;
            let e = mk(ExprKind::GameCollide(a, b), sp);
            return self.maybe_negate(e);
        }
        // `AD içinde İFADE var [değil]`
        if self.t.get(self.i + 1).is_some_and(|n| is_kw(n, "içinde")) {
            let container = parse_word_ref(&self.t[self.i])?;
            let start_sp = self.t[self.i].span;
            self.i += 2;
            let item = self.additive()?;
            if self.peek().is_some_and(|t| is_kw(t, "var")) {
                let sp = start_sp.to(self.t[self.i].span);
                self.i += 1;
                let e = mk(
                    ExprKind::Contains {
                        container,
                        item: Box::new(item),
                    },
                    sp,
                );
                return self.maybe_negate(e);
            }
            return Err(perr(
                "K0253",
                start_sp,
                "`içinde` sonrasında `var` yazmalısın. Örneğin `metin içinde \"kadir\" var mı?`.",
            ));
        }
        // `AD(bulunma) İFADE var [değil]`
        if let Some(var_pos) = self.find_var_predicate() {
            let container = parse_word_ref(&self.t[self.i])?;
            let start_sp = self.t[self.i].span;
            self.i += 1;
            let item = self.additive()?;
            if self.i != var_pos {
                return Err(perr(
                    "K0253",
                    self.t[self.i].span,
                    "`var` öncesindeki aranan değeri anlayamadım. Örneğin `meyvelerde \"elma\" var` yaz.",
                ));
            }
            let sp = start_sp.to(self.t[var_pos].span);
            self.i += 1; // `var` tüket
            let e = mk(
                ExprKind::Contains {
                    container,
                    item: Box::new(item),
                },
                sp,
            );
            return self.maybe_negate(e);
        }
        let subject = self.additive()?;
        // `METİN geçerli JSON`
        if self.peek().is_some_and(|t| is_kw(t, "geçerli"))
            && self.t.get(self.i + 1).is_some_and(|t| is_kw(t, "json"))
        {
            let sp = subject.span.to(self.t[self.i + 1].span);
            self.i += 2;
            let e = mk(ExprKind::JsonValid(Box::new(subject)), sp);
            return self.maybe_negate(e);
        }
        // `METİN ÖNEK ile başlıyor [değil]` / `METİN SONEK ile bitiyor [değil]`
        if let Some(ile_rel) = self.t[self.i..]
            .iter()
            .take_while(|t| {
                !matches!(
                    t.kind,
                    TokKind::RParen | TokKind::Colon | TokKind::Dot | TokKind::Question
                ) && !is_kw(t, "ve")
                    && !is_kw(t, "veya")
            })
            .position(|t| is_kw(t, "ile"))
        {
            let ile_abs = self.i + ile_rel;
            if let Some(verb) = self.t.get(ile_abs + 1)
                && (is_kw(verb, "başlıyor") || is_kw(verb, "bitiyor"))
            {
                let starts = is_kw(verb, "başlıyor");
                let pat = self.additive()?;
                if self.i != ile_abs {
                    return Err(perr(
                        "K0281",
                        self.t[self.i].span,
                        "`ile` öncesindeki metin parçasını anlayamadım.",
                    ));
                }
                let sp = subject.span.to(self.t[ile_abs + 1].span);
                self.i += 2; // `ile` + `başlıyor`/`bitiyor`
                let e = if starts {
                    mk(
                        ExprKind::TextStartsWith {
                            text: Box::new(subject),
                            prefix: Box::new(pat),
                        },
                        sp,
                    )
                } else {
                    mk(
                        ExprKind::TextEndsWith {
                            text: Box::new(subject),
                            suffix: Box::new(pat),
                        },
                        sp,
                    )
                };
                return self.maybe_negate(e);
            }
        }
        let Some(next) = self.peek() else {
            return if require_pred {
                Err(perr(
                    "K0232",
                    subject.span,
                    "Bu koşulda bir karşılaştırma yüklemi eksik. Örneğin `yaş 18'den büyük`, `yaş 18'e eşit`, `yaş en az 18` gibi yazabilirsin.",
                ))
            } else {
                Ok(subject)
            };
        };
        // doğru / yanlış testi
        if is_kw(next, "doğru") || is_kw(next, "yanlış") {
            let val = is_kw(next, "doğru");
            let sp = subject.span.to(next.span);
            self.i += 1;
            let rhs = mk(ExprKind::Bool(val), next.span);
            let e = mk(
                ExprKind::Compare(CmpOp::Eq, Box::new(subject), Box::new(rhs)),
                sp,
            );
            return self.maybe_negate(e);
        }
        // yalın değil: `aktif değil`
        if is_kw(next, "değil") {
            let sp = subject.span.to(next.span);
            self.i += 1;
            return Ok(mk(ExprKind::Unary(UnOp::Not, Box::new(subject)), sp));
        }
        // en az / en çok
        if is_kw(next, "en")
            && self
                .t
                .get(self.i + 1)
                .is_some_and(|t| is_kw(t, "az") || is_kw(t, "çok"))
        {
            let op = if is_kw(&self.t[self.i + 1], "az") {
                CmpOp::Ge
            } else {
                CmpOp::Le
            };
            self.i += 2;
            let rhs = self.additive()?;
            let sp = subject.span.to(rhs.span);
            let e = mk(ExprKind::Compare(op, Box::new(subject), Box::new(rhs)), sp);
            return self.maybe_negate(e);
        }
        // ek almış karşılaştırılan + yüklem
        if self.starts_suffixed_comparand() {
            let (rhs, suffix, suffix_span, reading) = self.suffixed_comparand()?;
            let Some(pred) = self.peek() else {
                return Err(perr(
                    "K0233",
                    self.end_span,
                    "Karşılaştırmanın yüklemi eksik. `büyük`, `küçük`, `eşit` ya da `farklı` yazmalısın.",
                ));
            };
            let (op, case, word) = if is_kw(pred, "büyük") {
                (CmpOp::Gt, Case::Ablative, "büyük")
            } else if is_kw(pred, "küçük") {
                (CmpOp::Lt, Case::Ablative, "küçük")
            } else if is_kw(pred, "farklı") {
                (CmpOp::Ne, Case::Ablative, "farklı")
            } else if is_kw(pred, "eşit") {
                (CmpOp::Eq, Case::Dative, "eşit")
            } else {
                return Err(perr(
                    "K0233",
                    pred.span,
                    format!(
                        "Karşılaştırma yüklemi olarak `büyük`, `küçük`, `eşit` ya da `farklı` bekliyordum ama {} buldum.",
                        describe(pred)
                    ),
                ));
            };
            self.check_comparand_suffix(
                case,
                word,
                &rhs,
                &suffix,
                suffix_span,
                reading.as_deref(),
            )?;
            let sp = subject.span.to(pred.span);
            self.i += 1;
            let e = mk(ExprKind::Compare(op, Box::new(subject), Box::new(rhs)), sp);
            return self.maybe_negate(e);
        }
        if require_pred {
            return Err(perr(
                "K0232",
                next.span,
                format!(
                    "Bu koşulda {} kelimesinden sonra ne yapmak istediğini anlayamadım. Örneğin `yaş 18'den büyük`, `yaş 18'e eşit`, `yaş en az 18` gibi yazabilirsin.",
                    describe(next)
                ),
            ));
        }
        Ok(subject)
    }

    fn maybe_negate(&mut self, e: Expr) -> PResult<Expr> {
        if self.peek_kw("değil") {
            let sp = e.span.to(self.t[self.i].span);
            self.i += 1;
            return Ok(mk(ExprKind::Unary(UnOp::Not, Box::new(e)), sp));
        }
        Ok(e)
    }

    fn starts_suffixed_comparand(&self) -> bool {
        match self.peek().map(|t| &t.kind) {
            Some(TokKind::Number {
                suffix: Some(_), ..
            })
            | Some(TokKind::WordSuffix { .. }) => true,
            Some(TokKind::LParen) => {
                // eşleşen `)` sonrasında Suffix var mı?
                let mut depth = 0;
                for j in self.i..self.t.len() {
                    match self.t[j].kind {
                        TokKind::LParen => depth += 1,
                        TokKind::RParen => {
                            depth -= 1;
                            if depth == 0 {
                                return matches!(
                                    self.t.get(j + 1).map(|t| &t.kind),
                                    Some(TokKind::Suffix(_))
                                );
                            }
                        }
                        _ => {}
                    }
                }
                false
            }
            _ => false,
        }
    }

    /// (ifade, ek, ek konumu, okunuş)
    fn suffixed_comparand(&mut self) -> PResult<(Expr, String, Span, Option<String>)> {
        let t = &self.t[self.i];
        match &t.kind {
            TokKind::Number {
                text,
                suffix: Some(s),
            } => {
                let e = number_expr(text, t.span, false)?;
                let reading = match text.split_once('.') {
                    Some((_, frac)) => morph::decimal_last_word(frac),
                    None => morph::number_last_word(text),
                };
                self.i += 1;
                Ok((e, s.clone(), t.span, reading.map(|r| r.to_string())))
            }
            TokKind::WordSuffix { word, suffix } => {
                let key = morph::ident_key(word);
                if is_reserved(&key) {
                    return Err(perr(
                        "K0206",
                        t.span,
                        format!(
                            "`{word}` kelimesi KADİR'de özel bir anlam taşıyor; değişken adı olarak kullanamazsın."
                        ),
                    ));
                }
                let ident = Ident {
                    text: morph::normalize(word),
                    key,
                    span: t.span,
                };
                let digits: String = word
                    .chars()
                    .rev()
                    .take_while(|c| c.is_ascii_digit())
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                    .collect();
                let reading = if digits.is_empty() {
                    word.clone()
                } else {
                    morph::number_last_word(&digits).unwrap_or("").to_string()
                };
                self.i += 1;
                Ok((
                    mk(ExprKind::Var(ident), t.span),
                    suffix.clone(),
                    t.span,
                    Some(reading),
                ))
            }
            TokKind::LParen => {
                let open = t.span;
                self.i += 1;
                let inner = self.cond_or(false)?;
                match self.peek() {
                    Some(c) if matches!(c.kind, TokKind::RParen) => self.i += 1,
                    _ => {
                        return Err(perr(
                            "K0231",
                            open,
                            "Bu parantezi açtın ama kapatmadın. Sonuna `)` koymalısın.",
                        ));
                    }
                }
                let Some(Token {
                    kind: TokKind::Suffix(s),
                    span,
                }) = self.peek().cloned()
                else {
                    unreachable!("starts_suffixed_comparand denetledi")
                };
                self.i += 1;
                Ok((
                    Expr {
                        kind: inner.kind,
                        span: open.to(span),
                    },
                    s,
                    span,
                    None,
                ))
            }
            _ => unreachable!(),
        }
    }

    fn check_comparand_suffix(
        &mut self,
        case: Case,
        pred: &str,
        rhs: &Expr,
        suffix: &str,
        span: Span,
        reading: Option<&str>,
    ) -> PResult<()> {
        let shown = |expected: &str| match &rhs.kind {
            ExprKind::Int(_) | ExprKind::Float(_) | ExprKind::Var(_) => {
                let src = match &rhs.kind {
                    ExprKind::Var(id) => id.text.clone(),
                    _ => self
                        .t
                        .iter()
                        .find(|t| t.span == rhs.span)
                        .map(|t| match &t.kind {
                            TokKind::Number { text, .. } => text.clone(),
                            _ => String::new(),
                        })
                        .unwrap_or_default(),
                };
                format!("{src}'{expected}")
            }
            _ => format!("(…)'{expected}"),
        };
        match reading {
            Some(r) => match morph::check_suffix(case, r, suffix) {
                SuffixCheck::Ok => Ok(()),
                SuffixCheck::WrongForm { expected } => Err(perr(
                    "K0234",
                    span,
                    format!(
                        "Burada `{} {pred}` yazmalısın. `{}` kelimesinin sonuna gelen ek, son ünlüye ve son ünsüze uymalı.",
                        shown(&expected),
                        r
                    ),
                )),
                SuffixCheck::WrongCase { actual } => Err(perr(
                    "K0235",
                    span,
                    format!(
                        "`{pred}` ile birlikte {} eki kullanılır ama sen {} eki yazmışsın.",
                        case.ad(),
                        actual.ad()
                    ),
                )),
                SuffixCheck::Unknown => Err(perr(
                    "K0236",
                    span,
                    format!(
                        "`'{suffix}` ekini tanıyamadım; `{pred}` ile {} eki bekliyordum.",
                        case.ad()
                    ),
                )),
            },
            None => {
                if morph::suffix_belongs(case, suffix) {
                    Ok(())
                } else {
                    Err(perr(
                        "K0235",
                        span,
                        format!(
                            "`{pred}` ile birlikte {} eki kullanılır; `'{suffix}` bu ek değil.",
                            case.ad()
                        ),
                    ))
                }
            }
        }
    }

    // --- aritmetik ---------------------------------------------------------

    fn additive(&mut self) -> PResult<Expr> {
        let mut left = self.term()?;
        loop {
            let op = match self.peek().map(|t| &t.kind) {
                Some(TokKind::Plus) => BinOp::Add,
                Some(TokKind::Minus) => BinOp::Sub,
                _ => break,
            };
            self.i += 1;
            let right = self.term()?;
            let span = left.span.to(right.span);
            left = mk(ExprKind::Binary(op, Box::new(left), Box::new(right)), span);
        }
        Ok(left)
    }

    fn term(&mut self) -> PResult<Expr> {
        let mut left = self.unary()?;
        loop {
            let op = match self.peek().map(|t| &t.kind) {
                Some(TokKind::Star) => BinOp::Mul,
                Some(TokKind::Slash) => BinOp::Div,
                Some(TokKind::SlashSlash) => BinOp::FloorDiv,
                Some(TokKind::Percent) => BinOp::Rem,
                _ => break,
            };
            self.i += 1;
            let right = self.unary()?;
            let span = left.span.to(right.span);
            left = mk(ExprKind::Binary(op, Box::new(left), Box::new(right)), span);
        }
        Ok(left)
    }

    fn unary(&mut self) -> PResult<Expr> {
        if let Some(t) = self.peek()
            && matches!(t.kind, TokKind::Minus)
        {
            let minus = t.span;
            self.i += 1;
            // `-5` sabit sayı: i64::MIN dahil doğru işlensin
            if let Some(Token {
                kind: TokKind::Number { text, suffix: None },
                span,
            }) = self.peek()
            {
                let e = number_expr(text, minus.to(*span), true)?;
                self.i += 1;
                return Ok(e);
            }
            let inner = self.unary()?;
            let span = minus.to(inner.span);
            return Ok(mk(ExprKind::Unary(UnOp::Neg, Box::new(inner)), span));
        }
        self.atom()
    }

    fn find_var_predicate(&self) -> Option<usize> {
        if !matches!(
            self.t.get(self.i).map(|t| &t.kind),
            Some(TokKind::Word(_) | TokKind::WordSuffix { .. })
        ) {
            return None;
        }
        let mut depth = 0i32;
        for (j, tok) in self.t.iter().enumerate().skip(self.i + 1) {
            match &tok.kind {
                TokKind::LParen | TokKind::LBracket => depth += 1,
                TokKind::RParen | TokKind::RBracket => depth -= 1,
                TokKind::Word(w) if depth == 0 => {
                    let k = morph::ident_key(w);
                    if k == "var"
                        && !matches!(
                            self.t.get(j - 1).map(|x| &x.kind),
                            Some(TokKind::ColonColon)
                        )
                    {
                        return Some(j);
                    }
                    if k == "ve" || k == "veya" {
                        return None;
                    }
                }
                _ => {}
            }
        }
        None
    }

    fn atom(&mut self) -> PResult<Expr> {
        let mut e = self.primary()?;
        while let Some(t) = self.peek() {
            if matches!(t.kind, TokKind::LBracket) {
                let open = t.span;
                self.i += 1;
                let idx = self.cond_or(false)?;
                match self.peek() {
                    Some(c) if matches!(c.kind, TokKind::RBracket) => {
                        let sp = e.span.to(c.span);
                        self.i += 1;
                        e = mk(
                            ExprKind::Index {
                                target: Box::new(e),
                                index: Box::new(idx),
                            },
                            sp,
                        );
                    }
                    _ => return Err(perr("K0251", open, "`[` açtın ama `]` ile kapatmadın.")),
                }
            } else {
                break;
            }
        }
        Ok(e)
    }

    fn primary(&mut self) -> PResult<Expr> {
        let Some(t) = self.peek() else {
            return Err(perr(
                "K0237",
                self.end_span,
                "Burada bir değer (sayı, metin ya da değişken) bekliyordum ama cümle bitti.",
            ));
        };
        match &t.kind {
            TokKind::Number { text, suffix: None } => {
                let e = number_expr(text, t.span, false)?;
                self.i += 1;
                Ok(e)
            }
            TokKind::Number {
                text,
                suffix: Some(s),
            } => Err(perr(
                "K0238",
                t.span,
                format!(
                    "`{text}'{s}` ek almış bir sayı; işlemlerde ve değer olarak kullanılamaz. Karşılaştırırken `yaş {text}'{s} büyük mü?` biçimini kullan; eksi bir sayıyı karşılaştırıyorsan parantez içine al: `yaş (-{text})'{s} büyük mü?`."
                ),
            )),
            TokKind::WordSuffix { word, suffix } => {
                if self.t.get(self.i + 1).is_some_and(|n| is_kw(n, "eleman"))
                    && self.t.get(self.i + 2).is_some_and(|n| is_kw(n, "sayısı"))
                {
                    let end = self.t[self.i + 2].span;
                    let wref = parse_word_ref(t)?;
                    self.i += 3;
                    return Ok(mk(ExprKind::ListLen(wref), t.span.to(end)));
                }
                if self.t.get(self.i + 1).is_some_and(|n| is_kw(n, "karakter"))
                    && self.t.get(self.i + 2).is_some_and(|n| is_kw(n, "sayısı"))
                {
                    let end = self.t[self.i + 2].span;
                    let wref = parse_word_ref(t)?;
                    self.i += 3;
                    return Ok(mk(ExprKind::TextLen(wref), t.span.to(end)));
                }
                if self.t.get(self.i + 1).is_some_and(|n| is_kw(n, "uzunluğu")) {
                    let end = self.t[self.i + 1].span;
                    let wref = parse_word_ref(t)?;
                    self.i += 2;
                    return Ok(mk(ExprKind::TextLen(wref), t.span.to(end)));
                }
                if let Some(kar_rel) = self.t[self.i + 1..]
                    .iter()
                    .take(8)
                    .position(|n| is_kw(n, "karakterleri"))
                {
                    let kar_abs = self.i + 1 + kar_rel;
                    if let Some(ile_rel) = self.t[self.i + 1..kar_abs]
                        .iter()
                        .position(|n| is_kw(n, "ile"))
                    {
                        let ile_abs = self.i + 1 + ile_rel;
                        if ile_abs > self.i + 1 && ile_abs + 1 < kar_abs {
                            let wref = parse_word_ref(t)?;
                            let start = parse_ordinal_or_expr(
                                &self.t[self.i + 1..ile_abs],
                                self.t[ile_abs].span,
                            )?;
                            let end_ex = parse_ordinal_or_expr(
                                &self.t[ile_abs + 1..kar_abs],
                                self.t[kar_abs].span,
                            )?;
                            let sp = t.span.to(self.t[kar_abs].span);
                            self.i = kar_abs + 1;
                            return Ok(mk(
                                ExprKind::TextSlice {
                                    text: wref,
                                    start: Box::new(start),
                                    end: Box::new(end_ex),
                                },
                                sp,
                            ));
                        }
                    }
                }
                if is_genitive_suffix(suffix)
                    && let Some(next_tok) = self.t.get(self.i + 1)
                    && matches!(next_tok.kind, TokKind::Word(_) | TokKind::WordSuffix { .. })
                    && !is_field_chain_stop(next_tok)
                {
                    let target = parse_word_ref(t)?;
                    let mut chain = vec![parse_word_ref(next_tok)?];
                    let mut last_sp = next_tok.span;
                    self.i += 2;
                    while let Some(prev_tok) = self.t.get(self.i - 1)
                        && word_has_genitive(prev_tok)
                        && let Some(nt) = self.t.get(self.i)
                        && matches!(nt.kind, TokKind::Word(_) | TokKind::WordSuffix { .. })
                        && !is_field_chain_stop(nt)
                    {
                        chain.push(parse_word_ref(nt)?);
                        last_sp = nt.span;
                        self.i += 1;
                    }
                    return Ok(mk(
                        ExprKind::FieldAccess { target, chain },
                        t.span.to(last_sp),
                    ));
                }
                Err(perr(
                    "K0238",
                    t.span,
                    format!(
                        "`{word}'{suffix}` ek almış bir ad; burada yalın hâliyle (`{word}`) yazmalısın."
                    ),
                ))
            }
            TokKind::Str(s) => {
                if self.t.get(self.i + 1).is_some_and(|x| is_kw(x, "metin"))
                    && self
                        .t
                        .get(self.i + 2)
                        .is_some_and(|x| is_kw(x, "alanındaki"))
                    && self.t.get(self.i + 3).is_some_and(|x| is_kw(x, "yazı"))
                {
                    let sp = t.span.to(self.t[self.i + 3].span);
                    let id_expr = mk(ExprKind::Str(s.clone()), t.span);
                    self.i += 4;
                    return Ok(mk(ExprKind::GuiReadInput(Box::new(id_expr)), sp));
                }
                let e = mk(ExprKind::Str(s.clone()), t.span);
                self.i += 1;
                Ok(e)
            }
            TokKind::TemplateStr(parts) => {
                let mut out = Vec::with_capacity(parts.len());
                for p in parts {
                    match p {
                        StrPart::Lit(l) => out.push(TemplatePart::Lit(l.clone())),
                        StrPart::Var { text, span } => {
                            let key = morph::ident_key(text);
                            if key == "boş" {
                                let sp = t.span;
                                self.i += 1;
                                if let Some(n) = self.peek() {
                                    if is_kw(n, "liste") {
                                        let end = n.span;
                                        self.i += 1;
                                        return Ok(mk(ExprKind::EmptyList, sp.to(end)));
                                    }
                                    if is_kw(n, "sözlük") {
                                        let end = n.span;
                                        self.i += 1;
                                        return Ok(mk(ExprKind::EmptyDict, sp.to(end)));
                                    }
                                }
                                return Err(perr(
                                    "K0254",
                                    sp,
                                    "`boş` kelimesinden sonra `liste` veya `sözlük` yazmalısın. Örneğin `meyveler boş liste olsun.`",
                                ));
                            }
                            if is_reserved(&key) {
                                return Err(perr(
                                    "K0206",
                                    *span,
                                    format!(
                                        "`{text}` kelimesi KADİR'de özel bir anlam taşıyor; metin içine yerleştirilecek değişken adı olamaz."
                                    ),
                                ));
                            }
                            out.push(TemplatePart::Var(Ident {
                                text: morph::normalize(text),
                                key,
                                span: *span,
                            }));
                        }
                    }
                }
                let e = mk(ExprKind::Template(out), t.span);
                self.i += 1;
                Ok(e)
            }
            TokKind::Word(w) => {
                // `bir iş olarak PARAM alıp İFADE sonucunu veren iş`
                if is_kw(t, "bir")
                    && self.t.get(self.i + 1).is_some_and(|x| is_kw(x, "iş"))
                    && self.t.get(self.i + 2).is_some_and(|x| is_kw(x, "olarak"))
                {
                    let mut depth = 0i32;
                    let mut alip_idx = None;
                    for (k, tok) in self.t.iter().enumerate().skip(self.i + 3) {
                        match tok.kind {
                            TokKind::LParen | TokKind::LBracket => depth += 1,
                            TokKind::RParen | TokKind::RBracket => depth = (depth - 1).max(0),
                            TokKind::Word(_) if depth == 0 && is_kw(tok, "alıp") => {
                                alip_idx = Some(k);
                                break;
                            }
                            _ => {}
                        }
                    }
                    let Some(alip) = alip_idx else {
                        return Err(perr(
                            "K0291",
                            t.span,
                            "`bir iş olarak ...` ifadesinde `alıp` anahtar sözcüğü eksik.",
                        ));
                    };
                    let p_sp = t.span.to(self.t[alip].span);
                    let params = parse_closure_params(&self.t[self.i + 3..alip], p_sp)?;
                    self.i = alip + 1;
                    let body_expr = self.cond_or(false)?;
                    if !self.peek().is_some_and(|x| is_kw(x, "sonucunu"))
                        || !self.t.get(self.i + 1).is_some_and(|x| is_kw(x, "veren"))
                        || !self.t.get(self.i + 2).is_some_and(|x| is_kw(x, "iş"))
                    {
                        return Err(perr(
                            "K0291",
                            body_expr.span,
                            "Tek satırlı anonim iş `... sonucunu veren iş` ile bitmelidir.",
                        ));
                    }
                    let end_sp = self.t[self.i + 2].span;
                    self.i += 3;
                    return Ok(mk(
                        ExprKind::Closure {
                            params,
                            body: ClosureBody::Single(Box::new(body_expr)),
                        },
                        t.span.to(end_sp),
                    ));
                }
                // `AD[T] işi` veya `AD işi` (birinci sınıf iş değeri)
                if self.t.get(self.i + 1).is_some_and(|x| is_kw(x, "işi")) {
                    let id = parse_ident(t)?;
                    let end_sp = self.t[self.i + 1].span;
                    self.i += 2;
                    return Ok(mk(
                        ExprKind::FuncRef {
                            name: id,
                            type_args: Vec::new(),
                        },
                        t.span.to(end_sp),
                    ));
                }
                if matches!(
                    self.t.get(self.i + 1).map(|x| &x.kind),
                    Some(TokKind::LBracket)
                ) {
                    let mut depth = 0i32;
                    let mut close_idx = None;
                    for (k, tok) in self.t.iter().enumerate().skip(self.i + 1) {
                        match tok.kind {
                            TokKind::LBracket | TokKind::LParen => depth += 1,
                            TokKind::RBracket => {
                                depth -= 1;
                                if depth == 0 {
                                    close_idx = Some(k);
                                    break;
                                }
                            }
                            TokKind::RParen => depth = (depth - 1).max(0),
                            _ => {}
                        }
                    }
                    if let Some(ci) = close_idx
                        && self.t.get(ci + 1).is_some_and(|x| is_kw(x, "işi"))
                    {
                        let end_sp = self.t[ci + 1].span;
                        let sp = t.span.to(end_sp);
                        let (name, type_args) = parse_type_name_and_args(&self.t[self.i..=ci], sp)?;
                        self.i = ci + 2;
                        return Ok(mk(ExprKind::FuncRef { name, type_args }, sp));
                    }
                }
                if matches!(
                    self.t.get(self.i + 1).map(|x| &x.kind),
                    Some(TokKind::ColonColon | TokKind::LBracket)
                ) && let Some((module, enum_type, type_args, variant, after_var_idx)) =
                    self.try_parse_enum_init_head(self.i)
                {
                    let mut idx = after_var_idx;
                    let mut end_sp = variant.span;
                    let mut args = Vec::new();
                    if matches!(self.t.get(idx).map(|x| &x.kind), Some(TokKind::LParen)) {
                        let lp_sp = self.t[idx].span;
                        idx += 1;
                        self.i = idx;
                        while let Some(cur) = self.peek() {
                            if matches!(cur.kind, TokKind::RParen) {
                                break;
                            }
                            let mut field_name = None;
                            if matches!(cur.kind, TokKind::Word(_))
                                && matches!(
                                    self.t.get(self.i + 1).map(|x| &x.kind),
                                    Some(TokKind::Colon)
                                )
                            {
                                field_name = Some(parse_ident(cur)?);
                                self.i += 2;
                            }
                            let val = self.cond_or(false)?;
                            let sp = field_name
                                .as_ref()
                                .map(|n| n.span.to(val.span))
                                .unwrap_or(val.span);
                            args.push(EnumArgInit {
                                name: field_name,
                                value: val,
                                span: sp,
                            });
                            if matches!(self.peek().map(|x| &x.kind), Some(TokKind::Comma)) {
                                self.i += 1;
                            } else {
                                break;
                            }
                        }
                        if matches!(self.peek().map(|x| &x.kind), Some(TokKind::RParen)) {
                            end_sp = self.peek().unwrap().span;
                            self.i += 1;
                        } else {
                            return Err(perr(
                                "K0285",
                                lp_sp,
                                "Durum argümanlarını `)` ile kapatmalısın.",
                            ));
                        }
                    } else {
                        self.i = idx;
                    }
                    return Ok(mk(
                        ExprKind::EnumInit {
                            module,
                            enum_type,
                            type_args,
                            variant,
                            args,
                        },
                        t.span.to(end_sp),
                    ));
                }
                let key = morph::ident_key(w);
                if let Some(ip) = self.t.get(self.i + 1)
                    && is_kw(ip, "metin")
                    && self
                        .t
                        .get(self.i + 2)
                        .is_some_and(|x| is_kw(x, "alanındaki"))
                    && self.t.get(self.i + 3).is_some_and(|x| is_kw(x, "yazı"))
                {
                    let sp = t.span.to(self.t[self.i + 3].span);
                    let id_expr = mk(ExprKind::Str(w.clone()), t.span);
                    self.i += 4;
                    return Ok(mk(ExprKind::GuiReadInput(Box::new(id_expr)), sp));
                }
                if key == "geçen_süre" {
                    let e = mk(ExprKind::GameDeltaTime, t.span);
                    self.i += 1;
                    return Ok(e);
                }
                if key == "isteğin"
                    && let Some(n) = self.t.get(self.i + 1)
                {
                    if is_kw(n, "gövdesi") {
                        let sp = t.span.to(n.span);
                        self.i += 2;
                        return Ok(mk(ExprKind::HttpReqBody, sp));
                    }
                    if is_kw(n, "yolu") {
                        let sp = t.span.to(n.span);
                        self.i += 2;
                        return Ok(mk(ExprKind::HttpReqPath, sp));
                    }
                }
                if key == "şimdiki" && self.t.get(self.i + 1).is_some_and(|n| is_kw(n, "süre")) {
                    let sp = t.span.to(self.t[self.i + 1].span);
                    self.i += 2;
                    return Ok(mk(ExprKind::MonotonicMs, sp));
                }
                if key == "doğru" || key == "yanlış" {
                    let e = mk(ExprKind::Bool(key == "doğru"), t.span);
                    self.i += 1;
                    return Ok(e);
                }
                if key == "yok" {
                    return Err(perr(
                        "K0239",
                        t.span,
                        "`yok` değeri bu sürümde henüz kullanılamıyor.",
                    ));
                }
                if key == "boş" {
                    let sp = t.span;
                    self.i += 1;
                    if let Some(n) = self.peek() {
                        if is_kw(n, "liste") {
                            let end = n.span;
                            self.i += 1;
                            return Ok(mk(ExprKind::EmptyList, sp.to(end)));
                        }
                        if is_kw(n, "sözlük") {
                            let end = n.span;
                            self.i += 1;
                            return Ok(mk(ExprKind::EmptyDict, sp.to(end)));
                        }
                        if is_kw(n, "json")
                            && let Some(n2) = self.t.get(self.i + 1)
                        {
                            if is_kw(n2, "nesnesi") {
                                let end = n2.span;
                                self.i += 2;
                                return Ok(mk(ExprKind::EmptyJsonObj, sp.to(end)));
                            }
                            if is_kw(n2, "dizisi") {
                                let end = n2.span;
                                self.i += 2;
                                return Ok(mk(ExprKind::EmptyJsonArr, sp.to(end)));
                            }
                        }
                    }
                    return Err(perr(
                        "K0254",
                        sp,
                        "`boş` kelimesinden sonra `liste` veya `sözlük` yazmalısın. Örneğin `meyveler boş liste olsun.`",
                    ));
                }
                if is_reserved(&key) {
                    return Err(perr(
                        "K0237",
                        t.span,
                        format!(
                            "Burada bir değer (sayı, metin ya da değişken) bekliyordum ama `{w}` kelimesi KADİR'de özel bir anlam taşıyor."
                        ),
                    ));
                }
                let id = Ident {
                    text: morph::normalize(w),
                    key,
                    span: t.span,
                };
                // `AD(ilgi) eleman sayısı`
                if self.t.get(self.i + 1).is_some_and(|n| is_kw(n, "eleman"))
                    && self.t.get(self.i + 2).is_some_and(|n| is_kw(n, "sayısı"))
                {
                    let end = self.t[self.i + 2].span;
                    let wref = WordRef::Word(id);
                    self.i += 3;
                    return Ok(mk(ExprKind::ListLen(wref), t.span.to(end)));
                }
                if self.t.get(self.i + 1).is_some_and(|n| is_kw(n, "karakter"))
                    && self.t.get(self.i + 2).is_some_and(|n| is_kw(n, "sayısı"))
                {
                    let end = self.t[self.i + 2].span;
                    let wref = WordRef::Word(id);
                    self.i += 3;
                    return Ok(mk(ExprKind::TextLen(wref), t.span.to(end)));
                }
                if self.t.get(self.i + 1).is_some_and(|n| is_kw(n, "uzunluğu")) {
                    let end = self.t[self.i + 1].span;
                    let wref = WordRef::Word(id);
                    self.i += 2;
                    return Ok(mk(ExprKind::TextLen(wref), t.span.to(end)));
                }
                if let Some(kar_rel) = self.t[self.i + 1..]
                    .iter()
                    .take(8)
                    .position(|n| is_kw(n, "karakterleri"))
                {
                    let kar_abs = self.i + 1 + kar_rel;
                    if let Some(ile_rel) = self.t[self.i + 1..kar_abs]
                        .iter()
                        .position(|n| is_kw(n, "ile"))
                    {
                        let ile_abs = self.i + 1 + ile_rel;
                        if ile_abs > self.i + 1 && ile_abs + 1 < kar_abs {
                            let wref = WordRef::Word(id);
                            let start = parse_ordinal_or_expr(
                                &self.t[self.i + 1..ile_abs],
                                self.t[ile_abs].span,
                            )?;
                            let end_ex = parse_ordinal_or_expr(
                                &self.t[ile_abs + 1..kar_abs],
                                self.t[kar_abs].span,
                            )?;
                            let sp = t.span.to(self.t[kar_abs].span);
                            self.i = kar_abs + 1;
                            return Ok(mk(
                                ExprKind::TextSlice {
                                    text: wref,
                                    start: Box::new(start),
                                    end: Box::new(end_ex),
                                },
                                sp,
                            ));
                        }
                    }
                }
                let e = mk(ExprKind::Var(id), t.span);
                self.i += 1;
                Ok(e)
            }
            TokKind::LBracket => {
                let open = t.span;
                self.i += 1;
                let mut items = Vec::new();
                if !matches!(self.peek().map(|x| &x.kind), Some(TokKind::RBracket)) {
                    loop {
                        items.push(self.cond_or(false)?);
                        match self.peek().map(|x| &x.kind) {
                            Some(TokKind::Comma) => self.i += 1,
                            Some(TokKind::RBracket) => break,
                            _ => {
                                return Err(perr(
                                    "K0251",
                                    open,
                                    "Liste elemanları `,` ile ayrılmalı ve `]` ile kapatılmalıdır.",
                                ));
                            }
                        }
                    }
                }
                let close = self
                    .peek()
                    .filter(|x| matches!(x.kind, TokKind::RBracket))
                    .ok_or_else(|| perr("K0251", open, "`[` açtın ama `]` ile kapatmadın."))?;
                let sp = open.to(close.span);
                self.i += 1;
                Ok(mk(ExprKind::ListLit(items), sp))
            }
            TokKind::LParen => {
                let open = t.span;
                // Kısa koleksiyon closure'ı: `(PARAM alıp İFADE)`
                let mut depth = 0i32;
                let mut alip_idx = None;
                let mut close_idx = None;
                for (k, tok) in self.t.iter().enumerate().skip(self.i + 1) {
                    match tok.kind {
                        TokKind::LParen | TokKind::LBracket => depth += 1,
                        TokKind::RParen => {
                            if depth == 0 {
                                close_idx = Some(k);
                                break;
                            }
                            depth -= 1;
                        }
                        TokKind::RBracket => depth = (depth - 1).max(0),
                        TokKind::Word(_)
                            if depth == 0 && is_kw(tok, "alıp") && alip_idx.is_none() =>
                        {
                            alip_idx = Some(k);
                        }
                        _ => {}
                    }
                }
                if let (Some(alip), Some(close_i)) = (alip_idx, close_idx) {
                    let p_sp = open.to(self.t[alip].span);
                    let params = parse_closure_params(&self.t[self.i + 1..alip], p_sp)?;
                    self.i = alip + 1;
                    let body_expr = self.cond_or(false)?;
                    if self.i != close_i {
                        return Err(perr(
                            "K0291",
                            self.t[close_i].span,
                            "Kısa anonim iş `(x alıp İFADE)` biçiminde tek bir ifade içermelidir.",
                        ));
                    }
                    let sp = open.to(self.t[close_i].span);
                    self.i = close_i + 1;
                    return Ok(mk(
                        ExprKind::Closure {
                            params,
                            body: ClosureBody::Single(Box::new(body_expr)),
                        },
                        sp,
                    ));
                }
                self.i += 1;
                let inner = self.cond_or(false)?;
                match self.peek() {
                    Some(c) if matches!(c.kind, TokKind::RParen) => {
                        let sp = open.to(c.span);
                        self.i += 1;
                        if let Some(Token {
                            kind: TokKind::Suffix(s),
                            span,
                        }) = self.peek()
                        {
                            return Err(perr(
                                "K0238",
                                *span,
                                format!(
                                    "`'{s}` eki burada kullanılamaz; ekli parantez yalnızca karşılaştırılan öğe olabilir (`yaş (a + b)'den büyük mü?`)."
                                ),
                            ));
                        }
                        Ok(Expr {
                            kind: inner.kind,
                            span: sp,
                        })
                    }
                    _ => Err(perr(
                        "K0231",
                        open,
                        "Bu parantezi açtın ama kapatmadın. Sonuna `)` koymalısın.",
                    )),
                }
            }
            _ => Err(perr(
                "K0237",
                t.span,
                format!(
                    "Burada bir değer (sayı, metin ya da değişken) bekliyordum ama {} buldum.",
                    describe(t)
                ),
            )),
        }
    }
}

fn number_expr(text: &str, span: Span, negative: bool) -> PResult<Expr> {
    if text.contains('.') {
        let v: f64 = text
            .parse()
            .map_err(|_| perr("K0240", span, format!("`{text}` sayısını okuyamadım.")))?;
        if !v.is_finite() {
            return Err(perr("K0241", span, "Bu ondalık sayı çok büyük."));
        }
        return Ok(mk(ExprKind::Float(if negative { -v } else { v }), span));
    }
    let v: i128 = text.parse().map_err(|_| {
        perr(
            "K0241",
            span,
            format!("`{text}` sayısı çok büyük; en fazla 9223372036854775807 yazabilirsin."),
        )
    })?;
    let v = if negative { -v } else { v };
    if v > i64::MAX as i128 || v < i64::MIN as i128 {
        return Err(perr(
            "K0241",
            span,
            format!(
                "`{text}` sayısı çok büyük; tam sayılar en fazla 9223372036854775807 olabilir."
            ),
        ));
    }
    Ok(mk(ExprKind::Int(v as i64), span))
}

fn parse_pattern(slice: &[Token], span: Span) -> PResult<Pattern> {
    if slice.is_empty() {
        return Err(perr(
            "K0299",
            span,
            "`=>` öncesinde bir desen bekliyordum (ör. `Şekil::Nokta` veya `_`).",
        ));
    }
    if slice.len() == 1 {
        if let TokKind::Word(w) = &slice[0].kind
            && w == "_"
        {
            return Ok(Pattern {
                kind: PatternKind::Wildcard,
                span,
            });
        }
        let id = parse_ident(&slice[0])?;
        return Ok(Pattern {
            kind: PatternKind::Bind(id),
            span,
        });
    }

    // `[MODÜL::]DURUM[[T, ...]]::VARYANT[(args)]`
    let (module, enum_type, mut pos) = if slice.len() >= 5
        && matches!(slice[1].kind, TokKind::ColonColon)
        && matches!(slice[3].kind, TokKind::ColonColon | TokKind::LBracket)
    {
        (
            Some(parse_ident(&slice[0])?),
            parse_ident(&slice[2])?,
            3usize,
        )
    } else if slice.len() >= 3 && matches!(slice[1].kind, TokKind::ColonColon | TokKind::LBracket) {
        (None, parse_ident(&slice[0])?, 1usize)
    } else {
        return Err(perr(
            "K0299",
            span,
            "Geçersiz desen sözdizimi. Örnek: `Şekil::Daire(r)`, `Şekil::Nokta` veya `_`.",
        ));
    };

    let type_args = if pos < slice.len() && matches!(slice[pos].kind, TokKind::LBracket) {
        let mut depth = 0i32;
        let mut close_idx = None;
        for (k, tok) in slice.iter().enumerate().skip(pos) {
            match tok.kind {
                TokKind::LBracket => depth += 1,
                TokKind::RBracket => {
                    depth -= 1;
                    if depth == 0 {
                        close_idx = Some(k);
                        break;
                    }
                }
                _ => {}
            }
        }
        let Some(end_b) = close_idx else {
            return Err(perr("K0299", slice[pos].span, "Desende `]` kapatılmamış."));
        };
        let targs = parse_type_arg_list(&slice[pos + 1..end_b], span)?;
        pos = end_b + 1;
        targs
    } else {
        Vec::new()
    };

    if pos + 1 >= slice.len() || !matches!(slice[pos].kind, TokKind::ColonColon) {
        return Err(perr(
            "K0299",
            span,
            "Geçersiz desen sözdizimi. Örnek: `Şekil::Daire(r)`, `Şekil::Nokta` veya `_`.",
        ));
    }
    let variant = parse_variant_ident(&slice[pos + 1])?;
    let rest = &slice[pos + 2..];

    let args = if rest.is_empty() {
        Vec::new()
    } else if matches!(rest.first().map(|t| &t.kind), Some(TokKind::LParen))
        && matches!(rest.last().map(|t| &t.kind), Some(TokKind::RParen))
    {
        let inner = &rest[1..rest.len() - 1];
        if inner.is_empty() {
            return Err(perr(
                "K0299",
                span,
                "Parametresiz durum deseninde boş parantez `()` kullanma; doğrudan `Durum::Seçenek` yaz.",
            ));
        }
        parse_pattern_args(inner)?
    } else {
        return Err(perr(
            "K0299",
            span,
            "Durum deseninde parantezler dengeli olmalıdır.",
        ));
    };

    Ok(Pattern {
        kind: PatternKind::EnumVariant {
            module,
            enum_type,
            type_args,
            variant,
            args,
        },
        span,
    })
}

fn parse_pattern_args(inner: &[Token]) -> PResult<Vec<MatchFieldPat>> {
    let mut out = Vec::new();
    let mut start = 0usize;
    let mut depth = 0i32;
    for i in 0..=inner.len() {
        let at_comma = i < inner.len() && depth == 0 && matches!(inner[i].kind, TokKind::Comma);
        if i == inner.len() || at_comma {
            let item = &inner[start..i];
            if item.is_empty() {
                let sp = if i < inner.len() {
                    inner[i].span
                } else {
                    inner[inner.len() - 1].span
                };
                return Err(perr(
                    "K0299",
                    sp,
                    "Desen argümanları arasında boş öğe olamaz.",
                ));
            }
            let sp = item[0].span.to(item[item.len() - 1].span);
            if item.len() >= 2 && matches!(item[1].kind, TokKind::Colon) {
                let field_name = parse_ident(&item[0])?;
                let pat = parse_pattern(&item[2..], sp)?;
                out.push(MatchFieldPat {
                    field_name: Some(field_name),
                    pattern: pat,
                    span: sp,
                });
            } else {
                let pat = parse_pattern(item, sp)?;
                out.push(MatchFieldPat {
                    field_name: None,
                    pattern: pat,
                    span: sp,
                });
            }
            start = i + 1;
        } else {
            match inner[i].kind {
                TokKind::LParen | TokKind::LBracket => depth += 1,
                TokKind::RParen | TokKind::RBracket => depth = (depth - 1).max(0),
                _ => {}
            }
        }
    }
    Ok(out)
}

fn parse_variant_ident(t: &Token) -> PResult<Ident> {
    if let TokKind::Word(w) = &t.kind {
        let key = morph::ident_key(w);
        if key == "yok" || key == "var" {
            return Ok(Ident {
                text: morph::normalize(w),
                key,
                span: t.span,
            });
        }
    }
    parse_ident(t)
}

fn parse_ident(t: &Token) -> PResult<Ident> {
    match &t.kind {
        TokKind::Word(w) => {
            let key = morph::ident_key(w);
            if is_reserved(&key) {
                return Err(perr(
                    "K0206",
                    t.span,
                    format!(
                        "`{w}` kelimesi KADİR'de özel bir anlam taşıyor; değişken adı olarak kullanamazsın."
                    ),
                ));
            }
            Ok(Ident {
                text: morph::normalize(w),
                key,
                span: t.span,
            })
        }
        _ => Err(perr(
            "K0208",
            t.span,
            format!(
                "Burada bir değişken adı bekliyordum ama {} buldum.",
                describe(t)
            ),
        )),
    }
}

fn parse_word_ref(t: &Token) -> PResult<WordRef> {
    match &t.kind {
        TokKind::Word(w) => {
            let key = morph::ident_key(w);
            if is_reserved(&key) {
                return Err(perr(
                    "K0206",
                    t.span,
                    format!(
                        "`{w}` kelimesi KADİR'de özel bir anlam taşıyor; değişken adı olarak kullanamazsın."
                    ),
                ));
            }
            Ok(WordRef::Word(Ident {
                text: morph::normalize(w),
                key,
                span: t.span,
            }))
        }
        TokKind::WordSuffix { word, suffix } => {
            let key = morph::ident_key(word);
            if is_reserved(&key) {
                return Err(perr(
                    "K0206",
                    t.span,
                    format!(
                        "`{word}` kelimesi KADİR'de özel bir anlam taşıyor; değişken adı olarak kullanamazsın."
                    ),
                ));
            }
            Ok(WordRef::Apostrophe {
                word: Ident {
                    text: morph::normalize(word),
                    key,
                    span: t.span,
                },
                suffix: suffix.clone(),
                span: t.span,
            })
        }
        _ => Err(perr(
            "K0208",
            t.span,
            format!(
                "Burada bir değişken adı bekliyordum ama {} buldum.",
                describe(t)
            ),
        )),
    }
}

fn parse_ordinal_or_expr(toks: &[Token], end_span: Span) -> PResult<Expr> {
    if toks.len() == 1
        && let TokKind::Number {
            text,
            suffix: Some(s),
        } = &toks[0].kind
    {
        let sk = morph::turkish_lower(s);
        if matches!(
            sk.as_str(),
            "nci" | "ncı" | "ncu" | "ncü" | "inci" | "ıncı" | "uncu" | "üncü"
        ) {
            return number_expr(text, toks[0].span, false);
        }
        return Err(perr(
            "K0252",
            toks[0].span,
            format!("Sıra sayısı için `2'nci` gibi ek kullanmalısın (`'{s}` değil)."),
        ));
    }
    parse_value(toks, end_span)
}

fn is_genitive_suffix(s: &str) -> bool {
    matches!(
        morph::ident_key(s).as_str(),
        "in" | "ın" | "un" | "ün" | "nin" | "nın" | "nun" | "nün"
    )
}

fn word_has_genitive(tok: &Token) -> bool {
    match &tok.kind {
        TokKind::WordSuffix { suffix, .. } => is_genitive_suffix(suffix),
        TokKind::Word(w) => {
            let k = morph::ident_key(w);
            k.ends_with("nin")
                || k.ends_with("nın")
                || k.ends_with("nun")
                || k.ends_with("nün")
                || k.ends_with("in")
                || k.ends_with("ın")
                || k.ends_with("un")
                || k.ends_with("ün")
        }
        _ => false,
    }
}

fn is_field_chain_stop(tok: &Token) -> bool {
    match &tok.kind {
        TokKind::Word(w) => {
            let k = morph::ident_key(w);
            is_reserved(&k)
                || matches!(
                    k.as_str(),
                    "de" | "olsun"
                        | "artık"
                        | "ve"
                        | "veya"
                        | "değil"
                        | "büyük"
                        | "küçük"
                        | "eşit"
                        | "farklı"
                        | "en"
                        | "artır"
                        | "azalt"
                        | "sonucunu"
                        | "geri"
                        | "ver"
                        | "olarak"
                        | "ile"
                        | "için"
                        | "eleman"
                        | "karakter"
                        | "uzunluğu"
                        | "karakterleri"
                )
        }
        TokKind::WordSuffix { .. } => false,
        _ => true,
    }
}

fn parse_closure_colon_header(
    slice: &[Token],
    span: Span,
) -> PResult<(Ident, bool, bool, Vec<ClosureParam>)> {
    let mut i = 0usize;
    let mut is_const = false;
    let mut has_mut = false;
    if is_kw(&slice[i], "sabit") {
        is_const = true;
        i += 1;
    } else if is_kw(&slice[i], "değişken") {
        has_mut = true;
        i += 1;
    }
    if i >= slice.len() {
        return Err(perr(
            "K0291",
            span,
            "Anonim iş tanımında değişken adı eksik.",
        ));
    }
    let var_name = parse_ident(&slice[i])?;
    i += 1;
    if i < slice.len() && matches!(slice[i].kind, TokKind::Comma) {
        i += 1;
    }
    let mut is_update = false;
    if i < slice.len() && is_kw(&slice[i], "artık") {
        if is_const || has_mut {
            return Err(perr(
                "K0208",
                slice[i].span,
                "Yeni tanımlamada `artık` kullanamazsın.",
            ));
        }
        is_update = true;
        i += 1;
        if i < slice.len() && matches!(slice[i].kind, TokKind::Comma) {
            i += 1;
        }
    }
    if i + 2 >= slice.len()
        || !is_kw(&slice[i], "bir")
        || !is_kw(&slice[i + 1], "iş")
        || !is_kw(&slice[i + 2], "olarak")
    {
        return Err(perr(
            "K0291",
            span,
            "Çok satırlı anonim iş `AD bir iş olarak PARAM alıp:` biçiminde başlamalıdır.",
        ));
    }
    let params = parse_closure_params(&slice[i + 3..slice.len() - 1], span)?;
    Ok((var_name, is_const, is_update, params))
}

fn parse_closure_params(toks: &[Token], span: Span) -> PResult<Vec<ClosureParam>> {
    if toks.is_empty() || (toks.len() == 1 && is_kw(&toks[0], "boş")) {
        return Ok(Vec::new());
    }
    let mut chunks: Vec<&[Token]> = Vec::new();
    let mut start = 0usize;
    let mut depth = 0i32;
    for i in 0..=toks.len() {
        let is_sep = i < toks.len()
            && depth == 0
            && (matches!(toks[i].kind, TokKind::Comma) || is_kw(&toks[i], "ve"));
        if i == toks.len() || is_sep {
            let ch = &toks[start..i];
            if ch.is_empty() {
                return Err(perr(
                    "K0291",
                    span,
                    "Anonim iş parametre listesinde boş öğe var.",
                ));
            }
            chunks.push(ch);
            start = i + 1;
        } else {
            match toks[i].kind {
                TokKind::LParen | TokKind::LBracket => depth += 1,
                TokKind::RParen | TokKind::RBracket => depth = (depth - 1).max(0),
                _ => {}
            }
        }
    }
    let mut params = Vec::with_capacity(chunks.len());
    let mut seen = std::collections::HashSet::new();
    for ch in chunks {
        let name = parse_ident(&ch[0])?;
        if !seen.insert(name.key.clone()) {
            return Err(perr(
                "K0261",
                name.span,
                format!("`{}` parametresi birden fazla kez yazılmış.", name.text),
            ));
        }
        let ty = if ch.len() >= 2 {
            let sp = ch[1].span.to(ch[ch.len() - 1].span);
            Some(parse_type_expr(&ch[1..], sp)?)
        } else {
            None
        };
        let sp = ch[0].span.to(ch[ch.len() - 1].span);
        params.push(ClosureParam { name, ty, span: sp });
    }
    // `a ve b tam sayı` gibi paylaşılan türleri geriye doğru yay
    for i in (0..params.len().saturating_sub(1)).rev() {
        if params[i].ty.is_none()
            && let Some(next_ty) = params[i + 1].ty.clone()
        {
            params[i].ty = Some(next_ty);
        }
    }
    Ok(params)
}

fn parse_type_arg_list(inner: &[Token], span: Span) -> PResult<Vec<TypeExpr>> {
    if inner.is_empty() {
        return Err(perr("K0297", span, "Tür argümanı listesi boş olamaz."));
    }
    let mut out = Vec::new();
    let mut start = 0usize;
    let mut depth = 0i32;
    for i in 0..=inner.len() {
        let at_comma = i < inner.len() && depth == 0 && matches!(inner[i].kind, TokKind::Comma);
        if i == inner.len() || at_comma {
            let slice = &inner[start..i];
            if slice.is_empty() {
                return Err(perr(
                    "K0297",
                    span,
                    "Tür argümanları arasında boş öğe olamaz.",
                ));
            }
            let sp = slice[0].span.to(slice[slice.len() - 1].span);
            out.push(parse_type_expr(slice, sp)?);
            start = i + 1;
        } else {
            match inner[i].kind {
                TokKind::LBracket | TokKind::LParen => depth += 1,
                TokKind::RBracket | TokKind::RParen => depth = (depth - 1).max(0),
                _ => {}
            }
        }
    }
    Ok(out)
}

fn has_isini_func_call(slice: &[Token]) -> Option<usize> {
    let name_start = if slice.get(1).is_some_and(|t| is_kw(t, "kütüphanesindeki")) {
        2usize
    } else {
        0usize
    };
    if slice.len() <= name_start + 1 {
        return None;
    }
    if is_kw(&slice[name_start + 1], "işini") {
        return Some(name_start + 1);
    }
    if matches!(
        slice.get(name_start + 1).map(|t| &t.kind),
        Some(TokKind::LBracket)
    ) {
        let mut depth = 0i32;
        for (k, tok) in slice.iter().enumerate().skip(name_start + 1) {
            match tok.kind {
                TokKind::LBracket | TokKind::LParen => depth += 1,
                TokKind::RBracket => {
                    depth -= 1;
                    if depth == 0 {
                        if slice.get(k + 1).is_some_and(|t| is_kw(t, "işini")) {
                            return Some(k + 1);
                        }
                        return None;
                    }
                }
                TokKind::RParen => depth = (depth - 1).max(0),
                _ => {}
            }
        }
    }
    None
}

fn parse_ident_with_type_params(toks: &[Token], span: Span) -> PResult<(Ident, Vec<Ident>)> {
    if toks.len() == 1 {
        return Ok((parse_ident(&toks[0])?, Vec::new()));
    }
    if toks.len() >= 4
        && matches!(toks[1].kind, TokKind::LBracket)
        && matches!(toks[toks.len() - 1].kind, TokKind::RBracket)
    {
        let name = parse_ident(&toks[0])?;
        let inner = &toks[2..toks.len() - 1];
        let mut params = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for chunk in inner.split(|t| matches!(t.kind, TokKind::Comma)) {
            if chunk.len() != 1 {
                return Err(perr(
                    "K0297",
                    span,
                    "Tür parametresi listesi `[T]` veya `[T, H]` biçiminde olmalıdır.",
                ));
            }
            let p = parse_ident(&chunk[0])?;
            if !seen.insert(p.key.clone()) {
                return Err(perr(
                    "K0261",
                    p.span,
                    format!("`{}` tür parametresi birden fazla kez yazılmış.", p.text),
                ));
            }
            params.push(p);
        }
        return Ok((name, params));
    }
    Err(perr(
        "K0297",
        span,
        "Tür adı `Ad` veya `Ad[T]` biçiminde olmalıdır.",
    ))
}

fn parse_type_name_and_args(toks: &[Token], span: Span) -> PResult<(Ident, Vec<TypeExpr>)> {
    if toks.len() == 1 {
        return Ok((parse_ident(&toks[0])?, Vec::new()));
    }
    if toks.len() >= 4
        && matches!(toks[1].kind, TokKind::LBracket)
        && matches!(toks[toks.len() - 1].kind, TokKind::RBracket)
    {
        let name = parse_ident(&toks[0])?;
        let args = parse_type_arg_list(&toks[2..toks.len() - 1], span)?;
        return Ok((name, args));
    }
    Err(perr(
        "K0298",
        span,
        "Tür adı `Kutu` veya `Kutu[tam sayı]` biçiminde olmalıdır.",
    ))
}

fn parse_type_expr(toks: &[Token], span: Span) -> PResult<TypeExpr> {
    if toks.is_empty() {
        return Err(perr("K0297", span, "Alan türü belirtilmedi."));
    }
    if toks.len() == 2 && is_kw(&toks[0], "tam") && is_kw(&toks[1], "sayı") {
        return Ok(TypeExpr::Tam);
    }
    if toks.len() == 2 && is_kw(&toks[0], "ondalıklı") && is_kw(&toks[1], "sayı") {
        return Ok(TypeExpr::Ondalik);
    }
    if toks.len() == 1 && is_kw(&toks[0], "metin") {
        return Ok(TypeExpr::Metin);
    }
    if (toks.len() == 1 && is_kw(&toks[0], "mantıksal"))
        || (toks.len() == 3
            && is_kw(&toks[0], "doğru")
            && matches!(toks[1].kind, TokKind::Slash)
            && is_kw(&toks[2], "yanlış"))
    {
        return Ok(TypeExpr::Mantik);
    }
    if toks.len() >= 2 && is_kw(&toks[toks.len() - 1], "listesi") {
        let inner = parse_type_expr(&toks[..toks.len() - 1], span)?;
        return Ok(TypeExpr::Liste(Box::new(inner)));
    }
    if toks.len() >= 4
        && is_kw(&toks[toks.len() - 1], "sözlüğü")
        && let Some(arrow_pos) = toks.iter().position(|t| matches!(t.kind, TokKind::Arrow))
        && arrow_pos > 0
        && arrow_pos + 1 < toks.len() - 1
    {
        let k = parse_type_expr(&toks[..arrow_pos], span)?;
        let v = parse_type_expr(&toks[arrow_pos + 1..toks.len() - 1], span)?;
        return Ok(TypeExpr::Sozluk(Box::new(k), Box::new(v)));
    }
    if toks.len() >= 3
        && matches!(toks[0].kind, TokKind::LParen)
        && matches!(toks[toks.len() - 1].kind, TokKind::RParen)
    {
        let inner = &toks[1..toks.len() - 1];
        let mut depth = 0i32;
        let mut arrow_pos = None;
        for (k, tok) in inner.iter().enumerate() {
            match tok.kind {
                TokKind::LParen | TokKind::LBracket => depth += 1,
                TokKind::RParen | TokKind::RBracket => depth = (depth - 1).max(0),
                TokKind::Arrow if depth == 0 => {
                    arrow_pos = Some(k);
                    break;
                }
                _ => {}
            }
        }
        if let Some(ap) = arrow_pos {
            let params = if ap == 0 {
                Vec::new()
            } else {
                parse_type_arg_list(&inner[..ap], span)?
            };
            let ret_slice = &inner[ap + 1..];
            let ret = if ret_slice.len() == 1 && is_kw(&ret_slice[0], "yok") {
                None
            } else {
                let r_sp = ret_slice
                    .first()
                    .and_then(|f| ret_slice.last().map(|l| f.span.to(l.span)))
                    .unwrap_or(span);
                Some(Box::new(parse_type_expr(ret_slice, r_sp)?))
            };
            return Ok(TypeExpr::Func { params, ret });
        }
    }
    if toks.len() >= 4
        && matches!(toks[1].kind, TokKind::LBracket)
        && matches!(toks[toks.len() - 1].kind, TokKind::RBracket)
    {
        let name = parse_ident(&toks[0])?;
        let args = parse_type_arg_list(&toks[2..toks.len() - 1], span)?;
        return Ok(TypeExpr::Applied {
            module: None,
            name,
            args,
        });
    }
    if toks.len() == 3 && is_kw(&toks[1], "kütüphanesindeki") {
        return Ok(TypeExpr::Kayit {
            module: Some(parse_ident(&toks[0])?),
            name: parse_ident(&toks[2])?,
        });
    }
    if toks.len() == 1 {
        return Ok(TypeExpr::Kayit {
            module: None,
            name: parse_ident(&toks[0])?,
        });
    }
    Err(perr(
        "K0297",
        span,
        "Alan türünü anlayamadım. Geçerli türler: `tam sayı`, `ondalıklı sayı`, `metin`, `mantıksal`, `<tür> listesi`, `<k> -> <v> sözlüğü` veya bir kayıt türü.",
    ))
}
