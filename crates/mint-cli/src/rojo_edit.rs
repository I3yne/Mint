//! Offering and writing the Rojo mapping for the package folders
//! (Round 13 follow-up, items A and B; see docs/DECISIONS.md, D190 and D194).
//!
//! The offer concerns two folders only: `Packages` (Wally-managed; offered
//! when a `wally.toml` exists or the folder exists) and `ManualPackages`
//! (the hand-made folder; offered when the mapping file carries a `manual`
//! entry or the folder exists). `ServerPackages` and `DevPackages` are
//! never offered, never mapped by Mint and never created by Mint — their
//! snippets are read-only help text where they appear (MINT0602), and the
//! Wally installer deletes those folders on every `wally install`.
//!
//! `mint packages sync` is the only command that may write the Rojo project
//! file, and only with an explicit yes. This module implements that offer:
//! ask per offered folder which realm it maps as — shared
//! (`ReplicatedStorage`) or server (`ServerScriptService`); there is
//! deliberately no client choice, exactly as D190 decided — show the exact
//! change, and ask once.
//! The file is edited textually: the new members are inserted into the
//! existing text without re-serializing, so the developer's key order and
//! formatting are preserved exactly. The write is atomic (a temp file in
//! the same directory, then a rename, mirroring `Mapping::write`), and the
//! project file is only touched after a yes. If any part of the edit fails
//! the file is left untouched and the copy-paste snippet is printed instead.

use std::{
    io::{BufRead, Write},
    path::Path,
};

use mint_core::packages::wally::{self, WallyGap};

/// The realm a folder maps as; picks the parent instance. There is no
/// client realm: the package mapping realm is `shared`/`server`, Wally has
/// no client realm, and no verified client-only container classification
/// exists in the embedded side data — see D190 (unchanged by D194).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum OfferRealm {
    Shared,
    Server,
}

impl OfferRealm {
    fn parent(self) -> &'static str {
        match self {
            OfferRealm::Shared => "ReplicatedStorage",
            OfferRealm::Server => "ServerScriptService",
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            OfferRealm::Shared => "shared",
            OfferRealm::Server => "server",
        }
    }

    fn parse(text: &str, default: OfferRealm) -> Option<OfferRealm> {
        match text.trim().to_ascii_lowercase().as_str() {
            "" => Some(default),
            "s" | "shared" => Some(OfferRealm::Shared),
            "v" | "server" => Some(OfferRealm::Server),
            _ => None,
        }
    }
}

/// One folder the user asked to map, ready for insertion.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Insert {
    pub folder: String,
    pub rel_path: String,
    pub realm: OfferRealm,
}

/// JSON-encode a string the way serde_json does for `&str`: quote, escape
/// the two specials, the named escapes, and `\uXXXX` for the rest of the
/// control characters. Folder names come from a static list and relative
/// paths from `offered_gaps`; neither may need it, but the encoder is
/// total, so no expectation is ever required to hold.
fn json_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ch if (ch as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", ch as u32));
            }
            ch => out.push(ch),
        }
    }
    out.push('"');
    out
}

impl Insert {
    fn member_text(&self) -> String {
        format!(
            "{}: {{ \"$path\": {} }}",
            json_string(&self.folder),
            json_string(&self.rel_path),
        )
    }
}

/// The default realm for an offered folder: `shared` for both (the realm
/// table in D190's terms: `Packages` holds Wally's shared dependencies,
/// and a hand-made package is placed deliberately — ReplicatedStorage is
/// the default either way).
fn default_realm(_folder: &str) -> OfferRealm {
    OfferRealm::Shared
}

// ---------------------------------------------------------------------------
// Locating `tree.<parent>` in the original text.
//
// Insertion is textual, so all we need is the byte span of the object the
// members go into. This walker is a second, strict pass over JSON that
// serde_json has already accepted (the gap detection parsed it); if it ever
// fails on accepted input, the offer is skipped and the file is never
// edited.
// ---------------------------------------------------------------------------

fn skip_ws(bytes: &[u8], mut i: usize) -> usize {
    while matches!(bytes.get(i), Some(b' ' | b'\t' | b'\n' | b'\r')) {
        i += 1;
    }
    i
}

struct Scanned {
    decoded: String,
    next: usize,
}

