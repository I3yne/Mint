//! Stable, source-mapped diagnostics. Human rendering uses ariadne; JSON is ours.
use serde::Serialize;
use std::{fmt, path::Path};

pub type Result<T> = std::result::Result<T, Diagnostics>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    #[default]
    Warning,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Span {
    pub start: usize,
    pub end: usize,
    pub line: usize,
    pub column: usize,
}
impl Span {
    pub fn new(source: &str, start: usize, end: usize) -> Self {
        let start = start.min(source.len());
        let prefix = &source[..start];
        Self {
            start,
            end: end.max(start).min(source.len()),
            line: prefix.bytes().filter(|b| *b == b'\n').count() + 1,
            column: prefix.rsplit('\n').next().unwrap_or("").chars().count() + 1,
        }
    }
    /// Map a one-based line and Unicode character column back to a byte span.
    pub fn at_line_column(source: &str, line_number: usize, column: usize) -> Self {
        let line = Self::line(source, line_number);
        let text = &source[line.start..line.end];
        let offset = text
            .char_indices()
            .nth(column.saturating_sub(1))
            .map(|(i, _)| i)
            .unwrap_or(text.len());
        let start = line.start + offset;
        let end = source[start..]
            .chars()
            .next()
            .map(|c| start + c.len_utf8())
            .unwrap_or(start);
        Self::new(source, start, end)
    }
    pub fn line(source: &str, line_number: usize) -> Self {
        let mut start = 0;
        for _ in 1..line_number.max(1) {
            start = source[start..]
                .find('\n')
                .map(|n| start + n + 1)
                .unwrap_or(source.len());
        }
        let end = source[start..]
            .find('\n')
            .map(|n| start + n)
            .unwrap_or(source.len());
        Self::new(source, start, end.max(start + 1))
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Diagnostic {
    pub code: &'static str,
    pub severity: Severity,
    pub message: String,
    pub fix: String,
    pub file: String,
    #[serde(flatten)]
    pub span: Span,
    pub related: Vec<String>,
}
impl Diagnostic {
    pub fn error(
        code: &'static str,
        file: impl AsRef<Path>,
        _source: &str,
        span: Span,
        message: impl Into<String>,
        fix: impl Into<String>,
    ) -> Self {
        Self {
            code,
            severity: Severity::Error,
            message: message.into(),
            fix: fix.into(),
            // The one place a diagnostic's path becomes text. `paths::display`
            // drops a Windows verbatim prefix and normalises separators, so a
            // diagnostic never shows `\\?\C:\...` or `C:\...\src/a.mint`.
            file: crate::paths::display_path(file.as_ref()),
            span,
            related: Vec::new(),
        }
    }
    pub fn warning(mut self) -> Self {
        self.severity = Severity::Warning;
        self
    }
    pub fn render(&self, source: &str) -> String {
        use ariadne::{Config, IndexType, Label, Report, ReportKind, Source};
        let mut out = Vec::new();
        let kind = match self.severity {
            Severity::Error => ReportKind::Error,
            Severity::Warning => ReportKind::Warning,
        };
        let report = Report::build(kind, (self.file.clone(), self.span.start..self.span.end))
            .with_code(self.code)
            .with_message(&self.message)
            .with_config(
                Config::default()
                    .with_color(false)
                    .with_compact(true)
                    .with_index_type(IndexType::Byte),
            )
            .with_label(
                Label::new((self.file.clone(), self.span.start..self.span.end))
                    .with_message(format!("fix: {}", self.fix)),
            );
        let _ = report
            .finish()
            .write((self.file.clone(), Source::from(source)), &mut out);
        String::from_utf8_lossy(&out).into_owned()
    }
}
impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}: {:?}: {}: {}:{}:{}\nfix: {}",
            self.code,
            self.severity,
            self.message,
            self.file,
            self.span.line,
            self.span.column,
            self.fix
        )
    }
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Diagnostics(pub Vec<Diagnostic>);
impl Diagnostics {
    pub fn push(&mut self, d: Diagnostic) {
        self.0.push(d);
    }
    pub fn has_errors(&self) -> bool {
        self.0.iter().any(|d| d.severity == Severity::Error)
    }
    pub fn finish(self) -> Result<()> {
        if self.has_errors() { Err(self) } else { Ok(()) }
    }
    pub fn extend(&mut self, other: Self) {
        self.0.extend(other.0);
    }
    /// The form in which a set of diagnostics is reported (Round 5 M3):
    ///
    /// 1. exact duplicates are dropped;
    /// 2. of several errors on exactly the same non-empty span, only the first
    ///    reported is kept: the stages run in dependency order, so a later one
    ///    on the same text is a consequence of the earlier one;
    /// 3. the rest is ordered by file, line, column, then code, so the output
    ///    does not depend on the order in which stages or files were visited.
    ///
    /// A zero-width span (a whole-file error such as "parent not visible") is
    /// never treated as the same place as another one.
    pub fn normalized(self) -> Self {
        let mut kept: Vec<Diagnostic> = Vec::new();
        for diagnostic in self.0 {
            let duplicate = kept.iter().any(|earlier| {
                earlier.file == diagnostic.file
                    && earlier.span.start == diagnostic.span.start
                    && earlier.span.end == diagnostic.span.end
                    && ((earlier.code == diagnostic.code && earlier.message == diagnostic.message)
                        || (diagnostic.span.end > diagnostic.span.start
                            && earlier.severity == Severity::Error
                            && diagnostic.severity == Severity::Error))
            });
            if !duplicate {
                kept.push(diagnostic);
            }
        }
        kept.sort_by(|a, b| {
            (&a.file, a.span.line, a.span.column, a.code).cmp(&(
                &b.file,
                b.span.line,
                b.span.column,
                b.code,
            ))
        });
        Self(kept)
    }
}
impl fmt::Display for Diagnostics {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for d in &self.0 {
            writeln!(f, "{d}")?;
        }
        Ok(())
    }
}
impl std::error::Error for Diagnostics {}
impl From<Diagnostic> for Diagnostics {
    fn from(value: Diagnostic) -> Self {
        Self(vec![value])
    }
}

