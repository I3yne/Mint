//! Per-project `mint.toml` canonicalisation for the language server.
//!
//! The editor buffer stays in the author's syntax; features translate it to
//! canonical Mint before asking the compiler or salvage parser, and map
//! positions, spans and formatted whitespace back to the author's text.
use mint_core::paths::normalise_text;
use mint_core::syntax::{SyntaxConfig, SyntaxMap};
use std::path::Path;

pub(super) struct Canonical {
    pub(super) text: String,
    pub(super) map: Option<SyntaxMap>,
}

pub(super) fn canonicalize(root: &Path, path: &Path, text: &str) -> Canonical {
    let config = SyntaxConfig::load(root).unwrap_or_default();
    let result = config.canonicalize(path, text);
    Canonical {
        text: result.text,
        map: result.map,
    }
}

pub(super) fn canonical_text(root: &Path, path: &Path, text: &str) -> String {
    canonicalize(root, path, text).text
}

/// The author's original text and position map for a file whose canonical
/// text is `canonical`. Prefers the file on disk when it still canonicalises
/// to the same text; otherwise falls back to the canonical text unchanged.
pub(super) fn original_for(
    root: &Path,
    path: &Path,
    canonical: &str,
) -> (String, Option<SyntaxMap>) {
    let Ok(disk) = std::fs::read_to_string(path) else {
        return (canonical.to_owned(), None);
    };
    let original = normalise_text(&disk);
    let mapped = canonicalize(root, path, &original);
    if mapped.text == canonical {
        (original, mapped.map)
    } else {
        (canonical.to_owned(), None)
    }
}

/// Format a document while keeping its own keywords and braces. The canonical
/// form is formatted for indentation, then only leading/trailing whitespace
/// is copied back onto each original line.
pub(super) fn format_text(root: &Path, path: &Path, original: &str, format: fn(&str) -> String) -> String {
    let canonical = canonicalize(root, path, original);
    let formatted = format(&canonical.text);
    if canonical.map.is_none() {
        return formatted;
    }
    let newline = if original.contains("\r\n") { "\r\n" } else { "\n" };
    let mut source: Vec<&str> = original
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .collect();
    if source.last() == Some(&"") {
        source.pop();
    }
    let mut shaped: Vec<&str> = formatted
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .collect();
    if shaped.last() == Some(&"") {
        shaped.pop();
    }
    let mut out = Vec::with_capacity(source.len());
    for (index, line) in source.iter().enumerate() {
        let content = line.trim();
        if content.is_empty() {
            out.push(String::new());
            continue;
        }
        let indent: String = shaped
            .get(index)
            .map(|line| {
                line.chars()
                    .take_while(|ch| ch.is_whitespace())
                    .collect()
            })
            .unwrap_or_default();
        out.push(format!("{indent}{content}"));
    }
    let _ = path;
    if out.is_empty() {
        String::new()
    } else {
        format!("{}{newline}", out.join(newline))
    }
}
