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
    /// Whether `self` is in scope at this cursor position.
    pub allow_self: bool,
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

/// Whether `text` has a top-level `=` (outside brackets/angles/strings, and not `==`, `~=`, `<=`, `>=`, `:=`).
fn top_level_eq_pos(text: &str) -> Option<usize> {
    let mut quote = None;
    let mut depth = 0i32;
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
                b'(' | b'{' | b'[' | b'<' => depth += 1,
                b')' | b'}' | b']' => depth = (depth - 1).max(0),
                b'>' if i == 0 || bytes[i - 1] != b'-' => depth = (depth - 1).max(0),
                b'=' if depth == 0 => {
                    let prev = i.checked_sub(1).and_then(|p| bytes.get(p)).copied();
                    let next = bytes.get(i + 1).copied();
                    if !matches!(prev, Some(b'=' | b'~' | b'<' | b'>' | b':')) && next != Some(b'=')
                    {
                        return Some(i);
                    }
                }
                _ => {}
            },
        }
        i += 1;
    }
    None
}

/// Top-level `:` (not `::`) outside brackets/angles/strings.
fn top_level_colon_pos(text: &str) -> Option<usize> {
    let mut quote = None;
    let mut depth = 0i32;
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
                b'(' | b'{' | b'[' | b'<' => depth += 1,
                b')' | b'}' | b']' => depth = (depth - 1).max(0),
                b'>' if i == 0 || bytes[i - 1] != b'-' => depth = (depth - 1).max(0),
                b':' if depth == 0 && bytes.get(i + 1) != Some(&b':') => return Some(i),
                _ => {}
            },
        }
        i += 1;
    }
    None
}

fn strip_leading_modifiers(mut s: &str) -> &str {
    loop {
        let trimmed = s.trim_start();
        let next = ["private", "static", "override", "reactive"]
            .into_iter()
            .find_map(|kw| {
                trimmed
                    .strip_prefix(kw)
                    .filter(|rest| rest.starts_with([' ', '\t']))
            });
        match next {
            Some(rest) => s = rest,
            None => return trimmed,
        }
    }
}

/// Whether `rest` (starting with `func `) has an unclosed parameter list whose
/// active parameter has `: <Type> = <default_prefix>`.
fn is_func_param_default(rest: &str) -> bool {
    let Some(after_func) = rest
        .strip_prefix("func")
        .filter(|s| s.starts_with([' ', '\t']))
        .map(str::trim_start)
    else {
        return false;
    };
    let name_len = after_func.chars().take_while(|ch| is_word(*ch)).count();
    if name_len == 0 {
        return false;
    }
    let after_name = after_func[name_len..].trim_start();
    let Some(inside_sig) = after_name.strip_prefix('(') else {
        return false;
    };
    // Walk `inside_sig`: the outer `(` must still be open, and we track the start
    // of the current top-level parameter segment.
    let mut quote = None;
    let mut paren = 1i32;
    let mut other = 0i32;
    let mut seg_start = 0usize;
    let bytes = inside_sig.as_bytes();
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
                b'(' => paren += 1,
                b')' => {
                    paren -= 1;
                    if paren == 0 {
                        return false;
                    }
                }
                b'{' | b'[' | b'<' => other += 1,
                b'}' | b']' => other = (other - 1).max(0),
                b'>' if i == 0 || bytes[i - 1] != b'-' => other = (other - 1).max(0),
                b',' if paren == 1 && other == 0 => seg_start = i + 1,
                _ => {}
            },
        }
        i += 1;
    }
    let current_param = inside_sig[seg_start..].trim_start();
    if let Some(colon) = top_level_colon_pos(current_param) {
        let pname = current_param[..colon].trim();
        crate::config::valid_identifier(pname)
            && pname != "self"
            && top_level_eq_pos(&current_param[colon + 1..]).is_some()
    } else if let Some(eq) = top_level_eq_pos(current_param) {
        let pname = current_param[..eq].trim();
        crate::config::valid_identifier(pname) && pname != "self"
    } else {
        false
    }
}