fn scan_string(bytes: &[u8], i: usize) -> Result<Scanned, String> {
    // `i` is at the opening quote.
    let mut j = i + 1;
    let mut decoded = String::new();
    loop {
        let Some(byte) = bytes.get(j).copied() else {
            return Err("internal: unterminated string".into());
        };
        match byte {
            b'"' => {
                return Ok(Scanned {
                    decoded,
                    next: j + 1,
                });
            }
            b'\\' => {
                j += 1;
                let escaped = *bytes.get(j).ok_or("internal: unterminated escape")?;
                j += 1;
                match escaped {
                    b'"' => decoded.push('"'),
                    b'\\' => decoded.push('\\'),
                    b'/' => decoded.push('/'),
                    b'b' => decoded.push('\u{8}'),
                    b'f' => decoded.push('\u{c}'),
                    b'n' => decoded.push('\n'),
                    b'r' => decoded.push('\r'),
                    b't' => decoded.push('\t'),
                    b'u' => {
                        let code = scan_hex4(bytes, j)?;
                        j += 4;
                        let code = if (0xd800..0xdc00).contains(&code) {
                            // A high surrogate must be followed by \uDC00-\uDFFF.
                            if bytes.get(j) == Some(&b'\\') && bytes.get(j + 1) == Some(&b'u') {
                                let low = scan_hex4(bytes, j + 2)?;
                                if (0xdc00..0xe000).contains(&low) {
                                    j += 6;
                                    0x10000 + ((code - 0xd800) << 10) + (low - 0xdc00)
                                } else {
                                    return Err("internal: lone high surrogate".into());
                                }
                            } else {
                                return Err("internal: lone high surrogate".into());
                            }
                        } else if (0xdc00..0xe000).contains(&code) {
                            return Err("internal: lone low surrogate".into());
                        } else {
                            code
                        };
                        decoded.push(char::from_u32(code).unwrap_or('\u{fffd}'));
                    }
                    _ => return Err("internal: bad escape".into()),
                }
            }
            0x00..=0x1f => return Err("internal: control character in string".into()),
            _ => {
                let len = match byte {
                    0x00..=0x7f => 1,
                    0xc0..=0xdf => 2,
                    0xe0..=0xef => 3,
                    _ => 4,
                };
                let slice = bytes
                    .get(j..j + len)
                    .ok_or("internal: bad UTF-8 in string")?;
                decoded.push_str(std::str::from_utf8(slice).map_err(|_| "internal: bad UTF-8")?);
                j += len;
            }
        }
    }
}

fn scan_hex4(bytes: &[u8], i: usize) -> Result<u32, String> {
    let hex = bytes.get(i..i + 4).ok_or("internal: short \\u escape")?;
    u32::from_str_radix(
        std::str::from_utf8(hex).map_err(|_| "internal: bad \\u escape")?,
        16,
    )
    .map_err(|_| "internal: bad \\u escape".into())
}

fn scan_atom(bytes: &[u8], i: usize) -> Result<usize, String> {
    let mut j = i;
    while let Some(byte) = bytes.get(j) {
        match byte {
            b' ' | b'\t' | b'\n' | b'\r' | b',' | b']' | b'}' => break,
            _ => j += 1,
        }
    }
    if j == i {
        return Err("internal: empty atom".into());
    }
    Ok(j)
}

/// `(end_of_value, span_of_the_wanted_object)`.
#[allow(clippy::type_complexity)]
fn scan_value(
    bytes: &[u8],
    i: usize,
    depth: usize,
    path: &mut Vec<String>,
    wanted: &[&str],
) -> Result<(usize, Option<(usize, usize)>), String> {
    if depth > 64 {
        return Err("internal: nesting too deep".into());
    }
    let i = skip_ws(bytes, i);
    match bytes.get(i).copied() {
        Some(b'{') => scan_object(bytes, i, depth, path, wanted),
        Some(b'[') => {
            let mut j = skip_ws(bytes, i + 1);
            if bytes.get(j) == Some(&b']') {
                return Ok((j + 1, None));
            }
            loop {
                let (end, found) = scan_value(bytes, j, depth + 1, path, wanted)?;
                if found.is_some() {
                    return Ok((end, found));
                }
                j = skip_ws(bytes, end);
                match bytes.get(j).copied() {
                    Some(b',') => {
                        j = skip_ws(bytes, j + 1);
                    }
                    Some(b']') => {
                        return Ok((j + 1, None));
                    }
                    other => {
                        return Err(format!(
                            "internal: expected ',' or ']', found {}",
                            other
                                .map(|b| (b as char).to_string())
                                .unwrap_or_else(|| "end of file".into())
                        ));
                    }
                }
            }
        }
        Some(b'"') => {
            let Scanned { next, .. } = scan_string(bytes, i)?;
            Ok((next, None))
        }
        Some(_) => Ok((scan_atom(bytes, i)?, None)),
        None => Err("internal: unterminated JSON".into()),
    }
}

fn wanted_eq(path: &[String], wanted: &[&str]) -> bool {
    path.len() == wanted.len() && path.iter().map(String::as_str).eq(wanted.iter().copied())
}

fn scan_object(
    bytes: &[u8],
    i: usize,
    depth: usize,
    path: &mut Vec<String>,
    wanted: &[&str],
) -> Result<(usize, Option<(usize, usize)>), String> {
    if depth > 64 {
        return Err("internal: nesting too deep".into());
    }
    let mut j = skip_ws(bytes, i + 1);
    if bytes.get(j) == Some(&b'}') {
        return Ok((j + 1, None));
    }
    loop {
        if bytes.get(j) != Some(&b'"') {
            return Err("internal: expected a member key".into());
        }
        let Scanned { decoded, next } = scan_string(bytes, j)?;
        j = skip_ws(bytes, next);
        if bytes.get(j) != Some(&b':') {
            return Err("internal: expected ':' after a member key".into());
        }
        j = skip_ws(bytes, j + 1);
        path.push(decoded);
        let value_at = j;
        let is_wanted = wanted_eq(path, wanted);
        let (end, found) = if is_wanted {
            if bytes.get(value_at) == Some(&b'{') {
                // Found: scan this object once to learn where it ends.
                let (end, _) = scan_object(bytes, value_at, depth + 1, &mut Vec::new(), &[])?;
                path.pop();
                return Ok((end, Some((value_at, end))));
            }
            // The wanted path is not an object: the edit cannot apply.
            let (end, _) = scan_value(bytes, value_at, depth + 1, &mut Vec::new(), &[])?;
            path.pop();
            return Ok((end, None));
        } else {
            scan_value(bytes, value_at, depth + 1, path, wanted)?
        };
        if found.is_some() {
            path.pop();
            return Ok((end, found));
        }
        path.pop();
        j = skip_ws(bytes, end);
        match bytes.get(j).copied() {
            Some(b',') => {
                j = skip_ws(bytes, j + 1);
            }
            Some(b'}') => {
                return Ok((j + 1, None));
            }
            other => {
                return Err(format!(
                    "internal: expected ',' or '}}', found {}",
                    other
                        .map(|b| (b as char).to_string())
                        .unwrap_or_else(|| "end of file".into())
                ));
            }
        }
    }
}

