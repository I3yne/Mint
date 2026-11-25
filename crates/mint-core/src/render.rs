//! The human renderer for diagnostics (Round 5 M6).
//!
//! One diagnostic looks like this:
//!
//! ```text
//! error[MINT0314]: super calls use dot syntax
//!  --> src/Enemy.mint:7:5
//!   |
//! 7 |     super:Up()
//!   |     ^^^^^
//!   |
//!   = help: call super.Up(...) with a dot
//! ```
//!
//! When Mint is not sure what is wrong there is no `help` line. The possible
//! causes are listed instead, and nothing is worded as an instruction:
//!
//! ```text
//!   = possible causes (Mint cannot tell which applies; check each):
//!     - the name is misspelled
//!     - the local, member or class has not been declared
//! ```
//!
//! The renderer works on a [`View`], which is plain data, so the build's own
//! diagnostics and the analyzer findings that `mint check` maps back to
//! `.mint` lines are drawn by the same code.
use crate::diagnostics::Severity;

/// Tabs are drawn as this many spaces so the underline lines up.
const TAB: &str = "    ";

/// Another place the diagnostic refers to, shown with its own source line.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Secondary {
    pub file: String,
    pub line: usize,
    /// The text of that line, when the file could be read.
    pub source_line: Option<String>,
    pub label: String,
}

/// Everything the renderer needs to draw one diagnostic.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct View {
    pub warning: bool,
    pub code: String,
    pub message: String,
    pub file: String,
    /// 1-based line and column; the column counts characters.
    pub line: usize,
    pub column: usize,
    /// Characters to underline on that line. Zero draws a single caret.
    pub width: usize,
    /// The text of the line, when the source is available.
    pub source_line: Option<String>,
    /// A short remark drawn after the underline.
    pub label: String,
    /// The fix. Only set when Mint is sure.
    pub fix: String,
    /// What may be wrong when Mint is not sure. Drawn instead of a fix.
    pub causes: Vec<String>,
    pub notes: Vec<String>,
    pub secondary: Vec<Secondary>,
}

impl View {
    pub fn severity(&self) -> Severity {
        if self.warning {
            Severity::Warning
        } else {
            Severity::Error
        }
    }
}

struct Paint {
    color: bool,
}

impl Paint {
    fn wrap(&self, code: &str, text: &str) -> String {
        if self.color && !text.is_empty() {
            format!("\u{1b}[{code}m{text}\u{1b}[0m")
        } else {
            text.to_owned()
        }
    }
    fn severity(&self, warning: bool, text: &str) -> String {
        self.wrap(if warning { "1;33" } else { "1;31" }, text)
    }
    fn bold(&self, text: &str) -> String {
        self.wrap("1", text)
    }
    fn frame(&self, text: &str) -> String {
        self.wrap("1;34", text)
    }
}

/// How many terminal cells a character takes: two for East Asian wide and
/// fullwidth characters, none for combining marks, one otherwise. A small
/// table of the common ranges, not the full Unicode data.
fn cells(ch: char) -> usize {
    match ch as u32 {
        0x0300..=0x036F | 0x200B..=0x200D | 0xFE00..=0xFE0F => 0,
        0x1100..=0x115F
        | 0x2E80..=0xA4CF
        | 0xAC00..=0xD7A3
        | 0xF900..=0xFAFF
        | 0xFE30..=0xFE4F
        | 0xFF00..=0xFF60
        | 0xFFE0..=0xFFE6
        | 0x1F300..=0x1FAFF
        | 0x20000..=0x3FFFD => 2,
        _ => 1,
    }
}

/// The line as drawn (tabs widened, control characters blanked), and the
/// cell at which character `column` (0-based) starts.
fn widen(line: &str, column: usize) -> (String, usize) {
    let mut text = String::with_capacity(line.len());
    let mut width = 0;
    let mut offset = None;
    let mut count = 0;
    for (index, ch) in line.chars().enumerate() {
        if index == column {
            offset = Some(width);
        }
        count = index + 1;
        match ch {
            '\t' => {
                text.push_str(TAB);
                width += TAB.len();
            }
            // Control characters would move the cursor; draw them as a space.
            ch if ch.is_control() => {
                text.push(' ');
                width += 1;
            }
            ch => {
                text.push(ch);
                width += cells(ch);
            }
        }
    }
    // A column past the end of the line (end of file) is drawn past the text.
    (text, offset.unwrap_or(width + column.saturating_sub(count)))
}

