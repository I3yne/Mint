//! The marked copies of a buffer, for completion in a function body (D153).
//!
//! A line that is being typed does not compile (`position.` is a syntax
//! error, half a name is an unknown name), and only the compiler knows what
//! the line means in the generated module: a bare field is `self.field`.
//! So the word at the cursor is replaced by a marker the compiler accepts,
//! the line is closed where it is open, and the copy is compiled. In the
//! generated module the marker stands where the cursor is.
//!
//! Nothing here compiles. [`probe`] says which copies to try, in order;
//! [`place`] finds the cursor in what the compiler made of one.
//!
//! Signature help asks about the same kind of place ([`probe_in_call`]):
//! the cursor is among the arguments of a call that is being written. There
//! it may also stand in a number or in a string; a string is not changed by
//! the compiler, so the marker is put into it as it is.
use super::{FileKind, Request, summarise};

/// The name that stands for the cursor. No Mint or Luau program contains it:
/// a buffer that does is not probed.
pub const MARKER: &str = "__mint_cursor__";
/// What the marker is a member of where a free name is typed: a global the
/// compiler knows, so the copy has no unknown name (MINT0320). The first
/// that is not a word of the buffer is used: a class may have a member
/// named `math`, and `math.x` is then `self.math.x`.
const HOLDERS: [&str; 5] = ["math", "table", "string", "os", "bit32"];
/// At most this many copies are compiled for one request.
const COPIES: usize = 3;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Copy {
    /// The whole buffer, with the cursor's line rewritten.
    pub text: String,
    /// `()` was added directly after the marker.
    pub call: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Probe {
    /// The word the cursor is in or directly behind; empty when none has
    /// been started.
    pub word: String,
    /// Column (1-based, in characters) of the word's first character.
    pub start: usize,
    /// How many of the word's characters stand before the cursor.
    pub typed: usize,
    /// The word follows `.` or `:`: a member, not a free name.
    pub member: bool,
    /// For a free name: the global the marker is a member of in the copies.
    /// `None` for a member and in a string, where the marker stands alone.
    pub holder: Option<&'static str>,
    /// The copies to compile, in the order to try them.
    pub copies: Vec<Copy>,
}

/// Where the cursor is in a generated module, and the module as luau-lsp is
/// to see it: the marker and what was added to it taken out again, the word
/// the author typed put back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub text: String,
    /// 1-based line, and 1-based column in characters, of the cursor.
    pub line: usize,
    pub column: usize,
}

