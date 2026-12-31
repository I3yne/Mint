//! `textDocument/formatting`: a conservative whitespace formatter for `.mint`.
//!
//! It edits whitespace only: trailing spaces and tabs, leading indentation of
//! lines outside brackets and long strings, and the final newline. It never
//! adds, removes or reorders a token. Lines inside `(...)`, `{...}`, `[...]`
//! or a long string keep their text as written.
//!
//! Indentation is block depth in 4-space steps: `func`, `on`, `function`,
//! `if ... then`, `for ... do`, `while ... do`, `repeat` and `match` open a
//! block; `end` and `until` close one; `else`, `elseif` and `case` stand one
//! level out. Enum and struct members sit one level in; interface members
//! stay at column 0. A line the formatter does not understand keeps its
//! depth count, so the lines after it still line up.
use super::server::Server;
use super::text;
use serde_json::{Value, json};

/// Whether a long bracket starts at `at`: `[`, zero or more `=`, `[`.
/// Returns its level (the number of `=`) and the byte after the opener.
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

struct LineScan {
    /// Identifier words and `@annotation` words, in order.
    words: Vec<String>,
    /// `if` keywords that start a statement (not the `if` expression).
    if_statements: i32,
    bracket_delta: i32,
    /// The line started inside a long string or long comment: it is left
    /// exactly as written.
    inside_long: bool,
}

/// Scan one line outside its strings and comments. `long` is the level of the
/// long bracket that is open across lines, if any.
fn scan_line(line: &str, long: &mut Option<usize>) -> LineScan {
    let bytes = line.as_bytes();
    let mut i = 0;
    let inside_long = long.is_some();
    if let Some(level) = *long {
        match find_close(line, 0, level) {
            Some(end) => {
                *long = None;
                i = end;
            }
            None => {
                return LineScan {
                    words: Vec::new(),
                    if_statements: 0,
                    bracket_delta: 0,
                    inside_long: true,
                };
            }
        }
    }
    let mut words = Vec::new();
    let mut if_statements = 0i32;
    let mut bracket_delta = 0i32;
    // Whether the next word can start a statement: the start of the line,
    // after `then`, `do`, `else`, `repeat` or `;`.
    let mut can_start = true;
    while i < bytes.len() {
        let c = bytes[i];
        if c.is_ascii_whitespace() {
            i += 1;
            continue;
        }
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
            can_start = false;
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
            bracket_delta += 1;
            can_start = false;
            i += 1;
            continue;
        }
        match c {
            b'(' | b'{' => bracket_delta += 1,
            b')' | b'}' | b']' => bracket_delta -= 1,
            _ => {}
        }
        if c == b'@'
            && bytes
                .get(i + 1)
                .is_some_and(|b| b.is_ascii_alphabetic() || *b == b'_')
        {
            let start = i;
            i += 2;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            words.push(line[start..i].to_owned());
            can_start = false;
            continue;
        }
        if c.is_ascii_alphabetic() || c == b'_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let word = &line[start..i];
            if word == "if" && can_start {
                if_statements += 1;
            }
            can_start = matches!(word, "then" | "do" | "else" | "repeat");
            words.push(word.to_owned());
            continue;
        }
        can_start = c == b';';
        i += 1;
    }
    LineScan {
        words,
        if_statements,
        bracket_delta,
        inside_long,
    }
}

/// `enum`, `struct`, `interface`, or `class` for everything else.
fn file_kind(text: &str) -> &'static str {
    for raw in text.lines() {
        let code = raw.split("--").next().unwrap_or(raw).trim();
        if code.is_empty() || code.starts_with('@') {
            continue;
        }
        let first = code.split_whitespace().next().unwrap_or("");
        return match first {
            "enum" => "enum",
            "struct" => "struct",
            "interface" => "interface",
            _ => "class",
        };
    }
    "class"
}

/// The formatted text: the same tokens with 4-space block indentation,
/// trailing whitespace removed, the original line ending kept and exactly one
/// newline at the end.
pub(super) fn format_text(text: &str) -> String {
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<&str> = text
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .collect();
    if lines.last() == Some(&"") {
        lines.pop();
    }
    let kind = file_kind(text);
    let mut out: Vec<String> = Vec::with_capacity(lines.len());
    let mut depth = 0i32;
    let mut bracket = 0i32;
    let mut long: Option<usize> = None;
    for raw in lines {
        let scan = scan_line(raw, &mut long);
        if scan.inside_long {
            out.push(raw.to_owned());
            continue;
        }
        let trimmed = raw.trim_end_matches([' ', '\t']);
        let code = trimmed.trim_start();
        if code.is_empty() {
            out.push(String::new());
            bracket = (bracket + scan.bracket_delta).max(0);
            continue;
        }
        let words: Vec<&str> = scan
            .words
            .iter()
            .map(String::as_str)
            .filter(|word| !word.starts_with('@'))
            .collect();
        let first = words.first().copied();
        let mut rebuilt = trimmed.to_owned();
        if bracket == 0 {
            let hanging = matches!(first, Some("else" | "elseif" | "case"));
            let closes_line = first == Some("until")
                || (first == Some("end") && !(kind == "interface" && depth == 0));
            let display = if hanging || closes_line {
                (depth - 1).max(0)
            } else {
                depth.max(0)
            };
            rebuilt = format!("{}{}", " ".repeat((display * 4) as usize), code);
        }
        // Depth is counted on lines inside brackets too: a closure body
        // (`Connect(function() ... end)`) spans both.
        let mut open = 0i32;
        let mut close = 0i32;
        open += scan.if_statements;
        for word in &words {
            match *word {
                "function" | "do" | "repeat" => open += 1,
                "until" | "end" => close += 1,
                _ => {}
            }
        }
        if kind == "class" {
            let mut index = 0;
            while words
                .get(index)
                .is_some_and(|word| matches!(*word, "private" | "static" | "override" | "reactive"))
            {
                index += 1;
            }
            if words.get(index) == Some(&"func") {
                open += 1;
            }
            if first == Some("on") {
                open += 1;
            }
        }
        if matches!(kind, "enum" | "struct")
            && matches!(first, Some("enum" | "struct"))
            && depth == 0
        {
            open += 1;
        }
        if first == Some("match") {
            open += 1;
        }
        depth = (depth + open - close).max(0);
        out.push(rebuilt);
        bracket = (bracket + scan.bracket_delta).max(0);
    }
    while out.last().is_some_and(|line| line.is_empty()) {
        out.pop();
    }
    if out.is_empty() {
        String::new()
    } else {
        format!("{}{newline}", out.join(newline))
    }
}