/// The byte span `(lbrace, after_rbrace)` of `tree.<parent>` in `text`.
pub(crate) fn parent_object_span(text: &str, parent: &str) -> Result<(usize, usize), String> {
    serde_json::from_str::<serde_json::Value>(text)
        .map_err(|error| format!("the project file is not valid JSON: {error}"))?;
    let mut path = Vec::new();
    let (_, found) = scan_value(text.as_bytes(), 0, 0, &mut path, &["tree", parent])?;
    found.ok_or_else(|| format!("the project file has no \"{parent}\" object under \"tree\""))
}

/// Whether the object starting at `lbrace` already has a top-level member
/// `key` (so a second one is never written).
fn object_has_member(
    bytes: &[u8],
    lbrace: usize,
    rbrace: usize,
    key: &str,
) -> Result<bool, String> {
    let mut j = skip_ws(bytes, lbrace + 1);
    if bytes.get(j) == Some(&b'}') {
        return Ok(false);
    }
    loop {
        if bytes.get(j) != Some(&b'"') {
            return Err("internal: expected a member key".into());
        }
        let Scanned { decoded, next } = scan_string(bytes, j)?;
        if decoded == key {
            return Ok(true);
        }
        j = skip_ws(bytes, next);
        if bytes.get(j) != Some(&b':') {
            return Err("internal: expected ':' after a member key".into());
        }
        j = skip_ws(bytes, j + 1);
        let (end, _) = scan_value(bytes, j, 0, &mut Vec::new(), &[])?;
        j = skip_ws(bytes, end);
        match bytes.get(j).copied() {
            Some(b',') => {
                j = skip_ws(bytes, j + 1);
            }
            Some(b'}') => {
                return Ok(false);
            }
            _ => {
                if j >= rbrace {
                    return Err("internal: member scan ran past the object".into());
                }
                return Err("internal: expected ',' or '}'".to_owned());
            }
        }
    }
}

/// Insert each `insert`'s member into the object at `tree.<parent>` of
/// `text`, one parent object at a time, and return the new text. The input
/// must round-trip: the result is re-parsed before it is returned, and any
/// failure aborts the whole edit — the caller writes nothing.
pub(crate) fn add_mappings(text: &str, inserts: &[Insert]) -> Result<String, String> {
    let mut text = text.to_owned();
    for insert in inserts {
        let parent = insert.realm.parent();
        let (lbrace, rbrace) = parent_object_span(&text, parent)?;
        let bytes = text.as_bytes();
        if object_has_member(bytes, lbrace, rbrace, &insert.folder)? {
            return Err(format!(
                "\"{parent}\" already has a \"{}\" entry; nothing was changed",
                insert.folder
            ));
        }
        // `rbrace` is just past the closing brace; the content between the
        // braces is text[lbrace + 1..rbrace - 1].
        let close = rbrace - 1;
        let inner = &text[lbrace + 1..close];
        let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
        let multiline = inner.contains('\n');
        let line_start = text[..close]
            .rfind('\n')
            .map(|index| index + 1)
            .unwrap_or(0);
        let closing_indent = if text[line_start..close].trim().is_empty() {
            text[line_start..close].to_owned()
        } else {
            String::new()
        };
        let indent_unit =
            if !closing_indent.is_empty() && closing_indent.chars().all(|ch| ch == '\t') {
                "\t"
            } else {
                "  "
            };
        let member_indent = format!("{closing_indent}{indent_unit}");
        let member = insert.member_text();
        let last_end = inner
            .char_indices()
            .rev()
            .find(|(_, ch)| !ch.is_whitespace())
            .map(|(index, ch)| lbrace + 1 + index + ch.len_utf8());
        let (from, to, addition) = match (last_end, multiline) {
            (None, true) => (
                lbrace + 1,
                close,
                format!("{newline}{member_indent}{member}{newline}{closing_indent}"),
            ),
            (None, false) => (lbrace + 1, close, format!(" {member} ")),
            (Some(end), true) => (end, end, format!(",{newline}{member_indent}{member}")),
            (Some(end), false) => (end, end, format!(", {member}")),
        };
        text = format!("{}{}{}", &text[..from], addition, &text[to..]);
    }
    serde_json::from_str::<serde_json::Value>(&text)
        .map_err(|error| format!("the edited project file would not be valid JSON: {error}"))?;
    Ok(text)
}