/// Ensure an untyped `var x = ...` or `var x := ...` probe prefix carries
/// `: any` on the LHS so level-1 field type inference never rejects the
/// synthetic `math.__mint_probe` RHS before `luau-lsp` can inspect it.
fn normalize_var_probe_before(before: &str) -> String {
    let Some(var_idx) = before.find("var").filter(|&idx| {
        (idx == 0 || !is_word(before[..idx].chars().next_back().unwrap_or(' ')))
            && before[idx + 3..].starts_with([' ', '\t'])
    }) else {
        return before.to_owned();
    };
    let after_var_start = var_idx + 3;
    let after_var = &before[after_var_start..];
    if let Some(walrus) = after_var.find(":=")
        && top_level_eq_pos(&after_var[..walrus]).is_none()
    {
        let mut out = String::with_capacity(before.len() + 4);
        out.push_str(&before[..after_var_start + walrus]);
        out.push_str(": any =");
        out.push_str(&after_var[walrus + 2..]);
        return out;
    }
    if let Some(eq) = top_level_eq_pos(after_var)
        && top_level_colon_pos(&after_var[..eq]).is_none()
    {
        let lhs_trimmed_len = after_var[..eq].trim_end().len();
        let mut out = String::with_capacity(before.len() + 5);
        out.push_str(&before[..after_var_start + lhs_trimmed_len]);
        out.push_str(": any");
        out.push_str(&after_var[lhs_trimmed_len..]);
        return out;
    }
    before.to_owned()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OutsideKind {
    Var { allow_self: bool },
    LocalOrConst,
    HasExpr,
    StructDefault,
    FuncParamDefault,
}

/// Classify a cursor line at `depth == 0` (or inside `Struct`): `Ok` when the
/// cursor stands inside an expression initializer/default that `luau-lsp` can
/// evaluate, `Err(reason)` when no probe should run.
fn classify_outside_expr(
    kind: FileKind,
    special_inside: bool,
    pending_annotations: &[String],
    code_before: &str,
) -> Result<OutsideKind, &'static str> {
    match kind {
        FileKind::Enum => return Err("file_kind=Enum"),
        FileKind::Interface => return Err("file_kind=Interface"),
        FileKind::Struct => {
            if !special_inside {
                return Err("file_kind=Struct");
            }
            let Some(colon) = top_level_colon_pos(code_before) else {
                return Err("struct_type_or_lhs");
            };
            let fname = code_before[..colon].trim();
            if !crate::config::valid_identifier(fname) {
                return Err("struct_type_or_lhs");
            }
            if top_level_eq_pos(&code_before[colon + 1..]).is_none() {
                return Err("struct_type_or_lhs");
            }
            if last_type_cast_rhs(code_before).is_some() {
                return Err("type_cast_rhs");
            }
            return Ok(OutsideKind::StructDefault);
        }
        FileKind::Class | FileKind::System | FileKind::Component => {}
    }

    if code_before.is_empty() {
        return Err("outside_body(depth=0)");
    }
    let (after_ann, same_line_anns) = crate::salvage::strip_annotations(code_before);
    if code_before.starts_with('@') && after_ann.trim().is_empty() {
        return Err("outside_body(depth=0)");
    }
    let has_ready = pending_annotations.iter().any(|a| a == "ready")
        || same_line_anns.iter().any(|a| a == "ready");
    let rest = strip_leading_modifiers(after_ann);

    if let Some(after_var) = rest
        .strip_prefix("var")
        .filter(|s| s.starts_with([' ', '\t']))
        .map(str::trim_start)
    {
        let has_init = after_var.contains(":=") || top_level_eq_pos(after_var).is_some();
        if !has_init {
            return if top_level_colon_pos(after_var).is_some() {
                Err("type_annotation")
            } else {
                Err("declaration_lhs")
            };
        }
        if last_type_cast_rhs(code_before).is_some() {
            return Err("type_cast_rhs");
        }
        return Ok(OutsideKind::Var {
            allow_self: has_ready,
        });
    }

    for kw in ["local", "const"] {
        if let Some(after_kw) = rest
            .strip_prefix(kw)
            .filter(|s| s.starts_with([' ', '\t']))
            .map(str::trim_start)
        {
            if after_kw
                .strip_prefix("function")
                .is_some_and(|s| s.is_empty() || s.starts_with([' ', '\t']))
            {
                return Err("declaration_lhs");
            }
            if top_level_eq_pos(after_kw).is_none() {
                return Err("declaration_lhs");
            }
            if last_type_cast_rhs(code_before).is_some() {
                return Err("type_cast_rhs");
            }
            return Ok(OutsideKind::LocalOrConst);
        }
    }

    if let Some(after_has) = rest
        .strip_prefix("has")
        .filter(|s| s.starts_with([' ', '\t']))
        .map(str::trim_start)
    {
        let Some((fname, rhs)) = after_has.split_once(":=") else {
            return Err("declaration_lhs");
        };
        if !crate::config::valid_identifier(fname.trim()) || has_word(rhs, "delegates") {
            return Err("outside_body(depth=0)");
        }
        // Bare `has pet := |` / `has pet := Gob|` is answered purely by Mint's
        // `has_targets()` (owned classes only); probe luau-lsp once `.`, `:`, or `(` appears.
        if !rhs.contains(['.', ':', '(']) {
            return Err("has_target_class");
        }
        if last_type_cast_rhs(code_before).is_some() {
            return Err("type_cast_rhs");
        }
        return Ok(OutsideKind::HasExpr);
    }

    if is_func_param_default(rest) {
        if last_type_cast_rhs(code_before).is_some() {
            return Err("type_cast_rhs");
        }
        return Ok(OutsideKind::FuncParamDefault);
    }

    Err("outside_body(depth=0)")
}

