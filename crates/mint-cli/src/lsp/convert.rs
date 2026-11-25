//! Mint diagnostics as LSP diagnostics.
use super::text::{self, Encoding};
use mint_core::diagnostics::{Certainty, Diagnostic, Severity};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// LSP `DiagnosticSeverity`.
pub const ERROR: u8 = 1;
pub const WARNING: u8 = 2;
pub const INFORMATION: u8 = 3;

/// The file a diagnostic is about, absolute.
pub fn file_of(diagnostic: &Diagnostic, root: &Path) -> PathBuf {
    let path = PathBuf::from(&diagnostic.file);
    if path.is_absolute() {
        path
    } else {
        root.join(path)
    }
}

/// The locations named by a `related` entry: `<file>:<line>`, several joined
/// by ` and `. `None` when the entry is prose.
fn related_locations(related: &str) -> Option<Vec<(String, usize)>> {
    related
        .split(" and ")
        .map(|piece| {
            let (file, line) = piece.trim().rsplit_once(':')?;
            let line: usize = line.parse().ok().filter(|line| *line > 0)?;
            (!file.is_empty()).then(|| (file.to_owned(), line))
        })
        .collect()
}

/// What the client can show, from its `initialize` capabilities.
#[derive(Clone, Copy, Debug, Default)]
pub struct Client {
    /// `textDocument.publishDiagnostics.relatedInformation`
    pub related_information: bool,
}

/// One Mint diagnostic in LSP form.
///
/// * `range`: the marked text on its line (the whole name when the check
///   reported only where a name starts, as in the terminal output);
/// * `severity`: error or warning. A lint's level is already applied by the
///   build (`deny` and `forbid` make it an error, `allow` removes it);
/// * `code`: the `MINTxxxx` code; `source`: `mint`;
/// * `message`: the message, then the fix when Mint is sure, or the list of
///   possible causes when it is not, then the notes;
/// * `data`: `certainty`, `applicability`, and `fix` / `causes` / `lint` as in
///   `mint check --message-format json`;
/// * `relatedInformation`: the related locations, when the client shows them
///   (otherwise they are lines of the message).
///
/// `source` is the text of the file as the compiler read it (`None` when it
/// cannot be read; the range is then the reported position, zero wide).
pub fn to_lsp(
    diagnostic: &Diagnostic,
    source: Option<&str>,
    root: &Path,
    encoding: Encoding,
    client: Client,
) -> Value {
    let view = diagnostic.view(source);
    let range = match source {
        Some(source) => text::range(source, view.line, view.column, view.width, encoding),
        None => json!({
            "start": text::position(view.line - 1, (view.column - 1) as u64),
            "end": text::position(view.line - 1, (view.column - 1) as u64),
        }),
    };
    let mut message = diagnostic.message.clone();
    if diagnostic.certainty == Certainty::Definite {
        if !diagnostic.fix.is_empty() {
            message.push_str("\nhelp: ");
            message.push_str(&diagnostic.fix);
        }
    } else if !diagnostic.causes.is_empty() {
        message.push_str("\npossible causes (Mint cannot tell which applies; check each):");
        for cause in &diagnostic.causes {
            message.push_str("\n- ");
            message.push_str(cause);
        }
    }
    for note in &diagnostic.notes {
        message.push_str("\nnote: ");
        message.push_str(note);
    }
    let mut related = Vec::new();
    for entry in &diagnostic.related {
        match related_locations(entry).filter(|_| client.related_information) {
            Some(locations) => {
                for (file, line) in locations {
                    let path = PathBuf::from(&file);
                    let path = if path.is_absolute() {
                        path
                    } else {
                        root.join(path)
                    };
                    related.push(json!({
                        "location": {
                            "uri": text::path_to_uri(&path),
                            "range": {
                                "start": text::position(line - 1, 0),
                                "end": text::position(line - 1, 0),
                            },
                        },
                        "message": "related location",
                    }));
                }
            }
            None => {
                message.push_str("\nrelated: ");
                message.push_str(entry);
            }
        }
    }
    let mut data = json!({
        "certainty": diagnostic.certainty,
        "applicability": diagnostic.applicability,
        "causes": diagnostic.causes,
    });
    if !diagnostic.fix.is_empty() {
        data["fix"] = json!(diagnostic.fix);
    }
    if let Some(lint) = mint_core::lints::find(diagnostic.code) {
        data["lint"] = json!({
            "name": lint.name,
            "category": lint.category,
            "stage": lint.stage.as_str(),
        });
    }
    let mut value = json!({
        "range": range,
        "severity": match diagnostic.severity {
            Severity::Error => ERROR,
            Severity::Warning => WARNING,
        },
        "code": diagnostic.code,
        "source": "mint",
        "message": message,
        "data": data,
    });
    if !related.is_empty() {
        value["relatedInformation"] = json!(related);
    }
    value
}

/// Whether a diagnostic waits for a save (D137).
///
/// A lint's stage decides when it appears: `save`-stage lints are reported
/// for unsaved text, `compile` and `post-compile` lints for saved text. This
/// holds whatever the lint's level is, so a lint raised to `deny` waits for
/// the save like the warning it was. Everything that is not a lint is an
/// error in the text and is reported at once.
pub fn waits_for_save(diagnostic: &Diagnostic) -> bool {
    mint_core::lints::find(diagnostic.code)
        .is_some_and(|lint| lint.stage != mint_core::lints::Stage::Save)
}