fn is_word(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

/// The closing brackets a line lacks, innermost first. `None` when a
/// bracket is closed that was not opened, or closed by the wrong kind.
fn closers(line: &str) -> Option<String> {
    let mut open: Vec<char> = vec![];
    let mut quote = None;
    let mut chars = line.chars();
    while let Some(ch) = chars.next() {
        match quote {
            Some(_) if ch == '\\' => {
                chars.next();
            }
            Some(mark) if ch == mark => quote = None,
            Some(_) => {}
            None => match ch {
                '"' | '\'' | '`' => quote = Some(ch),
                '(' => open.push(')'),
                '{' => open.push('}'),
                '[' => open.push(']'),
                ')' | '}' | ']' => match open.pop() {
                    Some(expected) if expected == ch => {}
                    _ => return None,
                },
                _ => {}
            },
        }
    }
    Some(open.into_iter().rev().collect())
}

/// The quote that opened the string in which `text` ends, if it ends in one.
fn open_quote(text: &str) -> Option<char> {
    let mut quote = None;
    let mut chars = text.chars();
    while let Some(ch) = chars.next() {
        match quote {
            Some(_) if ch == '\\' => {
                chars.next();
            }
            Some(mark) if ch == mark => quote = None,
            Some(_) => {}
            None if matches!(ch, '"' | '\'' | '`') => quote = Some(ch),
            None => {}
        }
    }
    quote
}

fn has_word(line: &str, word: &str) -> bool {
    line.split(|ch: char| !is_word(ch))
        .any(|found| found == word)
}

/// Whether `text` ends inside the type expression on the right-hand side of `::`
/// (outside strings and not inside `typeof(...)`).
pub(super) fn last_type_cast_rhs(text: &str) -> Option<&str> {
    let mut quote = None;
    let mut last_cast = None;
    let bytes = text.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        match quote {
            Some(_) if b == b'\\' => {
                i = (i + 2).min(bytes.len());
                continue;
            }
            Some(q) if b == q => quote = None,
            Some(_) => {}
            None => match b {
                b'"' | b'\'' | b'`' => quote = Some(b),
                b':' if bytes.get(i + 1) == Some(&b':') && bytes.get(i + 2) != Some(&b':') => {
                    if !text[..i].trim().is_empty() {
                        last_cast = Some(i + 2);
                    }
                    i += 2;
                    continue;
                }
                _ => {}
            },
        }
        i += 1;
    }
    let rhs = &text[last_cast?..];
    let mut stack: Vec<(char, usize)> = Vec::new();
    let mut prev = '\0';
    for (idx, ch) in rhs.char_indices() {
        match ch {
            '(' | '{' | '[' | '<' => stack.push((ch, idx)),
            ')' => match stack.pop() {
                Some(('(', _)) => {}
                _ => return None,
            },
            '}' => match stack.pop() {
                Some(('{', _)) => {}
                _ => return None,
            },
            ']' => match stack.pop() {
                Some(('[', _)) => {}
                _ => return None,
            },
            '>' if prev != '-' => match stack.pop() {
                Some(('<', _)) => {}
                _ => return None,
            },
            ',' | ';' | '=' if stack.is_empty() => return None,
            _ => {}
        }
        prev = ch;
    }
    if let Some(('(', open_at)) = stack.last()
        && rhs[..*open_at].trim_end().ends_with("typeof")
    {
        return None;
    }
    if stack.is_empty()
        && ["then", "do", "else", "elseif", "and", "or"]
            .into_iter()
            .any(|kw| has_word(rhs, kw))
    {
        return None;
    }
    Some(rhs)
}