/// One source line with a row of marks under part of it.
struct Snippet<'a> {
    line: usize,
    text: &'a str,
    /// 0-based character column where the marks start, and how many
    /// characters they cover (at least one mark is drawn).
    column: usize,
    width: usize,
    mark: char,
    label: &'a str,
    /// `Some(warning)` paints in the severity colour, `None` in the frame's.
    severity: Option<bool>,
}

impl Snippet<'_> {
    fn draw(&self, out: &mut String, paint: &Paint, gutter: usize) {
        let (shown, start) = widen(self.text, self.column);
        let (_, end) = widen(self.text, self.column + self.width.max(1));
        let underline: String =
            std::iter::repeat_n(self.mark, end.saturating_sub(start).max(1)).collect();
        let tint = |text: &str| match self.severity {
            Some(warning) => paint.severity(warning, text),
            None => paint.frame(text),
        };
        let mut marks = tint(&underline);
        if !self.label.is_empty() {
            marks.push(' ');
            marks.push_str(&tint(self.label));
        }
        let bar = paint.frame("|");
        // No trailing space after the bar on an empty line.
        let shown = shown.trim_end();
        out.push_str(&format!(
            "{} {bar}{}{shown}\n",
            paint.frame(&format!("{:>gutter$}", self.line)),
            if shown.is_empty() { "" } else { " " }
        ));
        out.push_str(&format!(
            "{:gutter$} {bar} {}{marks}\n",
            "",
            " ".repeat(start)
        ));
    }
}

/// Draw one diagnostic. `color` adds ANSI colours; the text is otherwise
/// identical, so the uncoloured form is what the golden tests pin.
pub fn render(view: &View, color: bool) -> String {
    let paint = Paint { color };
    let kind = if view.warning { "warning" } else { "error" };
    let mut out = format!(
        "{}{}\n",
        paint.severity(view.warning, &format!("{kind}[{}]", view.code)),
        paint.bold(&format!(": {}", view.message))
    );
    let widest = view
        .secondary
        .iter()
        .map(|secondary| secondary.line)
        .chain([view.line])
        .max()
        .unwrap_or(1);
    let gutter = widest.to_string().len();
    let pad = " ".repeat(gutter);
    let bar = paint.frame("|");
    out.push_str(&format!(
        "{pad}{} {}:{}:{}\n",
        paint.frame("-->"),
        view.file,
        view.line,
        view.column
    ));
    let mut framed = false;
    if let Some(text) = &view.source_line {
        out.push_str(&format!("{pad} {bar}\n"));
        Snippet {
            line: view.line,
            text,
            column: view.column.saturating_sub(1),
            width: view.width,
            mark: '^',
            label: &view.label,
            severity: Some(view.warning),
        }
        .draw(&mut out, &paint, gutter);
        framed = true;
    }
    for secondary in &view.secondary {
        out.push_str(&format!(
            "{pad}{} {}:{}\n",
            paint.frame(":::"),
            secondary.file,
            secondary.line
        ));
        if let Some(text) = &secondary.source_line {
            out.push_str(&format!("{pad} {bar}\n"));
            let indent = text.chars().take_while(|ch| ch.is_whitespace()).count();
            Snippet {
                line: secondary.line,
                text,
                column: indent,
                width: text.trim().chars().count(),
                mark: '-',
                label: &secondary.label,
                severity: None,
            }
            .draw(&mut out, &paint, gutter);
            framed = true;
        }
    }
    let equals = paint.frame("=");
    let mut footer = String::new();
    if !view.causes.is_empty() {
        // Not sure what is wrong: no instruction, only what to look at.
        footer.push_str(&format!(
            "{pad} {equals} {}\n",
            paint.bold("possible causes (Mint cannot tell which applies; check each):")
        ));
        for cause in &view.causes {
            footer.push_str(&format!("{pad}   - {cause}\n"));
        }
    } else if !view.fix.is_empty() {
        footer.push_str(&format!(
            "{pad} {equals} {}: {}\n",
            paint.bold("help"),
            view.fix
        ));
    }
    for note in &view.notes {
        footer.push_str(&format!("{pad} {equals} {}: {note}\n", paint.bold("note")));
    }
    if framed && !footer.is_empty() {
        out.push_str(&format!("{pad} {bar}\n"));
    }
    out.push_str(&footer);
    out
}