fn strip_trailing_delegates(after: &str) -> &str {
    for (idx, _) in after.match_indices("delegates") {
        let prev_ok = idx == 0 || !after[..idx].chars().next_back().is_some_and(is_word);
        let end = idx + "delegates".len();
        let next_ok = end == after.len() || !after[end..].chars().next().is_some_and(is_word);
        if prev_ok && next_ok {
            return after[..idx].trim_end();
        }
    }
    after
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
    let before: String = chars[..cursor - typed].iter().collect();
    let code_before = before.trim();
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
    let Some(state) = me.lines.get(index) else {
        return "line_out_of_bounds";
    };
    if matches!(
        me.kind,
        FileKind::Enum | FileKind::Struct | FileKind::Interface
    ) || state.depth == 0
    {
        return match classify_outside_expr(
            me.kind,
            state.special_inside,
            &state.pending,
            code_before,
        ) {
            Ok(_) => "unclosed_or_no_holder",
            Err(reason) => reason,
        };
    }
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
    let state = me.lines.get(index)?;
    let code_before = before.trim();
    let first = code_before
        .split(|ch: char| !is_word(ch))
        .next()
        .unwrap_or("");

    let outside_kind = if matches!(
        me.kind,
        FileKind::Enum | FileKind::Struct | FileKind::Interface
    ) || state.depth == 0
    {
        Some(
            classify_outside_expr(me.kind, state.special_inside, &state.pending, code_before)
                .ok()?,
        )
    } else {
        None
    };

    let allow_self = match outside_kind {
        Some(OutsideKind::Var { allow_self }) => allow_self,
        Some(_) => false,
        None => {
            let decl_line = (0..index)
                .rev()
                .find(|&i| me.lines.get(i).is_some_and(|l| l.depth == 0 && !l.sig_open))
                .and_then(|i| lines.get(i))
                .copied()
                .unwrap_or("")
                .trim_start();
            let decl_first = decl_line
                .split(|ch: char| !is_word(ch))
                .next()
                .unwrap_or("");
            !has_word(decl_line, "static")
                && !matches!(decl_first, "local" | "const" | "type" | "export")
        }
    };

    // A name that is being declared is not completed.
    if outside_kind.is_none() {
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
        // Mint-specific body clauses (`case ...`, `expr is |`, `replicate(|)`) are
        // answered deterministically by `mint_core::complete`.
        if !in_call
            && (first == "case"
                || first == "match"
                || (!member
                    && !quoted
                    && code_before.strip_suffix("is").is_some_and(|head| {
                        head.is_empty() || !head.chars().next_back().is_some_and(is_word)
                    }))
                || code_before.ends_with("replicate("))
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
            if spaced && matches!(last.as_str(), "local" | "const" | "for" | "function" | "is") {
                return None;
            }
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
    let effective_after = if outside_kind == Some(OutsideKind::HasExpr) {
        strip_trailing_delegates(after)
    } else {
        after
    };
    let opener = if outside_kind.is_some() {
        None
    } else {
        match first {
            "if" | "elseif" if !has_word(&format!("{before} {effective_after}"), "then") => {
                Some("then")
            }
            "while" | "for" if !has_word(&format!("{before} {effective_after}"), "do") => {
                Some("do")
            }
            _ => None,
        }
    };
    let called = effective_after.trim_start().starts_with('(');
    // The line opens a block and says so itself (`if x then`).
    let opens = outside_kind.is_none()
        && opener.is_none()
        && matches!(first, "if" | "while" | "for")
        && (effective_after.ends_with("then") || effective_after.ends_with("do"));
    let returns = outside_kind.is_none() && first == "return";
    let indent = before.len() - before.trim_start().len();
    let func_param_default = outside_kind == Some(OutsideKind::FuncParamDefault);
    let probe_before = if matches!(outside_kind, Some(OutsideKind::Var { .. })) {
        normalize_var_probe_before(&before)
    } else {
        before.clone()
    };
    let build = |call: bool, end: bool| -> Option<Copy> {
        let mut line = format!(
            "{probe_before}{marker}{}{effective_after}",
            if call { "()" } else { "" }
        );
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
        if end && !func_param_default {
            line.push_str(" end");
        }
        if !comment.is_empty() {
            line.push(' ');
            line.push_str(comment);
        }
        if end && func_param_default {
            line.push_str("\nend");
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
    let ends: &[bool] = if func_param_default {
        &[false, true]
    } else if outside_kind.is_some() {
        &[false]
    } else {
        match (opener, first) {
            (Some(_), "elseif") => &[false],
            (Some(_), _) => &[true, false],
            (None, _) if opens || returns => &[false, true],
            (None, _) => &[false],
        }
    };
    // What follows `return` is a value: the marker need not be called.
    // In a string it is text.
    let calls: &[bool] = if returns || quoted {
        &[false]
    } else if outside_kind.is_some() && !member && !in_call {
        &[false, !called]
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
        allow_self,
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