/// Atomic write: temp file in the same directory, then a rename (the same
/// shape as `Mapping::write`).
pub(crate) fn write_atomic(path: &Path, text: &str) -> Result<(), String> {
    let name = path
        .file_name()
        .ok_or_else(|| format!("{} has no file name", path.display()))?
        .to_string_lossy();
    let temp = path.with_file_name(format!(".{name}.tmp-{}", std::process::id()));
    if let Err(error) = std::fs::write(&temp, text) {
        let _ = std::fs::remove_file(&temp);
        return Err(format!("{} could not be written: {error}", path.display()));
    }
    if let Err(error) = std::fs::rename(&temp, path) {
        let _ = std::fs::remove_file(&temp);
        return Err(format!("{} could not be replaced: {error}", path.display()));
    }
    Ok(())
}

/// What the offer did, for tests and for the caller's summary.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum OfferOutcome {
    /// The configured project file could not be read/parsed; a note was printed.
    ProjectUnreadable,
    /// No offered folder passes its condition, or everything is mapped;
    /// nothing was printed.
    NoGaps,
    /// The user went away or answered nothing valid; nothing was written.
    Cancelled,
    /// The user answered no at the confirmation; nothing was written.
    Declined,
    /// The file was written atomically.
    Written,
    /// Something failed; the file was left untouched and a note was printed.
    Failed,
}

fn print_gap_snippets(
    out: &mut impl Write,
    project: &Path,
    inserts: &[Insert],
) -> Result<(), String> {
    writeln!(
        out,
        "the configured Rojo project still does not map these package folders; add to the project file yourself:"
    )
    .map_err(|error| error.to_string())?;
    for insert in inserts {
        writeln!(
            out,
            "  under \"{parent}\" in {project}: {member}",
            parent = insert.realm.parent(),
            project = mint_core::paths::display_path(project),
            member = insert.member_text(),
        )
        .map_err(|error| error.to_string())?;
    }
    Ok(())
}

const PROMPT_ATTEMPTS: u32 = 3;

/// The realm question for one folder; bounded re-asking like the init
/// questions. `Ok(None)` is EOF (the user went away).
fn ask_realm(
    input: &mut impl BufRead,
    err: &mut impl Write,
    gap: &WallyGap,
) -> Result<Option<OfferRealm>, String> {
    let default = default_realm(gap.folder);
    for _ in 0..PROMPT_ATTEMPTS {
        write!(
            err,
            "  Map '{}' as which realm? (shared = ReplicatedStorage, server = ServerScriptService) [{}]: ",
            gap.folder,
            default.as_str(),
        )
        .map_err(|error| error.to_string())?;
        err.flush().map_err(|error| error.to_string())?;
        let mut line = String::new();
        let read = input
            .read_line(&mut line)
            .map_err(|error| error.to_string())?;
        if read == 0 {
            return Ok(None);
        }
        match OfferRealm::parse(&line, default) {
            Some(realm) => return Ok(Some(realm)),
            None => {
                writeln!(err, "please answer shared or server")
                    .map_err(|error| error.to_string())?;
            }
        }
    }
    Err(format!("no valid answer after {PROMPT_ATTEMPTS} attempts"))
}

fn ask_write(input: &mut impl BufRead, err: &mut impl Write) -> Result<Option<bool>, String> {
    for _ in 0..PROMPT_ATTEMPTS {
        write!(err, "Write these changes? [y/N]: ").map_err(|error| error.to_string())?;
        err.flush().map_err(|error| error.to_string())?;
        let mut line = String::new();
        let read = input
            .read_line(&mut line)
            .map_err(|error| error.to_string())?;
        if read == 0 {
            return Ok(None);
        }
        match line.trim().to_ascii_lowercase().as_str() {
            "" | "n" | "no" => return Ok(Some(false)),
            "y" | "yes" => return Ok(Some(true)),
            _ => {
                writeln!(err, "please answer y or n").map_err(|error| error.to_string())?;
            }
        }
    }
    Err(format!("no valid answer after {PROMPT_ATTEMPTS} attempts"))
}

/// The offer itself. `input`/`out`/`err` are the terminal streams; the
/// function never writes anything unless the user answers yes at the
/// confirmation, and the Rojo project file is the only file written.
/// Everything here is a courtesy: no failure aborts the caller.
/// `manual_entries` says whether the mapping file carries a `manual` entry
/// (the offer condition for `ManualPackages`, D194).
pub(crate) fn offer(
    root: &Path,
    manual_entries: bool,
    input: &mut impl BufRead,
    out: &mut impl Write,
    err: &mut impl Write,
) -> OfferOutcome {
    match offer_inner(root, manual_entries, input, out, err) {
        Ok(outcome) => outcome,
        Err(message) => {
            let _ = writeln!(err, "note: {message}; the project file was not changed");
            OfferOutcome::Failed
        }
    }
}

