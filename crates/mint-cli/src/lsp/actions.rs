//! `textDocument/codeAction`: quick fixes for the diagnostics the editor
//! sends in `context.diagnostics`.
//!
//! Today there is one fix, and it is the one Luau itself names: an unused
//! local (`Luau.LocalUnused`) or import (`Luau.ImportUnused`) whose message
//! says the name can be silenced by prefixing it with `_`. The action checks
//! that the diagnostic starts on that exact word before it offers anything.
use super::server::Server;
use super::text;
use serde_json::{Value, json};

fn is_word(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}

/// The first `'...'` word of a message, when it is an identifier.
fn quoted_name(message: &str) -> Option<&str> {
    let start = message.find('\'')? + 1;
    let end = message[start..].find('\'')? + start;
    let name = &message[start..end];
    (!name.is_empty()
        && name
            .chars()
            .next()
            .is_some_and(|ch| ch.is_ascii_alphabetic() || ch == '_')
        && name.chars().all(is_word))
    .then_some(name)
}

impl Server {
    pub(super) fn code_actions(&self, params: &Value) -> Value {
        let Some(uri) = params["textDocument"]["uri"].as_str() else {
            return Value::Null;
        };
        let Some(document) = self.documents.get(uri) else {
            return Value::Null;
        };
        let original = mint_core::paths::normalise_text(&document.text);
        let text = super::syntax::canonical_text(
            &document.root.clone().unwrap_or_default(),
            &document.path,
            &original,
        );
        let starts = text::line_starts(&text);
        let mut actions: Vec<Value> = Vec::new();
        let mut seen: Vec<(u64, u64, String)> = Vec::new();
        for diagnostic in params["context"]["diagnostics"]
            .as_array()
            .into_iter()
            .flatten()
        {
            let Some(code) = diagnostic["code"].as_str() else {
                continue;
            };
            if !matches!(code, "Luau.LocalUnused" | "Luau.ImportUnused") {
                continue;
            }
            let Some(message) = diagnostic["message"].as_str() else {
                continue;
            };
            if !message.contains("is never used") {
                continue;
            }
            let Some(name) = quoted_name(message) else {
                continue;
            };
            if name.starts_with('_') {
                continue;
            }
            let Some(line) = diagnostic["range"]["start"]["line"].as_u64() else {
                continue;
            };
            let Some(character) = diagnostic["range"]["start"]["character"].as_u64() else {
                continue;
            };
            let row = usize::try_from(line).unwrap_or(usize::MAX);
            if row >= starts.len() {
                continue;
            }
            let content = text::line_text(&text, &starts, row);
            let column = text::column(content, character, self.encoding);
            let chars: Vec<char> = content.chars().collect();
            let at = column.saturating_sub(1);
            let wanted: Vec<char> = name.chars().collect();
            let on_name = at + wanted.len() <= chars.len()
                && chars[at..at + wanted.len()] == wanted[..]
                && (at == 0 || !is_word(chars[at - 1]))
                && !chars.get(at + wanted.len()).copied().is_some_and(is_word);
            if !on_name {
                continue;
            }
            let key = (line, character, name.to_owned());
            if seen.contains(&key) {
                continue;
            }
            seen.push(key);
            let range = json!({
                "start": text::position(row, character),
                "end": text::position(row, text::character(content, at + wanted.len() + 1, self.encoding)),
            });
            actions.push(json!({
                "title": format!("Prefix unused variable '{name}' with '_'"),
                "kind": "quickfix",
                "diagnostics": [diagnostic],
                "edit": {"changes": {uri: [{"range": range, "newText": format!("_{name}")}]}},
            }));
        }
        json!(actions)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_name_the_luau_message_quotes() {
        assert_eq!(
            quoted_name("Variable 'left' is never used; prefix with '_' to silence"),
            Some("left")
        );
        assert_eq!(quoted_name("no name here"), None);
        assert_eq!(quoted_name("Variable '1bad' is never used"), None);
    }
}
