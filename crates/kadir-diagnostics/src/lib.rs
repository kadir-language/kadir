//! Konum bilgisi ve Türkçe tanılama (hata/uyarı) altyapısı.
//!
//! Her aşama `Diagnostic` üretir; çökme yoktur. Konumlar bayt aralığıdır,
//! satır/sütun `SourceMap` ile (sütun = kod noktası sayısı) hesaplanır.

use std::fmt;

/// Kaynaktaki yarı açık bayt aralığı `[start, end)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

impl Span {
    pub fn new(start: usize, end: usize) -> Self {
        Span { start, end }
    }
    /// İki aralığı kapsayan en küçük aralık.
    pub fn to(self, other: Span) -> Span {
        Span {
            start: self.start.min(other.start),
            end: self.end.max(other.end),
        }
    }
}

/// Hatanın hangi derleme aşamasında oluştuğu (derleme zamanı hataları).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Okuma,
    Sozcuk,
    Ayristirma,
    Cozumleme,
    Tur,
    Uretim,
}

impl Phase {
    pub fn ad(self) -> &'static str {
        match self {
            Phase::Okuma => "okuma",
            Phase::Sozcuk => "sözcük",
            Phase::Ayristirma => "ayrıştırma",
            Phase::Cozumleme => "çözümleme",
            Phase::Tur => "tür",
            Phase::Uretim => "kod üretimi",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    Hata,
    Uyari,
}

#[derive(Clone, Debug)]
pub struct Diagnostic {
    pub severity: Severity,
    pub phase: Phase,
    /// Kararlı hata kodu, ör. `K0201`.
    pub code: &'static str,
    /// Türkçe, birinci tekil kişi, kısa ve çözüm öneren açıklama.
    pub message: String,
    pub span: Span,
    /// İsteğe bağlı ek not (öneri vb.).
    pub help: Option<String>,
}

impl Diagnostic {
    pub fn error(phase: Phase, code: &'static str, span: Span, message: impl Into<String>) -> Self {
        Diagnostic {
            severity: Severity::Hata,
            phase,
            code,
            message: message.into(),
            span,
            help: None,
        }
    }
    pub fn warning(
        phase: Phase,
        code: &'static str,
        span: Span,
        message: impl Into<String>,
    ) -> Self {
        Diagnostic {
            severity: Severity::Uyari,
            phase,
            code,
            message: message.into(),
            span,
            help: None,
        }
    }
    pub fn with_help(mut self, help: impl Into<String>) -> Self {
        self.help = Some(help.into());
        self
    }
}

/// Bir kaynak dosyanın metni ve satır başlangıç tablosu.
pub struct SourceMap {
    pub name: String,
    pub text: String,
    line_starts: Vec<usize>,
}

impl SourceMap {
    pub fn new(name: impl Into<String>, text: impl Into<String>) -> Self {
        let text = text.into();
        let mut line_starts = vec![0];
        for (i, b) in text.bytes().enumerate() {
            if b == b'\n' {
                line_starts.push(i + 1);
            }
        }
        SourceMap {
            name: name.into(),
            text,
            line_starts,
        }
    }

    /// 1 tabanlı (satır, sütun). Sütun kod noktası sayısıdır.
    pub fn line_col(&self, offset: usize) -> (usize, usize) {
        let offset = offset.min(self.text.len());
        let line = match self.line_starts.binary_search(&offset) {
            Ok(i) => i,
            Err(i) => i - 1,
        };
        let start = self.line_starts[line];
        let mut off = offset;
        while !self.text.is_char_boundary(off) {
            off -= 1;
        }
        let col = self.text[start..off].chars().count();
        (line + 1, col + 1)
    }

    pub fn line_text(&self, line: usize) -> &str {
        let start = self.line_starts[line - 1];
        let end = self
            .line_starts
            .get(line)
            .copied()
            .unwrap_or(self.text.len());
        self.text[start..end].trim_end_matches(['\n', '\r'])
    }

    /// Tanılamayı Türkçe, satır alıntılı ve imleçli biçimde yazar.
    pub fn render(&self, d: &Diagnostic) -> String {
        let (line, col) = self.line_col(d.span.start);
        let text = self.line_text(line);
        let (end_line, end_col) = self.line_col(d.span.end.max(d.span.start));
        let width = if end_line == line {
            end_col.saturating_sub(col).max(1)
        } else {
            text.chars().count().saturating_sub(col - 1).max(1)
        };
        let tur = match d.severity {
            Severity::Hata => "hata",
            Severity::Uyari => "uyarı",
        };
        let num = line.to_string();
        let pad = " ".repeat(num.len());
        let mut out = String::new();
        out.push_str(&format!(
            "{tur}[{}] ({} aşaması): {}. satırda takıldım. {}\n",
            d.code,
            d.phase.ad(),
            line,
            d.message
        ));
        out.push_str(&format!("{pad} --> {}:{}:{}\n", self.name, line, col));
        out.push_str(&format!(
            "{pad} |\n{num} | {text}\n{pad} | {}{}\n",
            " ".repeat(col - 1),
            "^".repeat(width)
        ));
        if let Some(h) = &d.help {
            out.push_str(&format!("{pad} = öneri: {h}\n"));
        }
        out
    }
}

impl fmt::Display for Phase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.ad())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn satir_sutun_turkce_karakterlerle() {
        let sm = SourceMap::new("t.ak", "yaş 20 olsun.\nisim \"Çağrı\" olsun.\n");
        assert_eq!(sm.line_col(0), (1, 1));
        // "yaş" 4 bayt, 3 kod noktası; "20" başlangıcı bayt 5 → sütun 5
        assert_eq!(sm.line_col(5), (1, 5));
        let ikinci = "yaş 20 olsun.\n".len();
        assert_eq!(sm.line_col(ikinci), (2, 1));
        assert_eq!(sm.line_text(2), "isim \"Çağrı\" olsun.");
    }

    #[test]
    fn imlec_ciktisi() {
        let sm = SourceMap::new("t.ak", "yaş 20 olsun.\n");
        let d = Diagnostic::error(Phase::Cozumleme, "K0001", Span::new(5, 7), "deneme");
        let s = sm.render(&d);
        assert!(s.contains("1. satırda takıldım. deneme"));
        assert!(s.contains("^^"));
    }
}