fn offer_inner(
    root: &Path,
    manual_entries: bool,
    input: &mut impl BufRead,
    out: &mut impl Write,
    err: &mut impl Write,
) -> Result<OfferOutcome, String> {
    let Ok((config, _)) = mint_core::config::Config::load(root) else {
        // `mint packages sync` reported any config problem already.
        return Ok(OfferOutcome::NoGaps);
    };
    let project = root.join(&config.project);
    let text = match std::fs::read_to_string(&project) {
        Ok(text) => text,
        Err(error) => {
            let _ = writeln!(
                out,
                "note: the configured Rojo project ({}) could not be read: {error}; not offering to edit it",
                mint_core::paths::display_path(&project),
            );
            return Ok(OfferOutcome::ProjectUnreadable);
        }
    };
    if let Err(error) = serde_json::from_str::<serde_json::Value>(&text) {
        let _ = writeln!(
            out,
            "note: the configured Rojo project ({}) is not valid JSON ({error}); not offering to edit it",
            mint_core::paths::display_path(&project),
        );
        return Ok(OfferOutcome::ProjectUnreadable);
    }
    let gaps = wally::offered_gaps(root, &project, manual_entries);
    if gaps.is_empty() {
        return Ok(OfferOutcome::NoGaps);
    }
    writeln!(
        err,
        "The configured Rojo project does not map these package folders:"
    )
    .map_err(|error| error.to_string())?;
    for gap in &gaps {
        writeln!(err, "  {}", gap.folder).map_err(|error| error.to_string())?;
    }
    let mut inserts = Vec::with_capacity(gaps.len());
    for gap in &gaps {
        match ask_realm(input, err, gap)? {
            Some(realm) => inserts.push(Insert {
                folder: gap.folder.to_owned(),
                rel_path: gap.rel_path.clone(),
                realm,
            }),
            None => {
                writeln!(
                    err,
                    "cancelled; nothing was written to {}",
                    mint_core::paths::display_path(&project)
                )
                .map_err(|error| error.to_string())?;
                let defaults: Vec<Insert> = gaps
                    .iter()
                    .map(|gap| Insert {
                        folder: gap.folder.to_owned(),
                        rel_path: gap.rel_path.clone(),
                        realm: default_realm(gap.folder),
                    })
                    .collect();
                let _ = print_gap_snippets(out, &project, &defaults);
                return Ok(OfferOutcome::Cancelled);
            }
        }
    }
    writeln!(
        err,
        "Planned change to {}:",
        mint_core::paths::display_path(&project)
    )
    .map_err(|error| error.to_string())?;
    for insert in &inserts {
        writeln!(
            err,
            "  under \"{parent}\":   {member}",
            parent = insert.realm.parent(),
            member = insert.member_text(),
        )
        .map_err(|error| error.to_string())?;
    }
    writeln!(err, "No other text is touched.").map_err(|error| error.to_string())?;
    match ask_write(input, err)? {
        Some(true) => {}
        Some(false) => {
            writeln!(err, "not written; the project file is unchanged")
                .map_err(|error| error.to_string())?;
            print_gap_snippets(out, &project, &inserts)?;
            return Ok(OfferOutcome::Declined);
        }
        None => {
            writeln!(err, "cancelled; the project file is unchanged")
                .map_err(|error| error.to_string())?;
            print_gap_snippets(out, &project, &inserts)?;
            return Ok(OfferOutcome::Cancelled);
        }
    }
    match add_mappings(&text, &inserts) {
        Ok(new_text) => {
            write_atomic(&project, &new_text)?;
            let mapped = inserts
                .iter()
                .map(|insert| format!("{} -> {}", insert.folder, insert.realm.parent()))
                .collect::<Vec<_>>()
                .join(", ");
            let _ = writeln!(
                out,
                "wrote {}: mapped {mapped}",
                mint_core::paths::display_path(&project)
            );
            // A mapped folder that does not exist yet is a rojo that fails
            // ("File $path: <folder>", verified 2026-12-02 with the pinned
            // Rojo 7.7.0): the offer never creates the folder (D194), so
            // say what does.
            for insert in &inserts {
                if !root.join(&insert.folder).is_dir() {
                    let _ = writeln!(
                        out,
                        "note: `{folder}` does not exist yet; rojo fails on a missing `$path` until `wally install` creates it (or the folder exists — a `.gitkeep` inside it is enough).",
                        folder = insert.folder,
                    );
                }
            }
            Ok(OfferOutcome::Written)
        }
        Err(message) => {
            let _ = writeln!(out, "note: {message}");
            print_gap_snippets(out, &project, &inserts)?;
            Ok(OfferOutcome::Failed)
        }
    }
}