/// Turn the `related: <file>:<line>` notes of a view into secondary locations
/// with their source lines. `read` returns the text of a file, or `None`. A
/// note that does not name locations stays a note.
pub fn attach_related(view: &mut View, read: impl Fn(&str) -> Option<String>) {
    let notes = std::mem::take(&mut view.notes);
    for note in notes {
        let locations = note.strip_prefix("related: ").and_then(|text| {
            text.split(" and ")
                .map(|piece| {
                    let (file, line) = piece.trim().rsplit_once(':')?;
                    let line: usize = line.parse().ok().filter(|line| *line > 0)?;
                    (!file.is_empty()).then(|| (file.to_owned(), line))
                })
                .collect::<Option<Vec<_>>>()
        });
        let Some(locations) = locations else {
            view.notes.push(note);
            continue;
        };
        for (file, line) in locations {
            // The primary location is already drawn.
            if file == view.file && line == view.line {
                continue;
            }
            let source_line =
                read(&file).and_then(|text| text.lines().nth(line - 1).map(str::to_owned));
            view.secondary.push(Secondary {
                file,
                line,
                source_line,
                label: "related".to_owned(),
            });
        }
    }
}

/// The closing line of a run: how many errors and warnings were reported.
pub fn summary(errors: usize, warnings: usize, color: bool) -> String {
    let paint = Paint { color };
    let count = |n: usize, word: &str| format!("{n} {word}{}", if n == 1 { "" } else { "s" });
    match (errors, warnings) {
        (0, 0) => String::new(),
        (0, warnings) => format!(
            "{}{}",
            paint.severity(true, "warning"),
            paint.bold(&format!(": {} reported", count(warnings, "warning")))
        ),
        (errors, 0) => format!(
            "{}{}",
            paint.severity(false, "error"),
            paint.bold(&format!(": {} reported", count(errors, "error")))
        ),
        (errors, warnings) => format!(
            "{}{}",
            paint.severity(false, "error"),
            paint.bold(&format!(
                ": {} and {} reported",
                count(errors, "error"),
                count(warnings, "warning")
            ))
        ),
    }
}