/// Human-readable reason why [`probe`] returned `None` at `request`, used by
/// `mint lsp` trace logging when diagnosing missing completions.
pub fn skip_reason(request: &Request<'_>) -> &'static str {
    if request.text.contains(MARKER) {
        return "contains_marker";
    }
    let lines: Vec<&str> = request.text.split('\n').collect();
    let Some(index) = request.line.checked_sub(1) else {
        return "invalid_line";
    };
    let Some(raw) = lines.get(index) else {
        return "line_out_of_bounds";
    };
    let chars: Vec<char> = raw.chars().collect();
    let Some(cursor) = request.column.checked_sub(1) else {
        return "invalid_column";
    };
    if cursor > chars.len() {
        return "column_out_of_bounds";
    }
    let prefix: String = chars[..cursor].iter().collect();
    if prefix.contains("--") {
        return "in_comment";
    }
    if open_quote(&prefix).is_some() {
        return "in_string";
    }
    let typed = chars[..cursor]
        .iter()
        .rev()
        .take_while(|ch| is_word(**ch))
        .count();
    let rest = chars[cursor..]
        .iter()
        .take_while(|ch| is_word(**ch))
        .count();
    let word: String = chars[cursor - typed..cursor + rest].iter().collect();
    if word.chars().next().is_some_and(|ch| ch.is_ascii_digit()) {
        return "in_number";
    }
    let mut blanked = String::with_capacity(request.text.len());
    for (number, line) in lines.iter().enumerate() {
        if number > 0 {
            blanked.push('\n');
        }
        if number != index {
            blanked.push_str(line);
        }
    }
    let me = summarise(
        &blanked,
        request.stem,
        request.default_side,
        request.plugins,
    );
    match me.kind {
        FileKind::Enum => return "file_kind=Enum",
        FileKind::Struct => return "file_kind=Struct",
        FileKind::Interface => return "file_kind=Interface",
        FileKind::Class | FileKind::System | FileKind::Component => {}
    }
    if me.lines.get(index).is_none_or(|line| line.depth == 0) {
        return "outside_body(depth=0)";
    }
    let before: String = chars[..cursor - typed].iter().collect();
    let code_before = before.trim();
    if last_type_cast_rhs(code_before).is_some() {
        return "type_cast_rhs";
    }
    let first = code_before
        .split(|ch: char| !is_word(ch))
        .next()
        .unwrap_or("");
    if matches!(first, "local" | "const" | "for")
        && !code_before.contains('=')
        && !has_word(code_before, "in")
    {
        return "declaration_lhs";
    }
    "unclosed_or_no_holder"
}

/// The copies of the buffer to compile for a completion request, or `None`
/// when the cursor is not at a place in a function body where a name is
/// used: outside a body, in a comment or a string, in a number, or where a
/// new name is being declared (`local na`).
pub fn probe(request: &Request<'_>) -> Option<Probe> {
    probe_at(request, false)
}

/// The copies to compile for a signature-help request, or `None` when the
/// cursor is not in a function body behind a `(` that is still open on its
/// line. Unlike [`probe`], the cursor may be in a number or in a string.
pub fn probe_in_call(request: &Request<'_>) -> Option<Probe> {
    probe_at(request, true)
}

fn probe_at(request: &Request<'_>, in_call: bool) -> Option<Probe> {
    if request.text.contains(MARKER) {
        return None;
    }
    let lines: Vec<&str> = request.text.split('\n').collect();
    let index = request.line.checked_sub(1)?;
    let raw = lines.get(index)?;
    let chars: Vec<char> = raw.chars().collect();
    let cursor = request.column.checked_sub(1)?;
    if cursor > chars.len() {
        return None;
    }
    let prefix: String = chars[..cursor].iter().collect();
    // The string the cursor is in.
    let quoted = open_quote(&prefix).is_some();
    if prefix.contains("--") || (quoted && !in_call) {
        return None;
    }
    if in_call && !closers(&prefix).is_some_and(|closing| closing.contains(')')) {
        return None;
    }
    let (mut typed, mut rest) = (0, 0);
    if !quoted {
        typed = chars[..cursor]
            .iter()
            .rev()
            .take_while(|ch| is_word(**ch))
            .count();
        rest = chars[cursor..]
            .iter()
            .take_while(|ch| is_word(**ch))
            .count();
    }
    if in_call && !quoted {
        // `1.5` is one number, not a member `5` of `1`.
        let head = &chars[..cursor - typed];
        let digits = |part: &[char]| {
            part.iter()
                .rev()
                .take_while(|ch| ch.is_ascii_digit())
                .count()
        };
        if chars[cursor - typed..cursor + rest]
            .iter()
            .all(char::is_ascii_digit)
            && let Some((&'.', whole)) = head.split_last()
        {
            let whole_digits = digits(whole);
            if whole_digits > 0
                && !whole[..whole.len() - whole_digits]
                    .last()
                    .is_some_and(|ch| is_word(*ch) || *ch == '.')
            {
                typed += 1 + whole_digits;
            }
        }
    }
    let word: String = chars[cursor - typed..cursor + rest].iter().collect();
    if !in_call && word.chars().next().is_some_and(|ch| ch.is_ascii_digit()) {
        return None;
    }
    let before: String = chars[..cursor - typed].iter().collect();
    let after: String = chars[cursor + rest..].iter().collect();
    let (after, comment) = match after.find("--") {
        Some(at) => after.split_at(at),
        None => (after.as_str(), ""),
    };
    let after = after.trim_end();
    let member = !quoted
        && ((before.ends_with('.') && !before.ends_with(".."))
            || (before.ends_with(':') && !before.ends_with("::")));

    // In a function body, by the lines around the cursor's line.
    let mut blanked = String::with_capacity(request.text.len());
    for (number, line) in lines.iter().enumerate() {
        if number > 0 {
            blanked.push('\n');
        }
        if number != index {
            blanked.push_str(line);
        }
    }
    let me = summarise(
        &blanked,
        request.stem,
        request.default_side,
        request.plugins,
    );
    if matches!(
        me.kind,
        FileKind::Enum | FileKind::Struct | FileKind::Interface
    ) || me.lines.get(index)?.depth == 0
    {
        return None;
    }

    // A name that is being declared is not completed.
    let code_before = before.trim();
    let first = code_before
        .split(|ch: char| !is_word(ch))
        .next()
        .unwrap_or("");
    if !quoted && !in_call && last_type_cast_rhs(code_before).is_some() {
        return None;
    }
    if !quoted
        && matches!(first, "local" | "const" | "for")
        && !code_before.contains('=')
        && !has_word(code_before, "in")
    {
        return None;
    }
    if !member && !quoted {
        let last: String = code_before
            .chars()
            .rev()
            .take_while(|ch| is_word(*ch))
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        let spaced = before.ends_with(char::is_whitespace);
        if spaced && matches!(last.as_str(), "local" | "const" | "for" | "function") {
            return None;
        }
    }

    // What closes the line: brackets, and the word that opens the block of
    // an `if`, `while` or `for` that has none yet.
    let holder = HOLDERS
        .into_iter()
        .find(|holder| !lines.iter().any(|line| has_word(line, holder)));
    let holder = holder.filter(|_| !member && !quoted);
    let marker = match holder {
        Some(holder) => format!("{holder}.{MARKER}"),
        None if member || quoted => MARKER.to_owned(),
        // Every global that could hold the marker is a word of the buffer.
        None => return None,
    };
    let opener = match first {
        "if" | "elseif" if !has_word(&format!("{before} {after}"), "then") => Some("then"),
        "while" | "for" if !has_word(&format!("{before} {after}"), "do") => Some("do"),
        _ => None,
    };
    let called = after.trim_start().starts_with('(');
    // The line opens a block and says so itself (`if x then`).
    let opens = opener.is_none()
        && matches!(first, "if" | "while" | "for")
        && (after.ends_with("then") || after.ends_with("do"));
    let returns = first == "return";
    let indent = before.len() - before.trim_start().len();
    let build = |call: bool, end: bool| -> Option<Copy> {
        let mut line = format!("{before}{marker}{}{after}", if call { "()" } else { "" });
        // A string that is still open.
        if let Some(quote) = open_quote(&line) {
            line.push(quote);
        }
        let closing = closers(&line)?;
        line.push_str(&closing);
        if let Some(opener) = opener {
            line.push(' ');
            line.push_str(opener);
        }
        if end && returns {
            // `return` must be the last statement of its block.
            line.insert_str(indent, "do ");
        }
        if end {
            line.push_str(" end");
        }
        if !comment.is_empty() {
            line.push(' ');
            line.push_str(comment);
        }
        let mut text = String::with_capacity(request.text.len() + line.len());
        for (number, original) in lines.iter().enumerate() {
            if number > 0 {
                text.push('\n');
            }
            text.push_str(if number == index { &line } else { original });
        }
        Some(Copy { text, call })
    };
    // Whether to close a block on the line: an `elseif` stands inside a
    // block that already has its `end`; a block the line opens without a
    // body is most likely not closed yet; one the author opened with `then`
    // and a `return` are tried as they stand first.
    let ends: &[bool] = match (opener, first) {
        (Some(_), "elseif") => &[false],
        (Some(_), _) => &[true, false],
        (None, _) if opens || returns => &[false, true],
        (None, _) => &[false],
    };
    // What follows `return` is a value: the marker need not be called.
    // In a string it is text.
    let calls: &[bool] = if returns || quoted {
        &[false]
    } else {
        &[!called, false]
    };
    let mut copies: Vec<Copy> = vec![];
    for call in calls.iter().copied() {
        for end in ends {
            if let Some(copy) = build(call, *end)
                && !copies.contains(&copy)
                && copies.len() < COPIES
            {
                copies.push(copy);
            }
        }
    }
    if copies.is_empty() {
        return None;
    }
    Some(Probe {
        word,
        start: cursor - typed + 1,
        typed,
        member,
        holder,
        copies,
    })
}

/// Find the cursor in the module generated from `copy`. `None` when the
/// marker does not stand exactly once in it, or (for a free name) not as
/// the compiler was given it: then the place is not known, and nothing is
/// asked about it.
pub fn place(generated: &str, probe: &Probe, copy: &Copy) -> Option<Place> {
    let at = generated.find(MARKER)?;
    if generated[at + MARKER.len()..].contains(MARKER) {
        return None;
    }
    let mut from = at;
    if let Some(holder) = probe.holder {
        // `math.` as written: not `self.math.`, which is what a member
        // named `math` (of a parent, say) would have become.
        let head = &generated[..at];
        let head = head.strip_suffix('.')?.strip_suffix(holder)?;
        if head
            .chars()
            .next_back()
            .is_some_and(|ch| is_word(ch) || ch == '.' || ch == ':')
        {
            return None;
        }
        from = head.len();
    }
    let mut to = at + MARKER.len();
    if copy.call {
        to += generated[to..].strip_prefix("()").map_or(0, |_| 2);
    }
    let mut text = String::with_capacity(generated.len());
    text.push_str(&generated[..from]);
    text.push_str(&probe.word);
    text.push_str(&generated[to..]);
    let line_start = generated[..from].rfind('\n').map_or(0, |at| at + 1);
    Some(Place {
        text,
        line: generated[..from].matches('\n').count() + 1,
        column: generated[line_start..from].chars().count() + probe.typed + 1,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closers_are_the_brackets_still_open_innermost_first() {
        for (line, expected) in [
            ("", Some("")),
            ("print(1)", Some("")),
            ("print(", Some(")")),
            ("print(a[1", Some("])")),
            ("local t = {a = f(1, {2", Some("})}")),
            // Brackets in a string are text, also in one that is still open.
            ("print(\"a (b\"", Some(")")),
            ("print('[' .. x", Some(")")),
            ("print(\"a \\\" (b\"", Some(")")),
            ("print(\"a (b", Some(")")),
            ("print(`{x", Some(")")),
            // Closed without being open, or by the wrong kind.
            ("print(1))", None),
            ("end)", None),
            ("print(a[1)", None),
            ("{1, 2]", None),
        ] {
            assert_eq!(closers(line).as_deref(), expected, "`{line}`");
        }
    }

    #[test]
    fn the_open_quote_is_the_one_that_started_the_string() {
        for (text, expected) in [
            ("", None),
            ("print(\"abc\")", None),
            ("print(\"abc", Some('"')),
            ("print('abc", Some('\'')),
            ("print(`abc", Some('`')),
            // The other kinds of quote are text in a string.
            ("print(\"it's\", ", None),
            ("print(\"it's", Some('"')),
            ("print('say \"hi", Some('\'')),
            // An escaped quote does not end it.
            ("print(\"a \\\" b", Some('"')),
            ("print(\"a \\\\\" .. ", None),
        ] {
            assert_eq!(open_quote(text), expected, "`{text}`");
        }
    }

    #[test]
    fn a_word_is_found_as_a_whole_word_only() {
        assert!(has_word("local math = 1", "math"));
        assert!(has_word("x = math.pi", "math"));
        assert!(!has_word("local mathematics = 1", "math"));
        assert!(!has_word("local my_math = 1", "math"));
        assert!(!has_word("", "math"));
    }
}
