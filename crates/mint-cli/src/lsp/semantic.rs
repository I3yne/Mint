//! `textDocument/semanticTokens/full`: Mint's type names, package aliases and
//! the members of the current class, in the editor's semantic token colours.
//!
//! The grammar already colours keywords, comments and strings. This adds the
//! names only the compiler knows: every class, enum, interface and struct of
//! the project when it is named in code, a `package` alias, and the fields,
//! methods and signals declared in the open file. A word the index does not
//! know is not sent, so a token never claims more than Mint can prove.
use super::features::At;
use super::server::Server;
use super::text;
use serde_json::{Value, json};

/// The legend's `tokenTypes`, in index order.
pub(super) const TOKEN_TYPES: &[&str] = &[
    "namespace",
    "class",
    "enum",
    "interface",
    "struct",
    "property",
    "method",
    "event",
    "enumMember",
];

fn token_index(name: &str) -> u32 {
    TOKEN_TYPES
        .iter()
        .position(|known| *known == name)
        .unwrap_or(0) as u32
}

struct Token {
    line: u64,
    start: u64,
    length: u64,
    kind: u32,
}

/// The byte after the `]` `=`*level `]` closer that starts at or after `from`.
fn find_close(line: &str, from: usize, level: usize) -> Option<usize> {
    let bytes = line.as_bytes();
    let mut i = from;
    while i < bytes.len() {
        if bytes[i] == b']' {
            let mut j = i + 1;
            let mut equals = 0;
            while equals < level && bytes.get(j) == Some(&b'=') {
                equals += 1;
                j += 1;
            }
            if equals == level && bytes.get(j) == Some(&b']') {
                return Some(j + 1);
            }
        }
        i += 1;
    }
    None
}

fn long_bracket_at(bytes: &[u8], at: usize) -> Option<(usize, usize)> {
    if bytes.get(at) != Some(&b'[') {
        return None;
    }
    let mut level = 0;
    let mut i = at + 1;
    while bytes.get(i) == Some(&b'=') {
        level += 1;
        i += 1;
    }
    (bytes.get(i) == Some(&b'[')).then_some((level, i + 1))
}

/// The identifiers of one line outside strings and comments, with their
/// 0-based scalar column and length. `long` is the open long bracket across
/// lines, if any.
fn line_words(line: &str, long: &mut Option<usize>) -> Vec<(String, usize, usize)> {
    let bytes = line.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    if let Some(level) = *long {
        match find_close(line, 0, level) {
            Some(end) => {
                *long = None;
                i = end;
            }
            None => return out,
        }
    }
    while i < bytes.len() {
        let c = bytes[i];
        if c == b'-' && bytes.get(i + 1) == Some(&b'-') {
            if let Some((level, after)) = long_bracket_at(bytes, i + 2) {
                match find_close(line, after, level) {
                    Some(end) => {
                        i = end;
                        continue;
                    }
                    None => {
                        *long = Some(level);
                        break;
                    }
                }
            }
            break;
        }
        if matches!(c, b'"' | b'\'' | b'`') {
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' {
                    i += 2;
                    continue;
                }
                if bytes[i] == c {
                    i += 1;
                    break;
                }
                i += 1;
            }
            continue;
        }
        if c == b'[' {
            if let Some((level, after)) = long_bracket_at(bytes, i) {
                match find_close(line, after, level) {
                    Some(end) => {
                        i = end;
                        continue;
                    }
                    None => {
                        *long = Some(level);
                        break;
                    }
                }
            }
            i += 1;
            continue;
        }
        if c.is_ascii_alphabetic() || c == b'_' {
            let start = i;
            i += 1;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            // ASCII identifiers: bytes are scalars here.
            out.push((line[start..i].to_owned(), start, i - start));
            continue;
        }
        i += 1;
    }
    out
}

impl Server {
    pub(super) fn semantic_tokens(&self, params: &Value) -> Value {
        let Some(uri) = params["textDocument"]["uri"].as_str() else {
            return Value::Null;
        };
        let Some(document) = self.documents.get(uri) else {
            return Value::Null;
        };
        let text = mint_core::paths::normalise_text(&document.text);
        let empty = json!({"data": []});
        let Some(root) = document.root.clone() else {
            return empty;
        };
        let canonical = super::syntax::canonicalize(&root, &document.path, &text);
        let at = At {
            root,
            path: document.path.clone(),
            text: canonical.text,
            original_text: text.clone(),
            map: canonical.map,
            line: 1,
            column: 1,
        };
        let info = self.semantic_info(&at);
        let kinds: Vec<(&str, u32)> = info
            .types
            .iter()
            .map(|(name, kind)| (name.as_str(), token_index(kind)))
            .collect();
        let member_kinds: Vec<(&str, u32)> = info
            .members
            .iter()
            .map(|(name, kind)| (name.as_str(), token_index(kind)))
            .collect();
        let classify = |word: &str| -> Option<u32> {
            if let Some(found) = kinds.iter().find(|(name, _)| *name == word) {
                return Some(found.1);
            }
            if info.packages.iter().any(|name| name == word) {
                return Some(token_index("namespace"));
            }
            member_kinds
                .iter()
                .find(|(name, _)| *name == word)
                .map(|(_, kind)| *kind)
        };
        let starts = text::line_starts(&text);
        let mut tokens: Vec<Token> = Vec::new();
        let mut long: Option<usize> = None;
        for row in 0..starts.len() {
            let content = text::line_text(&text, &starts, row);
            if content.is_empty() {
                continue;
            }
            for (word, start, length) in line_words(content, &mut long) {
                let Some(kind) = classify(&word) else {
                    continue;
                };
                let from = text::character(content, start + 1, self.encoding);
                let to = text::character(content, start + length + 1, self.encoding);
                if to > from {
                    tokens.push(Token {
                        line: row as u64,
                        start: from,
                        length: to - from,
                        kind,
                    });
                }
            }
        }
        let mut data: Vec<u64> = Vec::with_capacity(tokens.len() * 5);
        let mut previous_line = 0u64;
        let mut previous_start = 0u64;
        for token in tokens {
            let delta_line = token.line - previous_line;
            let delta_start = if delta_line == 0 {
                token.start - previous_start
            } else {
                token.start
            };
            data.extend([
                delta_line,
                delta_start,
                token.length,
                u64::from(token.kind),
                0,
            ]);
            previous_line = token.line;
            previous_start = token.start;
        }
        json!({"data": data})
    }
}