pub fn edit_distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, a) in a.chars().enumerate() {
        let mut next = vec![i + 1];
        for (j, b) in b.iter().enumerate() {
            next.push(
                (row[j + 1] + 1)
                    .min(next[j] + 1)
                    .min(row[j] + usize::from(a != *b)),
            );
        }
        row = next;
    }
    row[b.len()]
}
pub fn did_you_mean<'a>(name: &str, choices: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    choices
        .into_iter()
        .map(|s| (edit_distance(name, s), s))
        .filter(|(d, _)| *d <= 2)
        .min()
        .map(|(_, s)| s)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unicode_columns_and_render() {
        let s = "-- café\nlocal x=1\n";
        let at = s.find("local").unwrap();
        let d = Diagnostic::error(
            "MINT0320",
            "a.mint",
            s,
            Span::new(s, at, at + 5),
            "unknown name",
            "declare the name",
        );
        assert_eq!(d.span.line, 2);
        assert!(d.render(s).contains("MINT0320"));
        let s = "é x";
        assert_eq!(Span::new(s, 3, 4).column, 3);
    }
    #[test]
    fn suggestions() {
        assert_eq!(did_you_mean("heath", ["health", "other"]), Some("health"));
    }

    fn at(code: &'static str, file: &str, source: &str, start: usize, end: usize) -> Diagnostic {
        Diagnostic::error(
            code,
            file,
            source,
            Span::new(source, start, end),
            code,
            "fix",
        )
    }

    fn keys(diagnostics: &Diagnostics) -> Vec<(String, usize, usize, &'static str)> {
        diagnostics
            .0
            .iter()
            .map(|d| (d.file.clone(), d.span.line, d.span.column, d.code))
            .collect()
    }

    #[test]
    fn normalized_orders_by_file_line_column_code() {
        let source = "abc def\nghi jkl\n";
        let report = Diagnostics(vec![
            at("MINT0900", "b.mint", source, 8, 11),
            at("MINT0300", "a.mint", source, 12, 15),
            at("MINT0200", "a.mint", source, 4, 7),
            at("MINT0100", "b.mint", source, 0, 3),
            at("MINT0700", "a.mint", source, 0, 0),
            at("MINT0600", "a.mint", source, 0, 0),
        ])
        .normalized();
        assert_eq!(
            keys(&report),
            vec![
                ("a.mint".to_owned(), 1, 1, "MINT0600"),
                ("a.mint".to_owned(), 1, 1, "MINT0700"),
                ("a.mint".to_owned(), 1, 5, "MINT0200"),
                ("a.mint".to_owned(), 2, 5, "MINT0300"),
                ("b.mint".to_owned(), 1, 1, "MINT0100"),
                ("b.mint".to_owned(), 2, 1, "MINT0900"),
            ]
        );
    }

    #[test]
    fn normalized_drops_exact_duplicates() {
        let source = "abc def\n";
        let report = Diagnostics(vec![
            at("MINT0301", "a.mint", source, 4, 7),
            at("MINT0301", "a.mint", source, 4, 7),
            // Same code and place in another file is a different error.
            at("MINT0301", "b.mint", source, 4, 7),
        ])
        .normalized();
        assert_eq!(report.0.len(), 2);
    }

    #[test]
    fn normalized_keeps_the_first_error_on_a_span_and_drops_what_follows_from_it() {
        let source = "abc def\n";
        let report = Diagnostics(vec![
            at("MINT0901", "a.mint", source, 4, 7),
            // Reported later, on exactly the same text: a consequence.
            at("MINT0320", "a.mint", source, 4, 7),
            // Overlapping but not the same span: independent.
            at("MINT0320", "a.mint", source, 4, 6),
        ])
        .normalized();
        assert_eq!(
            keys(&report),
            vec![
                ("a.mint".to_owned(), 1, 5, "MINT0320"),
                ("a.mint".to_owned(), 1, 5, "MINT0901"),
            ]
        );
        assert_eq!(report.0[0].span.end, 6);
    }

    #[test]
    fn normalized_never_merges_whole_file_errors_or_warnings() {
        let source = "abc def\n";
        // Zero-width spans mean "this file", not "this text".
        let whole_file = Diagnostics(vec![
            at("MINT0202", "a.mint", source, 0, 0),
            at("MINT0731", "a.mint", source, 0, 0),
        ])
        .normalized();
        assert_eq!(whole_file.0.len(), 2);
        // A warning on a span does not hide an error on it, or the reverse.
        let mixed = Diagnostics(vec![
            at("MINT1214", "a.mint", source, 4, 7).warning(),
            at("MINT1206", "a.mint", source, 4, 7),
        ])
        .normalized();
        assert_eq!(mixed.0.len(), 2);
    }
}