// The offer's unit tests live next to the implementation and drive the
// prompts with scripted stdin, exactly like the interactive-init tests.
#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    const PROJECT: &str = "{\n  \"name\": \"t\",\n  \"tree\": {\n    \"$className\": \"DataModel\",\n    \"ReplicatedStorage\": {\n      \"MintShared\": { \"$path\": \"out/shared\" }\n    }\n  }\n}\n";

    fn insert(folder: &str, realm: OfferRealm) -> Insert {
        Insert {
            folder: folder.to_owned(),
            rel_path: folder.to_owned(),
            realm,
        }
    }

    #[test]
    fn span_locates_nested_object() {
        let (lbrace, rbrace) = parent_object_span(PROJECT, "ReplicatedStorage").unwrap();
        let slice = &PROJECT[lbrace..rbrace];
        assert!(slice.starts_with('{'));
        assert!(PROJECT[..lbrace].ends_with("\"ReplicatedStorage\": "));
        assert!(slice.contains("out/shared"));
    }

    #[test]
    fn span_survives_escaped_keys_and_single_line() {
        let text = "{\"tree\":{\"ReplicatedStorage\":{\"Esc\\\"aped\":1}}}";
        let (lbrace, rbrace) = parent_object_span(text, "ReplicatedStorage").unwrap();
        assert!(text[lbrace..rbrace].contains("Esc"));
    }

    #[test]
    fn span_reports_missing_parent() {
        let text = "{\"tree\":{\"$className\":\"DataModel\"}}";
        let error = parent_object_span(text, "ServerScriptService").unwrap_err();
        assert!(error.contains("ServerScriptService"), "{error}");
    }

    #[test]
    fn span_reports_non_object_parent() {
        let text = "{\"tree\":{\"ReplicatedStorage\":\"out\"}}";
        assert!(parent_object_span(text, "ReplicatedStorage").is_err());
    }

    #[test]
    fn edit_inserts_into_multiline_object_and_roundtrips() {
        let new = add_mappings(PROJECT, &[insert("Packages", OfferRealm::Shared)]).unwrap();
        assert!(new.contains(
            "      \"MintShared\": { \"$path\": \"out/shared\" },\n      \"Packages\": { \"$path\": \"Packages\" }"
        ));
        let parsed: serde_json::Value = serde_json::from_str(&new).unwrap();
        assert_eq!(
            parsed["tree"]["ReplicatedStorage"]["Packages"]["$path"],
            "Packages"
        );
        // Key order of the untouched prefix is preserved byte-for-byte.
        let shared = new.find("\"MintShared\"").unwrap();
        let packages = new.find("\"Packages\"").unwrap();
        assert!(shared < packages);
    }

    #[test]
    fn edit_inserts_into_single_line_object() {
        let text = "{\"name\":\"t\",\"tree\":{\"$className\":\"DataModel\",\"ReplicatedStorage\":{\"MintShared\":{\"$path\":\"out/shared\"}}}}";
        let new = add_mappings(text, &[insert("Packages", OfferRealm::Shared)]).unwrap();
        assert!(new.contains(
            "\"MintShared\":{\"$path\":\"out/shared\"}, \"Packages\": { \"$path\": \"Packages\" }"
        ));
    }

    #[test]
    fn edit_fills_empty_object_both_ways() {
        let inline = "{\"tree\":{\"ReplicatedStorage\":{}}}";
        let new = add_mappings(inline, &[insert("Packages", OfferRealm::Shared)]).unwrap();
        assert_eq!(
            new,
            "{\"tree\":{\"ReplicatedStorage\":{ \"Packages\": { \"$path\": \"Packages\" } }}}"
        );
        let pretty = "{\n  \"tree\": {\n    \"ReplicatedStorage\": {\n    }\n  }\n}";
        let new = add_mappings(pretty, &[insert("Packages", OfferRealm::Shared)]).unwrap();
        serde_json::from_str::<serde_json::Value>(&new).unwrap();
        assert!(new.contains("\"Packages\""));
    }

    #[test]
    fn edit_two_inserts_in_one_file() {
        let text = "{\n  \"tree\": {\n    \"ReplicatedStorage\": {\n    },\n    \"ServerScriptService\": {\n    }\n  }\n}";
        let new = add_mappings(
            text,
            &[
                insert("Packages", OfferRealm::Shared),
                insert("ManualPackages", OfferRealm::Server),
            ],
        )
        .unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&new).unwrap();
        assert_eq!(
            parsed["tree"]["ReplicatedStorage"]["Packages"]["$path"],
            "Packages"
        );
        assert_eq!(
            parsed["tree"]["ServerScriptService"]["ManualPackages"]["$path"],
            "ManualPackages"
        );
    }

    #[test]
    fn edit_refuses_a_duplicate_member() {
        let text = "{\"tree\":{\"ReplicatedStorage\":{\"Packages\":{\"$path\":\"elsewhere\"}}}}";
        let error = add_mappings(text, &[insert("Packages", OfferRealm::Shared)]).unwrap_err();
        assert!(error.contains("already has"), "{error}");
    }

    #[test]
    fn edit_refuses_a_missing_parent_without_partial_writes() {
        let text = "{\n  \"tree\": {\n    \"ReplicatedStorage\": {\n    }\n  }\n}";
        let error = add_mappings(
            text,
            &[
                insert("Packages", OfferRealm::Shared),
                insert("ManualPackages", OfferRealm::Server),
            ],
        )
        .unwrap_err();
        assert!(error.contains("ServerScriptService"), "{error}");
    }

    #[test]
    fn member_text_is_json_quoted() {
        let mut insert = insert("Pack\"ages", OfferRealm::Shared);
        insert.rel_path = "some/dir".to_owned();
        assert_eq!(
            insert.member_text(),
            "\"Pack\\\"ages\": { \"$path\": \"some/dir\" }"
        );
    }

    struct Scratch {
        dir: PathBuf,
    }

    impl Scratch {
        fn new(name: &str) -> Scratch {
            let dir = std::env::temp_dir().join(format!(
                "mint-rojo-offer-{}-{name}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            std::fs::create_dir_all(&dir).unwrap();
            Scratch { dir }
        }

        fn write_project(&self, text: &str) {
            std::fs::write(self.dir.join("default.project.json"), text).unwrap();
        }

        fn write_config(&self) {
            // The real default config resolves tools; the offer only reads
            // `project = ...`, which every config carries.
            std::fs::write(
                self.dir.join("mint.config"),
                "project = default.project.json\n",
            )
            .unwrap();
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    const SCRATCH_PROJECT: &str = "{\n  \"name\": \"scratch\",\n  \"tree\": {\n    \"$className\": \"DataModel\",\n    \"ReplicatedStorage\": {\n    },\n    \"ServerScriptService\": {\n    }\n  }\n}\n";

    fn run_offer(
        scratch: &Scratch,
        manual_entries: bool,
        script: &str,
    ) -> (OfferOutcome, String, String) {
        let mut input = std::io::BufReader::new(script.as_bytes());
        let mut out = Vec::new();
        let mut err = Vec::new();
        let outcome = offer(&scratch.dir, manual_entries, &mut input, &mut out, &mut err);
        (
            outcome,
            String::from_utf8(out).unwrap(),
            String::from_utf8(err).unwrap(),
        )
    }

    #[test]
    fn offer_maps_chosen_realms_and_writes_atomically() {
        let scratch = Scratch::new("write");
        scratch.write_config();
        scratch.write_project(SCRATCH_PROJECT);
        std::fs::create_dir_all(scratch.dir.join("Packages")).unwrap();
        std::fs::create_dir_all(scratch.dir.join("ManualPackages")).unwrap();
        // shared for both (the defaults), shared for ManualPackages explicitly, then yes.
        let (outcome, out, _err) = run_offer(&scratch, false, "\n\ny\n");
        assert_eq!(outcome, OfferOutcome::Written);
        assert!(
            out.contains("mapped Packages -> ReplicatedStorage"),
            "{out}"
        );
        assert!(out.contains("ManualPackages -> ReplicatedStorage"), "{out}");
        let text = std::fs::read_to_string(scratch.dir.join("default.project.json")).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(
            parsed["tree"]["ReplicatedStorage"]["Packages"]["$path"],
            "Packages"
        );
        assert_eq!(
            parsed["tree"]["ReplicatedStorage"]["ManualPackages"]["$path"],
            "ManualPackages"
        );
        // No temp file is left behind.
        assert!(!scratch.dir.read_dir().unwrap().any(|entry| {
            entry
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with(".default.project.json.tmp-")
        }));
    }

    #[test]
    fn offer_declined_leaves_the_file_byte_for_byte() {
        let scratch = Scratch::new("decline");
        scratch.write_config();
        scratch.write_project(SCRATCH_PROJECT);
        std::fs::create_dir_all(scratch.dir.join("Packages")).unwrap();
        let before = std::fs::read_to_string(scratch.dir.join("default.project.json")).unwrap();
        let (outcome, out, _err) = run_offer(&scratch, false, "\nn\n");
        assert_eq!(outcome, OfferOutcome::Declined);
        assert!(out.contains("Packages"), "{out}"); // the snippet is printed
        let after = std::fs::read_to_string(scratch.dir.join("default.project.json")).unwrap();
        assert_eq!(before, after);
    }

    #[test]
    fn offer_eof_cancels_and_writes_nothing() {
        let scratch = Scratch::new("eof");
        scratch.write_config();
        scratch.write_project(SCRATCH_PROJECT);
        std::fs::create_dir_all(scratch.dir.join("Packages")).unwrap();
        let before = std::fs::read_to_string(scratch.dir.join("default.project.json")).unwrap();
        let (outcome, _out, err) = run_offer(&scratch, false, "");
        assert_eq!(outcome, OfferOutcome::Cancelled);
        assert!(err.contains("cancelled"), "{err}");
        let after = std::fs::read_to_string(scratch.dir.join("default.project.json")).unwrap();
        assert_eq!(before, after);
    }

    #[test]
    fn offer_chosen_server_realm_for_a_shared_default_folder() {
        let scratch = Scratch::new("realm");
        scratch.write_config();
        scratch.write_project(SCRATCH_PROJECT);
        std::fs::create_dir_all(scratch.dir.join("Packages")).unwrap();
        let (outcome, _out, _err) = run_offer(&scratch, false, "server\ny\n");
        assert_eq!(outcome, OfferOutcome::Written);
        let text = std::fs::read_to_string(scratch.dir.join("default.project.json")).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(
            parsed["tree"]["ServerScriptService"]["Packages"]["$path"],
            "Packages"
        );
    }

    #[test]
    fn offer_no_gaps_is_silent() {
        let scratch = Scratch::new("nogaps");
        scratch.write_config();
        scratch.write_project(
            "{\"tree\":{\"ReplicatedStorage\":{\"Packages\":{\"$path\":\"Packages\"}}}}",
        );
        std::fs::create_dir_all(scratch.dir.join("Packages")).unwrap();
        let (outcome, out, err) = run_offer(&scratch, false, "");
        assert_eq!(outcome, OfferOutcome::NoGaps);
        assert!(out.is_empty() && err.is_empty());
    }

    #[test]
    fn offer_invalid_project_json_reports_and_writes_nothing() {
        let scratch = Scratch::new("invalid");
        scratch.write_config();
        scratch.write_project("{ not json");
        let (outcome, out, _err) = run_offer(&scratch, false, "y\n");
        assert_eq!(outcome, OfferOutcome::ProjectUnreadable);
        assert!(out.contains("not valid JSON"), "{out}");
        assert_eq!(
            std::fs::read_to_string(scratch.dir.join("default.project.json")).unwrap(),
            "{ not json"
        );
    }

    #[test]
    fn offer_missing_parent_reports_and_writes_nothing() {
        let scratch = Scratch::new("noparent");
        scratch.write_config();
        scratch.write_project("{\"tree\":{\"$className\":\"DataModel\"}}");
        std::fs::create_dir_all(scratch.dir.join("Packages")).unwrap();
        let before = std::fs::read_to_string(scratch.dir.join("default.project.json")).unwrap();
        let (outcome, out, _err) = run_offer(&scratch, false, "\ny\n");
        assert_eq!(outcome, OfferOutcome::Failed);
        assert!(out.contains("ReplicatedStorage"), "{out}");
        let after = std::fs::read_to_string(scratch.dir.join("default.project.json")).unwrap();
        assert_eq!(before, after);
    }

    #[test]
    fn walker_handles_astral_keys_before_the_wanted_object() {
        let text = "{\"\\uD83D\\uDE00\": {}, \"tree\": {\"ReplicatedStorage\": {\"A\": {\"$path\": \"out\"}}}}";
        let (lbrace, rbrace) = parent_object_span(text, "ReplicatedStorage").unwrap();
        assert!(text[lbrace..rbrace].contains("out"));
    }

    #[test]
    fn walker_rejects_a_lone_surrogate() {
        let text = "{\"tree\": {\"ReplicatedStorage\": \"\\uD83D\"}}";
        assert!(parent_object_span(text, "ReplicatedStorage").is_err());
    }

    #[test]
    fn edit_respects_crlf_line_endings() {
        let text = "{\r\n  \"tree\": {\r\n    \"ReplicatedStorage\": {\r\n      \"MintShared\": { \"$path\": \"out/shared\" }\r\n    }\r\n  }\r\n}";
        let new = add_mappings(text, &[insert("Packages", OfferRealm::Shared)]).unwrap();
        assert!(
            new.contains(",\r\n      \"Packages\": { \"$path\": \"Packages\" }"),
            "{new}"
        );
        assert!(
            !new.replace("\r\n", "").contains('\n'),
            "bare LF introduced: {new}"
        );
    }

    #[test]
    fn default_realm_is_shared_for_the_offered_folders() {
        assert_eq!(default_realm("Packages"), OfferRealm::Shared);
        assert_eq!(default_realm("ManualPackages"), OfferRealm::Shared);
    }

    #[test]
    fn offer_maps_manual_packages_from_the_mapping_file_condition() {
        // No folder on disk and no wally.toml: a manual entry in the mapping
        // file is what offers ManualPackages (D194).
        let scratch = Scratch::new("manual-from-mapping");
        scratch.write_config();
        scratch.write_project(SCRATCH_PROJECT);
        let (outcome, out, err) = run_offer(&scratch, true, "\ny\n");
        assert_eq!(outcome, OfferOutcome::Written);
        assert!(out.contains("ManualPackages -> ReplicatedStorage"), "{out}");
        assert!(!err.contains("'Packages'"), "{err}");
        let text = std::fs::read_to_string(scratch.dir.join("default.project.json")).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(
            parsed["tree"]["ReplicatedStorage"]["ManualPackages"]["$path"],
            "ManualPackages"
        );
        let _ = std::fs::remove_dir_all(&scratch.dir);
    }

    #[test]
    fn offer_never_asks_about_server_or_dev_packages() {
        // Both exist on disk and neither is mapped: neither may be offered
        // (D194); the offer is silent when nothing else is offered.
        let scratch = Scratch::new("no-server-dev");
        scratch.write_config();
        scratch.write_project(SCRATCH_PROJECT);
        std::fs::create_dir_all(scratch.dir.join("ServerPackages")).unwrap();
        std::fs::create_dir_all(scratch.dir.join("DevPackages")).unwrap();
        let (outcome, out, err) = run_offer(&scratch, false, "y\n");
        assert_eq!(outcome, OfferOutcome::NoGaps);
        assert!(out.is_empty() && err.is_empty());
        let _ = std::fs::remove_dir_all(&scratch.dir);
    }

    #[test]
    fn offer_maps_packages_with_wally_toml_and_no_folder() {
        // A wally.toml alone offers Packages (D194): Wally recreates the
        // folder on install.
        let scratch = Scratch::new("wally-only");
        scratch.write_config();
        scratch.write_project(SCRATCH_PROJECT);
        std::fs::write(
            scratch.dir.join("wally.toml"),
            "[package]\nname = \"x/y\"\n",
        )
        .unwrap();
        let (outcome, out, _err) = run_offer(&scratch, false, "\ny\n");
        assert_eq!(outcome, OfferOutcome::Written);
        assert!(out.contains("Packages -> ReplicatedStorage"), "{out}");
        // The folder does not exist yet; the offer never creates it (D194)
        // and says what vermelho would need.
        assert!(out.contains("`Packages` does not exist yet"), "{out}");
        let text = std::fs::read_to_string(scratch.dir.join("default.project.json")).unwrap();
        assert!(text.contains("\"Packages\""));
        let _ = std::fs::remove_dir_all(&scratch.dir);
    }
}
