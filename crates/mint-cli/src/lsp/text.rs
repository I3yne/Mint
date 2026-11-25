//! Documents as the editor sees them: positions, ranges, edits and URIs.
//!
//! Mint counts lines from 1 and columns in Unicode scalar values from 1. LSP
//! counts both from 0 and measures a column in the units of the negotiated
//! encoding (UTF-16 unless the client offers something else). Every
//! conversion goes through the text of the line, and a position past the end
//! of a line or of the document is clamped, as the protocol asks.
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// The unit of `Position.character`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoding {
    Utf8,
    Utf16,
    Utf32,
}

impl Encoding {
    pub fn name(self) -> &'static str {
        match self {
            Encoding::Utf8 => "utf-8",
            Encoding::Utf16 => "utf-16",
            Encoding::Utf32 => "utf-32",
        }
    }

    /// The first encoding in the client's list that this server knows.
    /// A client that lists none gets UTF-16, the protocol's default.
    pub fn negotiate(offered: Option<&Value>) -> Self {
        offered
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .find_map(|name| match name {
                "utf-8" => Some(Encoding::Utf8),
                "utf-16" => Some(Encoding::Utf16),
                "utf-32" => Some(Encoding::Utf32),
                _ => None,
            })
            .unwrap_or(Encoding::Utf16)
    }

    fn units(self, ch: char) -> usize {
        match self {
            Encoding::Utf8 => ch.len_utf8(),
            Encoding::Utf16 => ch.len_utf16(),
            Encoding::Utf32 => 1,
        }
    }
}

/// The byte offset where each line starts. `\n`, `\r\n` and a lone `\r` each
/// end a line, as in the protocol and as in `paths::normalise_text`, so line
/// numbers agree between the editor's text and the text the compiler reads.
pub fn line_starts(text: &str) -> Vec<usize> {
    let mut starts = vec![0];
    let bytes = text.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'\n' => starts.push(at + 1),
            b'\r' => {
                if bytes.get(at + 1) == Some(&b'\n') {
                    at += 1;
                }
                starts.push(at + 1);
            }
            _ => {}
        }
        at += 1;
    }
    starts
}

/// The text of line `line` (0-based) without its line end.
pub fn line_text<'a>(text: &'a str, starts: &[usize], line: usize) -> &'a str {
    let Some(&start) = starts.get(line) else {
        return "";
    };
    let end = starts.get(line + 1).copied().unwrap_or(text.len());
    text[start..end].trim_end_matches(['\r', '\n'])
}

/// The byte offset of an LSP position, clamped into the document.
pub fn offset(
    text: &str,
    starts: &[usize],
    line: u64,
    character: u64,
    encoding: Encoding,
) -> usize {
    let line = usize::try_from(line).unwrap_or(usize::MAX);
    let Some(&start) = starts.get(line) else {
        return text.len();
    };
    let content = line_text(text, starts, line);
    let mut units = 0u64;
    for (at, ch) in content.char_indices() {
        if units >= character {
            return start + at;
        }
        units += encoding.units(ch) as u64;
    }
    start + content.len()
}

/// The LSP `character` of the 1-based scalar column `column` on a line.
pub fn character(line: &str, column: usize, encoding: Encoding) -> u64 {
    line.chars()
        .take(column.saturating_sub(1))
        .map(|ch| encoding.units(ch) as u64)
        .sum()
}

/// The 1-based scalar column of an LSP `character` on a line (clamped).
pub fn column(line: &str, character: u64, encoding: Encoding) -> usize {
    let mut units = 0u64;
    let mut column = 1;
    for ch in line.chars() {
        if units >= character {
            break;
        }
        units += encoding.units(ch) as u64;
        column += 1;
    }
    column
}

pub fn position(line: usize, character: u64) -> Value {
    json!({"line": line, "character": character})
}

/// The LSP range of `width` scalars starting at a 1-based Mint position.
/// A width of zero marks a position; the range is then empty.
pub fn range(text: &str, line: usize, column: usize, width: usize, encoding: Encoding) -> Value {
    let starts = line_starts(text);
    let row = line.saturating_sub(1);
    let content = line_text(text, &starts, row);
    json!({
        "start": position(row, character(content, column, encoding)),
        "end": position(row, character(content, column + width, encoding)),
    })
}

