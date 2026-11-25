//! Stable, source-mapped diagnostics. Human rendering uses ariadne; JSON is ours.
pub use crate::catalog::{Applicability, Certainty};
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
    /// How sure Mint is about what is wrong; taken from the catalog entry of
    /// `code` (D124).
    pub certainty: Certainty,
    /// What a tool may do with `fix`.
    pub applicability: Applicability,
    /// Possible causes. Filled, and `fix` left empty, exactly when `certainty`
    /// is not `Definite`.
    pub causes: Vec<String>,
    /// Extra facts, for example which setting made a lint an error.
    pub notes: Vec<String>,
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
        // The catalog decides whether this code may carry a fix (D124). When
        // Mint is not sure what is wrong, the text written at the call site is
        // dropped and the catalog's list of possible causes is reported
        // instead: an instruction that may be wrong is worse than none.
        let entry = crate::catalog::entry(code);
        let certainty = entry.map(|entry| entry.certainty).unwrap_or_default();
        let (fix, causes, applicability) = match entry {
            Some(entry) if certainty != Certainty::Definite => {
                (String::new(), entry.causes.clone(), Applicability::None)
            }
            Some(entry) => (fix.into(), Vec::new(), entry.applicability),
            None => (fix.into(), Vec::new(), Applicability::MaybeIncorrect),
        };
        Self {
            code,
            severity: Severity::Error,
            message: message.into(),
            fix,
            // The one place a diagnostic's path becomes text. `paths::display`
            // drops a Windows verbatim prefix and normalises separators, so a
            // diagnostic never shows `\\?\C:\...` or `C:\...\src/a.mint`.
            file: crate::paths::display_path(file.as_ref()),
            span,
            related: Vec::new(),
            certainty,
            applicability,
            causes,
            notes: Vec::new(),
        }
    }
    /// D124 for one diagnostic: a fix is present exactly when Mint is sure;
    /// otherwise there is no fix and at least two possible causes, none of
    /// them worded as an instruction.
    pub fn obeys_honesty_rule(&self) -> bool {
        if self.certainty == Certainty::Definite {
            !self.fix.trim().is_empty() && self.causes.is_empty()
        } else {
            self.fix.is_empty()
                && self.applicability == Applicability::None
                && self.causes.len() >= 2
                && !self
                    .causes
                    .iter()
                    .any(|cause| crate::catalog::is_imperative(cause))
        }
    }
    /// The help line of this diagnostic: the fix when Mint is sure, otherwise
    /// the possible causes, worded so that they cannot be read as an order.
    pub fn help(&self) -> String {
        if self.certainty == Certainty::Definite {
            format!("fix: {}", self.fix)
        } else {
            format!(
                "possible causes (check which applies): {}",
                self.causes.join("; ")
            )
        }
    }
    pub fn warning(mut self) -> Self {
        self.severity = Severity::Warning;
        self
    }
    /// The data the renderer draws. `source` is the text of the file this
    /// diagnostic is in; without it the source line is left out.
    pub fn view(&self, source: Option<&str>) -> crate::render::View {
        let mut view = crate::render::View {
            warning: self.severity == Severity::Warning,
            code: self.code.to_owned(),
            message: self.message.clone(),
            file: self.file.clone(),
            line: self.span.line.max(1),
            column: self.span.column.max(1),
            notes: self.notes.clone(),
            ..Default::default()
        };
        if self.certainty == Certainty::Definite {
            view.fix = self.fix.clone();
        } else {
            view.causes = self.causes.clone();
        }
        view.notes.extend(
            self.related
                .iter()
                .map(|related| format!("related: {related}")),
        );
        if let Some(source) = source {
            // Found by line number, not by byte offset, so a diagnostic that
            // was built without the text (a project-level one) still shows
            // the line it names.
            let mut start = 0;
            for (index, raw) in source.split_inclusive('\n').enumerate() {
                if index + 1 == view.line {
                    let text = raw.trim_end_matches(['\n', '\r']);
                    let end = start + text.len();
                    if (start..=end).contains(&self.span.start)
                        && source.is_char_boundary(self.span.start)
                    {
                        let stop = self.span.end.clamp(self.span.start, end);
                        if source.is_char_boundary(stop) {
                            view.width = source[self.span.start..stop].chars().count();
                        }
                        // Many checks report a position (no width, or one
                        // character), not a range. When it is the start of a
                        // name, underline the name.
                        if view.width <= 1 {
                            let rest = &source[self.span.start..end];
                            if rest.starts_with(|ch: char| ch.is_alphabetic() || ch == '_') {
                                view.width = rest
                                    .chars()
                                    .take_while(|ch| ch.is_alphanumeric() || *ch == '_')
                                    .count();
                            }
                        }
                    }
                    view.source_line = Some(text.to_owned());
                    break;
                }
                start += raw.len();
            }
            // A position just past the last line (end of file).
            if view.source_line.is_none() && view.line == source.split_inclusive('\n').count() + 1 {
                view.source_line = Some(String::new());
            }
        }
        view
    }
    /// The diagnostic drawn with its source line, without colour.
    pub fn render(&self, source: &str) -> String {
        crate::render::render(&self.view(Some(source)), false)
    }
}
impl fmt::Display for Diagnostic {
    /// The rendered form without the source line (the text is not at hand).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(crate::render::render(&self.view(None), false).trim_end())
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
            at("MINT0902", "b.mint", source, 8, 11),
            at("MINT0311", "a.mint", source, 12, 15),
            at("MINT0201", "a.mint", source, 4, 7),
            at("MINT0101", "b.mint", source, 0, 3),
            at("MINT0731", "a.mint", source, 0, 0),
            at("MINT0601", "a.mint", source, 0, 0),
        ])
        .normalized();
        assert_eq!(
            keys(&report),
            vec![
                ("a.mint".to_owned(), 1, 1, "MINT0601"),
                ("a.mint".to_owned(), 1, 1, "MINT0731"),
                ("a.mint".to_owned(), 1, 5, "MINT0201"),
                ("a.mint".to_owned(), 2, 5, "MINT0311"),
                ("b.mint".to_owned(), 1, 1, "MINT0101"),
                ("b.mint".to_owned(), 2, 1, "MINT0902"),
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

    #[test]
    fn certainty_comes_from_the_catalog_and_decides_between_fix_and_causes() {
        let sure = at("MINT0314", "a.mint", "abc\n", 0, 3);
        assert_eq!(sure.certainty, Certainty::Definite);
        assert_eq!(sure.applicability, Applicability::MaybeIncorrect);
        assert_eq!(sure.fix, "fix");
        assert!(sure.causes.is_empty());
        assert_eq!(sure.help(), "fix: fix");

        // The call site's fix text is dropped for a code Mint is not sure about.
        let unsure = at("MINT0320", "a.mint", "abc\n", 0, 3);
        assert_eq!(unsure.certainty, Certainty::Probable);
        assert_eq!(unsure.applicability, Applicability::None);
        assert!(unsure.fix.is_empty());
        assert!(unsure.causes.len() >= 2);
        assert!(
            unsure
                .help()
                .starts_with("possible causes (check which applies): the name is misspelled; ")
        );
        assert!(!unsure.help().contains("fix"));

        // Changing severity does not change certainty.
        let warning = at("MINT1214", "a.mint", "abc\n", 0, 3).warning();
        assert_eq!(warning.certainty, Certainty::Possible);
        assert!(warning.fix.is_empty());
    }

    #[test]
    fn every_catalog_code_obeys_the_honesty_rule_when_reported() {
        for entry in crate::catalog::entries() {
            let code: &'static str = Box::leak(entry.code.clone().into_boxed_str());
            let diagnostic = Diagnostic::error(
                code,
                "a.mint",
                "abc\n",
                Span::new("abc\n", 0, 3),
                "message",
                "do this",
            );
            assert!(diagnostic.obeys_honesty_rule(), "{code}: {diagnostic:?}");
            assert_eq!(diagnostic.certainty, entry.certainty);
            let text = diagnostic.to_string();
            assert_eq!(
                text.contains("do this"),
                entry.certainty == Certainty::Definite,
                "{code}"
            );
            let rendered = diagnostic.render("abc\n");
            assert_eq!(
                rendered.contains("do this"),
                entry.certainty == Certainty::Definite,
                "{code}"
            );
        }
    }

    #[test]
    fn the_honesty_rule_rejects_a_fix_on_an_uncertain_diagnostic() {
        // Negative control: build the forbidden combinations by hand.
        let mut forged = at("MINT0320", "a.mint", "abc\n", 0, 3);
        forged.fix = "rename it".into();
        assert!(!forged.obeys_honesty_rule());
        let mut order = at("MINT0320", "a.mint", "abc\n", 0, 3);
        order.causes = vec!["rename the local".into(), "the name is misspelled".into()];
        assert!(!order.obeys_honesty_rule());
        let mut single = at("MINT0320", "a.mint", "abc\n", 0, 3);
        single.causes.truncate(1);
        assert!(!single.obeys_honesty_rule());
        let mut silent = at("MINT0314", "a.mint", "abc\n", 0, 3);
        silent.fix.clear();
        assert!(!silent.obeys_honesty_rule());
    }

    #[test]
    fn view_finds_the_line_and_measures_the_underline_in_characters() {
        let source = "className A\nvar héllo = wörld + 1\n";
        let start = source.find("wörld").unwrap();
        // A range: its own width, in characters.
        let ranged = at("MINT0314", "a.mint", source, start, start + "wörld".len());
        let view = ranged.view(Some(source));
        assert_eq!((view.line, view.column, view.width), (2, 13, 5));
        assert_eq!(view.source_line.as_deref(), Some("var héllo = wörld + 1"));
        // A position at the start of a name underlines the name ...
        let point = at("MINT0314", "a.mint", source, start, start);
        assert_eq!(point.view(Some(source)).width, 5);
        let one = at("MINT0314", "a.mint", source, start, start + 1);
        assert_eq!(one.view(Some(source)).width, 5);
        // ... and a position at anything else stays one caret.
        let plus = source.find('+').unwrap();
        assert_eq!(
            at("MINT0314", "a.mint", source, plus, plus)
                .view(Some(source))
                .width,
            0
        );
        // A range that runs past the line is cut at the end of the line.
        let long = at("MINT0314", "a.mint", source, start, source.len());
        assert_eq!(long.view(Some(source)).width, "wörld + 1".chars().count());
        // No source, or a source that does not have the line: no snippet,
        // and nothing panics on offsets that do not fit the text.
        assert_eq!(ranged.view(None).source_line, None);
        assert_eq!(ranged.view(Some("")).source_line, None);
        let stale = at("MINT0314", "a.mint", source, start, start + 5);
        let view = stale.view(Some("x\ny\n"));
        assert_eq!((view.source_line.as_deref(), view.width), (Some("y"), 0));
        // End of file: the position just past the last line still draws.
        let eof = at("MINT0314", "a.mint", source, source.len(), source.len());
        assert_eq!(eof.view(Some(source)).source_line.as_deref(), Some(""));
    }

    #[test]
    fn display_is_the_rendered_form_without_a_source_line() {
        let sure = at("MINT0314", "a.mint", "abc\n", 0, 3);
        assert_eq!(
            sure.to_string(),
            "error[MINT0314]: MINT0314\n --> a.mint:1:1\n  = help: fix"
        );
        let mut unsure = at("MINT1214", "a.mint", "abc\n", 0, 3).warning();
        unsure.related.push("b.mint:3".into());
        let text = unsure.to_string();
        assert!(text.starts_with("warning[MINT1214]: MINT1214\n --> a.mint:1:1\n  = possible causes (Mint cannot tell which applies; check each):\n    - "), "{text}");
        assert!(text.ends_with("\n  = note: related: b.mint:3"), "{text}");
        assert!(!text.contains("help"));
    }
}