impl Server {
    /// `textDocument/formatting`: one edit that replaces the whole document
    /// when the formatted text differs, else no edits.
    pub(super) fn formatting(&self, params: &Value) -> Value {
        let Some(uri) = params["textDocument"]["uri"].as_str() else {
            return Value::Null;
        };
        let Some(document) = self.documents.get(uri) else {
            return Value::Null;
        };
        let original = &document.text;
        let formatted = super::syntax::format_text(
            &document.root.clone().unwrap_or_default(),
            &document.path,
            original,
            format_text,
        );
        if &formatted == original {
            return json!([]);
        }
        let starts = text::line_starts(original);
        let last_row = starts.len().saturating_sub(1);
        let last = text::line_text(original, &starts, last_row);
        json!([{
            "range": {
                "start": text::position(0, 0),
                "end": text::position(
                    last_row,
                    text::character(last, last.chars().count() + 1, self.encoding),
                ),
            },
            "newText": formatted,
        }])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indents_blocks_and_keeps_bracket_and_string_lines() {
        let messy = "className Hero\nfunc Heal(amount: number)\n  if amount > 0 then\nprint(amount)\n    elseif amount < 0 then\n  print(-amount)\n  else\n  return\nend\n  local t = {\n        a = 1,\n b = 2,\n  }\n  local text = [[\n  raw\n]]\nend   \n\n\n";
        let expected = "className Hero\nfunc Heal(amount: number)\n    if amount > 0 then\n        print(amount)\n    elseif amount < 0 then\n        print(-amount)\n    else\n        return\n    end\n    local t = {\n        a = 1,\n b = 2,\n  }\n    local text = [[\n  raw\n]]\nend\n";
        assert_eq!(format_text(messy), expected);
        assert_eq!(format_text(expected), expected, "idempotent");
    }

    #[test]
    fn formats_enum_struct_interface_match_and_on() {
        let src = "enum E\nA\nB\nend\n";
        assert_eq!(format_text(src), "enum E\n    A\n    B\nend\n");
        let src = "struct S\nx: number = 1\nend\n";
        assert_eq!(format_text(src), "struct S\n    x: number = 1\nend\n");
        let src = "interface I\nfunc F()\nend\n";
        assert_eq!(format_text(src), src);
        let src =
            "className C\nfunc F()\nmatch State\ncase A\nprint(1)\ncase B\nprint(2)\nend\nend\n";
        assert_eq!(
            format_text(src),
            "className C\nfunc F()\n    match State\n    case A\n        print(1)\n    case B\n        print(2)\n    end\nend\n"
        );
        let src = "className C\non Start()\nlocal x = 1\nend\n";
        assert_eq!(
            format_text(src),
            "className C\non Start()\n    local x = 1\nend\n"
        );
    }

    #[test]
    fn every_example_is_already_formatted() {
        fn collect(directory: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for entry in std::fs::read_dir(directory).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    collect(&path, out);
                } else if path.extension().is_some_and(|ext| ext == "mint") {
                    out.push(path);
                }
            }
        }
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
        let mut files = Vec::new();
        collect(&root, &mut files);
        files.sort();
        assert!(!files.is_empty());
        for path in files {
            let text = std::fs::read_to_string(&path).unwrap();
            let formatted = format_text(&text);
            assert_eq!(
                format_text(&formatted),
                formatted,
                "formatting is not idempotent on {}",
                path.display()
            );
            // Tab-indented examples are what the formatter changes.
            if !text.lines().any(|line| line.starts_with('\t')) {
                assert_eq!(formatted, text, "formatting changed {}", path.display());
            }
        }
    }

    #[test]
    fn keeps_crlf_and_empty_text() {
        assert_eq!(format_text(""), "");
        assert_eq!(
            format_text("className A\r\nfunc F()\r\nprint(1)\r\nend\r\n"),
            "className A\r\nfunc F()\r\n    print(1)\r\nend\r\n"
        );
    }
}