/// Apply the `contentChanges` of a `didChange` to a document. A change
/// without a range replaces the whole text. Returns `false` when a change is
/// not an object with a `text`; the document is then left as it was after the
/// changes before it.
pub fn apply_changes(text: &mut String, changes: &[Value], encoding: Encoding) -> bool {
    for change in changes {
        let Some(new_text) = change.get("text").and_then(Value::as_str) else {
            return false;
        };
        let Some(range) = change.get("range").filter(|range| !range.is_null()) else {
            *text = new_text.to_owned();
            continue;
        };
        let point = |name: &str| -> Option<(u64, u64)> {
            let at = range.get(name)?;
            Some((at.get("line")?.as_u64()?, at.get("character")?.as_u64()?))
        };
        let (Some(start), Some(end)) = (point("start"), point("end")) else {
            return false;
        };
        let starts = line_starts(text);
        let from = offset(text, &starts, start.0, start.1, encoding);
        let to = offset(text, &starts, end.0, end.1, encoding);
        // An inverted range is read as empty at its start.
        let to = to.max(from);
        text.replace_range(from..to, new_text);
    }
    true
}

fn hex(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%'
            && let (Some(high), Some(low)) = (
                bytes.get(at + 1).copied().and_then(hex),
                bytes.get(at + 2).copied().and_then(hex),
            )
        {
            out.push(high * 16 + low);
            at += 3;
        } else {
            out.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The file path of a `file:` URI, or `None` for any other scheme.
/// `windows` selects the drive-letter form (`file:///C:/dir` is `C:\dir`).
pub fn uri_to_path_for(uri: &str, windows: bool) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    // `file://host/share/x` names a host; `file:///x` and `file://localhost/x` do not.
    let (host, path) = match rest.find('/') {
        Some(at) => (&rest[..at], &rest[at..]),
        None => (rest, ""),
    };
    let path = percent_decode(path);
    if windows {
        let path = path.replace('/', "\\");
        if !host.is_empty() && !host.eq_ignore_ascii_case("localhost") {
            return Some(PathBuf::from(format!("\\\\{}{path}", percent_decode(host))));
        }
        // `\C:\dir` -> `C:\dir`
        let trimmed = path.strip_prefix('\\').unwrap_or(&path);
        let mut chars = trimmed.chars();
        return match (chars.next(), chars.next()) {
            (Some(drive), Some(':')) if drive.is_ascii_alphabetic() => {
                // Editors differ in the case of the drive letter; one form
                // keeps a path equal to itself.
                Some(PathBuf::from(format!(
                    "{}{}",
                    drive.to_ascii_uppercase(),
                    &trimmed[1..]
                )))
            }
            _ => Some(PathBuf::from(path)),
        };
    }
    if path.is_empty() {
        return None;
    }
    Some(PathBuf::from(path))
}

pub fn uri_to_path(uri: &str) -> Option<PathBuf> {
    uri_to_path_for(uri, cfg!(windows))
}

/// The `file:` URI of an absolute path.
pub fn path_to_uri_for(path: &str, windows: bool) -> String {
    let mut out = String::from("file://");
    let text = if windows {
        path.replace('\\', "/")
    } else {
        path.to_owned()
    };
    if windows && !text.starts_with('/') {
        out.push('/');
    }
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => {
                out.push(byte as char)
            }
            b':' if windows => out.push(':'),
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

pub fn path_to_uri(path: &Path) -> String {
    path_to_uri_for(&path.to_string_lossy(), cfg!(windows))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_end_at_every_kind_of_line_break() {
        let text = "a\nbb\r\nccc\rd";
        let starts = line_starts(text);
        assert_eq!(starts, vec![0, 2, 6, 10]);
        assert_eq!(line_text(text, &starts, 0), "a");
        assert_eq!(line_text(text, &starts, 1), "bb");
        assert_eq!(line_text(text, &starts, 2), "ccc");
        assert_eq!(line_text(text, &starts, 3), "d");
        assert_eq!(line_text(text, &starts, 4), "");
        // The compiler's normalisation gives the same lines.
        let normal = mint_core::paths::normalise_text(text);
        assert_eq!(normal.lines().collect::<Vec<_>>(), ["a", "bb", "ccc", "d"]);
    }

    #[test]
    fn columns_convert_in_every_encoding() {
        // `é` is 2 bytes and 1 UTF-16 unit; the emoji is 4 bytes and 2 units.
        let line = "aé😀b";
        for (encoding, expected) in [
            (Encoding::Utf8, [0, 1, 3, 7, 8]),
            (Encoding::Utf16, [0, 1, 2, 4, 5]),
            (Encoding::Utf32, [0, 1, 2, 3, 4]),
        ] {
            for (index, units) in expected.into_iter().enumerate() {
                assert_eq!(character(line, index + 1, encoding), units, "{encoding:?}");
                assert_eq!(column(line, units, encoding), index + 1, "{encoding:?}");
            }
        }
        // Past the end clamps to the end.
        assert_eq!(character(line, 99, Encoding::Utf16), 5);
        assert_eq!(column(line, 99, Encoding::Utf16), 5);
        // A position inside a surrogate pair belongs to the character after it.
        assert_eq!(column(line, 3, Encoding::Utf16), 4);
    }

    #[test]
    fn offsets_clamp_to_the_line_and_to_the_document() {
        let text = "ab\ncd";
        let starts = line_starts(text);
        assert_eq!(offset(text, &starts, 0, 1, Encoding::Utf16), 1);
        assert_eq!(offset(text, &starts, 0, 99, Encoding::Utf16), 2);
        assert_eq!(offset(text, &starts, 1, 0, Encoding::Utf16), 3);
        assert_eq!(offset(text, &starts, 9, 0, Encoding::Utf16), 5);
        assert_eq!(
            offset(text, &starts, u64::MAX, u64::MAX, Encoding::Utf16),
            5
        );
    }

    fn change(start: (u64, u64), end: (u64, u64), text: &str) -> Value {
        json!({"range": {"start": {"line": start.0, "character": start.1},
            "end": {"line": end.0, "character": end.1}}, "text": text})
    }

    #[test]
    fn incremental_changes_apply_in_order() {
        let mut text = "one\ntwo\nthree\n".to_owned();
        assert!(apply_changes(
            &mut text,
            &[
                change((1, 0), (1, 3), "2"),
                change((0, 3), (0, 3), "!"),
                change((2, 0), (3, 0), ""),
            ],
            Encoding::Utf16
        ));
        assert_eq!(text, "one!\n2\n");
        // A change with no range replaces everything.
        assert!(apply_changes(
            &mut text,
            &[json!({"text": "new"})],
            Encoding::Utf16
        ));
        assert_eq!(text, "new");
    }

    #[test]
    fn a_change_after_an_emoji_lands_on_a_character_boundary() {
        let mut text = "x = \"😀\" -- note".to_owned();
        // UTF-16: the closing quote is at unit 7.
        assert!(apply_changes(
            &mut text,
            &[change((0, 7), (0, 8), "'")],
            Encoding::Utf16
        ));
        assert_eq!(text, "x = \"😀' -- note");
        // A position in the middle of the pair does not split it.
        assert!(apply_changes(
            &mut text,
            &[change((0, 6), (0, 6), "!")],
            Encoding::Utf16
        ));
        assert_eq!(text, "x = \"😀!' -- note");
    }

    #[test]
    fn strange_changes_never_panic() {
        let mut text = "ab\ncd".to_owned();
        assert!(apply_changes(
            &mut text,
            &[change((5, 5), (0, 0), "X")],
            Encoding::Utf16
        ));
        assert_eq!(text, "ab\ncdX");
        assert!(!apply_changes(
            &mut text,
            &[json!({"range": 3, "text": "y"})],
            Encoding::Utf16
        ));
        assert!(!apply_changes(
            &mut text,
            &[json!({"range": {}})],
            Encoding::Utf16
        ));
        assert!(!apply_changes(&mut text, &[json!(7)], Encoding::Utf16));
        assert_eq!(text, "ab\ncdX");
    }

    #[test]
    fn uris_convert_both_ways() {
        assert_eq!(
            uri_to_path_for("file:///home/me/a%20b/C%C3%A9.mint", false),
            Some(PathBuf::from("/home/me/a b/Cé.mint"))
        );
        assert_eq!(
            path_to_uri_for("/home/me/a b/Cé.mint", false),
            "file:///home/me/a%20b/C%C3%A9.mint"
        );
        assert_eq!(
            uri_to_path_for("file:///c%3A/Users/me/x.mint", true),
            Some(PathBuf::from("C:\\Users\\me\\x.mint"))
        );
        assert_eq!(
            uri_to_path_for("file:///C:/Users/me/x.mint", true),
            Some(PathBuf::from("C:\\Users\\me\\x.mint"))
        );
        assert_eq!(
            path_to_uri_for("C:\\Users\\me\\x y.mint", true),
            "file:///C:/Users/me/x%20y.mint"
        );
        assert_eq!(
            uri_to_path_for("file://server/share/x.mint", true),
            Some(PathBuf::from("\\\\server\\share\\x.mint"))
        );
        assert_eq!(uri_to_path_for("untitled:Untitled-1", false), None);
        assert_eq!(uri_to_path_for("file://", false), None);
        // A stray percent sign is kept as it is.
        assert_eq!(
            uri_to_path_for("file:///a%zz%4", false),
            Some(PathBuf::from("/a%zz%4"))
        );
    }

    #[test]
    fn encodings_follow_the_clients_order() {
        assert_eq!(Encoding::negotiate(None), Encoding::Utf16);
        assert_eq!(Encoding::negotiate(Some(&json!([]))), Encoding::Utf16);
        assert_eq!(
            Encoding::negotiate(Some(&json!(["utf-8", "utf-16"]))),
            Encoding::Utf8
        );
        assert_eq!(
            Encoding::negotiate(Some(&json!(["x", "utf-32"]))),
            Encoding::Utf32
        );
        assert_eq!(Encoding::negotiate(Some(&json!("utf-8"))), Encoding::Utf16);
    }

    #[test]
    fn random_edits_at_random_positions_keep_the_text_valid_in_every_encoding() {
        // xorshift64*
        let mut state = 0x0bad_cafe_dead_beefu64;
        let mut next = move || {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            state.wrapping_mul(0x2545_F491_4F6C_DD1D)
        };
        let alphabet = [
            'a', 'é', '𝄞', '\n', '\r', '\t', ' ', '\u{feff}', '字', '\u{0}',
        ];
        for _ in 0..3_000 {
            let mut text: String = (0..next() % 60)
                .map(|_| alphabet[(next() % 10) as usize])
                .collect();
            let encoding =
                [Encoding::Utf8, Encoding::Utf16, Encoding::Utf32][(next() % 3) as usize];
            for _ in 0..4 {
                let mut point = || {
                    let big = next() % 9 == 0;
                    json!({
                        "line": if big { u64::MAX } else { next() % 8 },
                        "character": if big { u64::MAX - 1 } else { next() % 12 },
                    })
                };
                let (start, end) = (point(), point());
                let insert: String = (0..next() % 5)
                    .map(|_| alphabet[(next() % 10) as usize])
                    .collect();
                let before = text.chars().count();
                let change = json!({"range": {"start": start, "end": end}, "text": insert});
                assert!(apply_changes(&mut text, &[change], encoding));
                // The result is a `String`, so it is valid UTF-8 by type; an
                // edit removes a stretch and inserts the new text, no more.
                let after = text.chars().count();
                assert!(after <= before + insert.chars().count());
                assert!(text.contains(&insert));
            }
            // Positions convert both ways without leaving the line.
            let starts = line_starts(&text);
            for line in 0..starts.len() {
                let content = line_text(&text, &starts, line);
                let length = content.chars().count();
                for column in 1..=length + 1 {
                    let units = character(content, column, encoding);
                    assert_eq!(
                        super::column(content, units, encoding),
                        column,
                        "{content:?}"
                    );
                }
                assert_eq!(super::column(content, u64::MAX, encoding), length + 1);
                let far = offset(&text, &starts, line as u64, u64::MAX, encoding);
                assert!(text.is_char_boundary(far) && far <= text.len());
            }
            assert_eq!(offset(&text, &starts, u64::MAX, 0, encoding), text.len());
        }
    }
}