/// Whether to colour output written to a terminal. `NO_COLOR` (any non-empty
/// value) switches colour off; `CLICOLOR_FORCE` (non-empty, not `0`) switches
/// it on even when the output is not a terminal.
pub fn use_color(is_terminal: bool, env: impl Fn(&str) -> Option<String>) -> bool {
    if env("NO_COLOR").is_some_and(|value| !value.is_empty()) {
        return false;
    }
    if env("CLICOLOR_FORCE").is_some_and(|value| !value.is_empty() && value != "0") {
        return true;
    }
    is_terminal && env("TERM").is_none_or(|term| term != "dumb")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view() -> View {
        View {
            code: "MINT0314".into(),
            message: "super calls use dot syntax".into(),
            file: "src/Enemy.mint".into(),
            line: 7,
            column: 5,
            width: 5,
            source_line: Some("    super:Up()".into()),
            fix: "call super.Up(...) with a dot".into(),
            ..View::default()
        }
    }

    #[test]
    fn a_definite_error_shows_the_line_the_underline_and_the_fix() {
        assert_eq!(
            render(&view(), false),
            "\
error[MINT0314]: super calls use dot syntax
 --> src/Enemy.mint:7:5
  |
7 |     super:Up()
  |     ^^^^^
  |
  = help: call super.Up(...) with a dot
"
        );
    }

    #[test]
    fn an_uncertain_diagnostic_lists_causes_and_never_a_help_line() {
        let mut uncertain = view();
        uncertain.warning = true;
        uncertain.code = "MINT0410".into();
        uncertain.causes = vec!["first cause".into(), "second cause".into()];
        // Even if a fix were present, causes win: a guess is never an order.
        let text = render(&uncertain, false);
        assert_eq!(
            text,
            "\
warning[MINT0410]: super calls use dot syntax
 --> src/Enemy.mint:7:5
  |
7 |     super:Up()
  |     ^^^^^
  |
  = possible causes (Mint cannot tell which applies; check each):
    - first cause
    - second cause
"
        );
        assert!(!text.contains("help"));
    }

    #[test]
    fn the_gutter_grows_with_the_line_number_and_notes_follow_the_help() {
        let mut wide = view();
        wide.line = 1204;
        wide.notes = vec![
            "lint `a::b` is `deny` (the default)".into(),
            "second".into(),
        ];
        wide.label = "here".into();
        assert_eq!(
            render(&wide, false),
            "\
error[MINT0314]: super calls use dot syntax
    --> src/Enemy.mint:1204:5
     |
1204 |     super:Up()
     |     ^^^^^ here
     |
     = help: call super.Up(...) with a dot
     = note: lint `a::b` is `deny` (the default)
     = note: second
"
        );
    }

    #[test]
    fn tabs_wide_characters_and_out_of_range_columns_keep_the_underline_aligned() {
        let mut tabbed = view();
        tabbed.source_line = Some("\t\tsuper:Up()".into());
        tabbed.column = 3;
        let text = render(&tabbed, false);
        assert!(
            text.contains("7 |         super:Up()\n  |         ^^^^^\n"),
            "{text}"
        );

        // Wide characters take two cells, so the underline moves with them.
        let mut wide = view();
        wide.source_line = Some("print(\"世界\", hpp)".into());
        wide.column = 13;
        wide.width = 3;
        let text = render(&wide, false);
        assert!(
            text.contains("7 | print(\"世界\", hpp)\n  |               ^^^\n"),
            "{text}"
        );
        wide.column = 8;
        wide.width = 2;
        assert!(render(&wide, false).contains("\n  |        ^^^^\n"));

        // Columns count characters, not bytes: 'é' is one column.
        let mut accented = view();
        accented.source_line = Some("é = súper:Up()".into());
        accented.column = 5;
        accented.width = 5;
        let text = render(&accented, false);
        assert!(
            text.contains("7 | é = súper:Up()\n  |     ^^^^^\n"),
            "{text}"
        );

        // A zero-width span draws one caret; a column past the end of the
        // line (end of file) still draws, one past the text.
        let mut empty = view();
        empty.width = 0;
        empty.column = 15;
        let text = render(&empty, false);
        assert!(
            text.contains("7 |     super:Up()\n  |               ^\n"),
            "{text}"
        );
        let mut blank = view();
        blank.source_line = Some(String::new());
        blank.column = 1;
        blank.width = 0;
        assert!(render(&blank, false).contains("7 |\n  | ^\n"));
        // A control character in the source cannot move the cursor.
        let mut control = view();
        control.source_line = Some("a\u{1b}[2Jb".into());
        assert!(!render(&control, false).contains('\u{1b}'));
    }

    #[test]
    fn without_a_source_line_only_the_location_and_the_help_are_shown() {
        let mut bare = view();
        bare.source_line = None;
        assert_eq!(
            render(&bare, false),
            "\
error[MINT0314]: super calls use dot syntax
 --> src/Enemy.mint:7:5
  = help: call super.Up(...) with a dot
"
        );
        bare.fix.clear();
        assert_eq!(
            render(&bare, false),
            "error[MINT0314]: super calls use dot syntax\n --> src/Enemy.mint:7:5\n"
        );
    }

    #[test]
    fn a_secondary_location_shows_its_own_line_with_a_dashed_underline() {
        let mut two = view();
        two.secondary = vec![
            Secondary {
                file: "src/Other.mint".into(),
                line: 12,
                source_line: Some("  className Enemy".into()),
                label: "the other declaration".into(),
            },
            Secondary {
                file: "src/Gone.mint".into(),
                line: 3,
                source_line: None,
                label: "unused".into(),
            },
        ];
        assert_eq!(
            render(&two, false),
            "\
error[MINT0314]: super calls use dot syntax
  --> src/Enemy.mint:7:5
   |
 7 |     super:Up()
   |     ^^^^^
  ::: src/Other.mint:12
   |
12 |   className Enemy
   |   --------------- the other declaration
  ::: src/Gone.mint:3
   |
   = help: call super.Up(...) with a dot
"
        );
    }

    #[test]
    fn colour_changes_no_text() {
        let mut full = view();
        full.notes = vec!["a note".into()];
        full.secondary = vec![Secondary {
            file: "b.mint".into(),
            line: 1,
            source_line: Some("x".into()),
            label: "there".into(),
        }];
        let coloured = render(&full, true);
        assert!(coloured.contains("\u{1b}[1;31merror[MINT0314]\u{1b}[0m"));
        assert!(coloured.contains("\u{1b}[1;34m-->\u{1b}[0m"));
        let mut plain = String::new();
        let mut rest = coloured.as_str();
        while let Some(start) = rest.find('\u{1b}') {
            plain.push_str(&rest[..start]);
            let end = rest[start..].find('m').unwrap();
            rest = &rest[start + end + 1..];
        }
        plain.push_str(rest);
        assert_eq!(plain, render(&full, false));
        let mut warning = view();
        warning.warning = true;
        assert!(render(&warning, true).contains("\u{1b}[1;33mwarning[MINT0314]\u{1b}[0m"));
        assert!(!render(&warning, false).contains('\u{1b}'));
    }

    #[test]
    fn summary_counts_and_pluralises() {
        assert_eq!(summary(0, 0, false), "");
        assert_eq!(summary(1, 0, false), "error: 1 error reported");
        assert_eq!(summary(5, 0, false), "error: 5 errors reported");
        assert_eq!(summary(0, 1, false), "warning: 1 warning reported");
        assert_eq!(
            summary(2, 3, false),
            "error: 2 errors and 3 warnings reported"
        );
        assert!(summary(1, 0, true).starts_with("\u{1b}[1;31merror\u{1b}[0m"));
    }

    #[test]
    fn colour_follows_no_color_then_force_then_the_terminal() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |name: &str| {
                pairs
                    .iter()
                    .find(|(key, _)| *key == name)
                    .map(|(_, value)| (*value).to_owned())
            }
        };
        assert!(use_color(true, env(&[])));
        assert!(!use_color(false, env(&[])));
        assert!(!use_color(true, env(&[("NO_COLOR", "1")])));
        // An empty NO_COLOR does not count, per the convention.
        assert!(use_color(true, env(&[("NO_COLOR", "")])));
        assert!(use_color(false, env(&[("CLICOLOR_FORCE", "1")])));
        assert!(!use_color(false, env(&[("CLICOLOR_FORCE", "0")])));
        // NO_COLOR wins over a forced colour.
        assert!(!use_color(
            true,
            env(&[("NO_COLOR", "1"), ("CLICOLOR_FORCE", "1")])
        ));
        assert!(!use_color(true, env(&[("TERM", "dumb")])));
    }

    #[test]
    fn related_notes_that_name_locations_become_secondary_snippets() {
        let mut both = view();
        both.notes = vec![
            "related: src/A.mint:2 and src/Enemy.mint:7".into(),
            "related: see the docs".into(),
            "lint `a::b` is `warn` (the default)".into(),
            "related: C:\\game\\B.mint:1".into(),
            "related: src/A.mint:0".into(),
        ];
        attach_related(&mut both, |file| {
            (file == "src/A.mint").then(|| "className A\n  var hp = 1\n".to_owned())
        });
        assert_eq!(
            both.secondary,
            vec![
                Secondary {
                    file: "src/A.mint".into(),
                    line: 2,
                    source_line: Some("  var hp = 1".into()),
                    label: "related".into()
                },
                // A Windows path keeps its drive colon; an unreadable file
                // still shows the location.
                Secondary {
                    file: "C:\\game\\B.mint".into(),
                    line: 1,
                    source_line: None,
                    label: "related".into()
                },
            ]
        );
        // The primary location is not repeated; what is not a location stays.
        assert_eq!(
            both.notes,
            vec![
                "related: see the docs".to_owned(),
                "lint `a::b` is `warn` (the default)".to_owned(),
                "related: src/A.mint:0".to_owned()
            ]
        );
    }
}
