//! Lenient, line-based schema recovery for editor features.
//!
//! `mint schema` must fail on a real diagnostic: the compiler is the source of
//! truth. Editors cannot afford that, because the buffer they hold is almost
//! always half-written — the user is literally typing the line that needs the
//! completion. [`parse_schema`] is the forgiving half of that contract: it never
//! reports an error, keeps every declaration it can recognise, and skips the
//! rest line by line, so one malformed line cannot hide the members above and
//! below it.
//!
//! This is a *lexical* index, not a parser: it drives completion and semantic
//! colours only, and every member it reports is one the strict parser would also
//! report once the line is finished.
use crate::{
    config::{Side, valid_identifier},
    schema::{ClassSchema, Field, Handler, Method, MethodKind, Order, Parameter, Signal},
};

/// Split a parameter list by top-level commas, keeping nested generics, function
/// types and table types intact (`{number}` and `(number) -> string` stay whole).
pub(crate) fn split_top_level(text: &str) -> Vec<&str> {
    let mut result = Vec::new();
    let (mut depth, mut start, mut i) = (0i32, 0usize, 0usize);
    let mut quote: Option<u8> = None;
    let bytes = text.as_bytes();
    while i < bytes.len() {
        let c = bytes[i];
        match quote {
            Some(_) if c == b'\\' => i += 1,
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None => match c {
                b'"' | b'\'' | b'`' => quote = Some(c),
                b'(' | b'{' | b'[' | b'<' => depth += 1,
                b')' | b'}' | b']' | b'>' => depth -= 1,
                b',' if depth == 0 => {
                    result.push(&text[start..i]);
                    start = i + 1;
                }
                _ => {}
            },
        }
        i += 1;
    }
    result.push(&text[start..]);
    result
}

/// `name: Type = default`, with every part optional except the name.
fn parameter(text: &str) -> Option<Parameter> {
    let text = text.trim();
    if text.is_empty() || text == "..." {
        return None;
    }
    let (head, default) = match text.find('=') {
        Some(index) => (&text[..index], Some(text[index + 1..].trim())),
        None => (text, None),
    };
    let (name, type_name) = match head.trim().split_once(':') {
        Some((name, ty)) => (name.trim(), Some(ty.trim())),
        None => (head.trim(), None),
    };
    if !valid_identifier(name) {
        return None;
    }
    Some(Parameter {
        name: name.to_owned(),
        type_name: type_name
            .filter(|ty| !ty.is_empty() && *ty != "auto")
            .map(str::to_owned),
        default: default.filter(|value| !value.is_empty()).map(str::to_owned),
    })
}

/// Parse the contents of a `( ... )` list, tolerating a missing `)`.
fn parameters(text: &str) -> Vec<Parameter> {
    split_top_level(text)
        .into_iter()
        .filter_map(parameter)
        .collect()
}

/// Grab a balanced `( ... )` body starting at `open`, or everything that follows
/// when the closing parenthesis has not been typed yet.
pub(crate) fn paren_group(line: &str, open: usize) -> &str {
    let rest = &line[open + 1..];
    let mut depth = 1i32;
    for (index, c) in rest.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return &rest[..index];
                }
            }
            _ => {}
        }
    }
    rest
}

/// `name(args)` head after a keyword, returning the name and its parameters.
fn head(line: &str, keyword: &str) -> Option<(String, Vec<Parameter>)> {
    let rest = line[keyword.len()..].trim_start();
    let open = rest.find('(')?;
    let name = rest[..open].trim();
    if !valid_identifier(name) {
        return None;
    }
    Some((name.to_owned(), parameters(paren_group(rest, open))))
}

/// Find a member keyword at depth zero of the modifier list, e.g. the `var` in
/// `private reactive var`, returning the byte offset just past it.
fn keyword_at(line: &str, keyword: &str) -> Option<usize> {
    let mut offset = 0;
    for word in line.split_whitespace() {
        let at = line[offset..].find(word)? + offset;
        offset = at + word.len();
        if word == keyword {
            return Some(offset);
        }
        if matches!(word, "var" | "const" | "func" | "signal" | "on") {
            return None;
        }
    }
    None
}

/// Modifiers in any order: a half-typed line has not been validated yet.
fn modifiers(line: &str) -> (bool, bool, bool) {
    let (mut private, mut is_static, mut reactive) = (false, false, false);
    for word in line.split_whitespace() {
        match word {
            "private" => private = true,
            "static" => is_static = true,
            "reactive" => reactive = true,
            _ => {}
        }
        if matches!(word, "var" | "const" | "func" | "signal" | "on") {
            break;
        }
    }
    (private, is_static, reactive)
}

fn field(rest: &str, line: &str, number: usize) -> Option<Field> {
    let rest = rest.trim_start();
    let name: String = rest
        .chars()
        .take_while(|c| c.is_alphanumeric() || *c == '_')
        .collect();
    if !valid_identifier(&name) {
        return None;
    }
    let after = rest[name.len()..].trim_start();
    let type_name = after
        .strip_prefix(':')
        .and_then(|ty| ty.split('=').next())
        .map(str::trim)
        .filter(|ty| !ty.is_empty() && *ty != "=")
        .map(str::to_owned);
    let (private, is_static, reactive) = modifiers(line);
    Some(Field {
        name,
        type_name,
        private,
        is_static,
        reactive,
        ready: false,
        annotations: strip_annotations(line).1,
        annotation_args: Default::default(),
        line: number,
        replication_index: None,
        inferred_type: None,
    })
}

fn method(rest: &str, line: &str, number: usize) -> Option<Method> {
    let (name, params) = head(&format!("func{rest}"), "func")?;
    let (private, is_static, _) = modifiers(line);
    let returns = line
        .rsplit_once(')')
        .and_then(|(_, tail)| tail.trim_start().strip_prefix(':'))
        .map(str::trim)
        .filter(|ty| !ty.is_empty())
        .map(str::to_owned);
    Some(Method {
        name,
        kind: if is_static {
            MethodKind::Static
        } else if private {
            MethodKind::Private
        } else if modifiers(line).0 && line.contains("override") {
            MethodKind::Override
        } else {
            MethodKind::Public
        },
        params,
        returns,
        annotations: strip_annotations(line).1,
        annotation_args: Default::default(),
        line: number,
        remote: None,
    })
}

fn is_header(line: &str) -> bool {
    let first = line.split_whitespace().next().unwrap_or("");
    matches!(
        first,
        "className"
            | "name"
            | "extends"
            | "tags"
            | "pooled"
            | "service"
            | "package"
            | "dynamic"
            | "tracked"
            | "enum"
            | "struct"
            | "interface"
            | "use"
            | "implements"
            | "import"
    ) || first == "@"
        || (first.starts_with('@')
            && (strip_annotations(line).0.is_empty() || !looks_like_member_start(line)))
}

fn bracket_delta(line: &str) -> i32 {
    let mut delta = 0i32;
    let mut quote: Option<u8> = None;
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i];
        match quote {
            Some(_) if c == b'\\' => i += 1,
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None => match c {
                b'"' | b'\'' | b'`' => quote = Some(c),
                b'(' | b'{' | b'[' => delta += 1,
                b')' | b'}' | b']' => delta -= 1,
                _ => {}
            },
        }
        i += 1;
    }
    delta
}

fn looks_like_member_start(trimmed: &str) -> bool {
    let (after_ann, _) = strip_annotations(trimmed);
    let first = after_ann.split_whitespace().next().unwrap_or("");
    matches!(
        first,
        "var"
            | "const"
            | "func"
            | "signal"
            | "on"
            | "private"
            | "static"
            | "override"
            | "reactive"
            | "requires"
            | "has"
            | "end"
    )
}

/// Index members without validating them: member order is free, and any line
/// that does not look like a declaration is skipped.
pub fn parse_schema(source: &str, file: &str, default_side: Side) -> ClassSchema {
    let stem = std::path::Path::new(file)
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or("")
        .to_owned();
    let mut schema = ClassSchema::new(stem, file, default_side);
    let mut headers_open = true;
    // Nesting of Luau blocks inside a member body, so their `end`s are not
    // mistaken for the end of the member itself.
    let mut depth = 0i32;
    let mut prev_continues = false;
    let raw_lines: Vec<&str> = source.lines().collect();
    let mut index = 0usize;
    while index < raw_lines.len() {
        let number = index + 1;
        let raw = raw_lines[index];
        index += 1;
        let stripped = match raw.find("--") {
            Some(at) => &raw[..at],
            None => raw,
        }
        .trim();
        if stripped.is_empty() {
            continue;
        }
        if depth > 0 {
            depth += block_delta_after(stripped, prev_continues);
            prev_continues = line_continues_expr(stripped);
            if depth <= 0 {
                depth = 0;
            }
            continue;
        }
        let mut joined = stripped.to_owned();
        let mut open_brackets = bracket_delta(stripped);
        if looks_like_member_start(stripped)
            || stripped.starts_with('@')
            || (headers_open && is_header(stripped))
        {
            while open_brackets > 0 && index < raw_lines.len() {
                let next_raw = raw_lines[index];
                let next_stripped = match next_raw.find("--") {
                    Some(at) => &next_raw[..at],
                    None => next_raw,
                }
                .trim();
                let unindented = !next_raw.starts_with(' ') && !next_raw.starts_with('\t');
                if unindented
                    && (looks_like_member_start(next_stripped)
                        || (headers_open && is_header(next_stripped)))
                {
                    break;
                }
                index += 1;
                if !next_stripped.is_empty() {
                    joined.push(' ');
                    joined.push_str(next_stripped);
                    open_brackets += bracket_delta(next_stripped);
                }
            }
            // If `func Name(...)` closed its `)` on a continuation line and `: ReturnType`
            // continues across lines (`|` / `{` / `(`), absorb open return-type brackets too.
            if joined.ends_with(':') && index < raw_lines.len() {
                let next_raw = raw_lines[index];
                let next_stripped = match next_raw.find("--") {
                    Some(at) => &next_raw[..at],
                    None => next_raw,
                }
                .trim();
                if !next_stripped.is_empty() && !looks_like_member_start(next_stripped) {
                    index += 1;
                    joined.push(' ');
                    joined.push_str(next_stripped);
                    open_brackets += bracket_delta(next_stripped);
                    while open_brackets > 0 && index < raw_lines.len() {
                        let cont_raw = raw_lines[index];
                        let cont_stripped = match cont_raw.find("--") {
                            Some(at) => &cont_raw[..at],
                            None => cont_raw,
                        }
                        .trim();
                        if (!cont_raw.starts_with(' ') && !cont_raw.starts_with('\t'))
                            && looks_like_member_start(cont_stripped)
                        {
                            break;
                        }
                        index += 1;
                        if !cont_stripped.is_empty() {
                            joined.push(' ');
                            joined.push_str(cont_stripped);
                            open_brackets += bracket_delta(cont_stripped);
                        }
                    }
                }
            }
        }
        let line = joined.as_str();
        if headers_open && is_header(line) {
            let mut words = line.split_whitespace();
            let key = words.next().unwrap_or("");
            let value = words.next().unwrap_or("");
            match key {
                "className" | "name" if valid_identifier(value) => {
                    schema.class_name = Some(value.to_owned());
                    schema.name = value.to_owned();
                }
                "enum" | "struct" | "interface" if valid_identifier(value) => {
                    schema.class_name = Some(value.to_owned());
                    schema.name = value.to_owned();
                    schema.file_kind = Some(key.to_owned());
                    schema.parent.clear();
                    headers_open = false;
                }
                "extends" if !value.is_empty() => schema.parent = value.to_owned(),
                "tags" => {
                    schema.tags = tags(value_of(line, "tags"));
                }
                "tracked" => {
                    schema.tracked_tags =
                        tags(value_of(line, "tracked").trim_start_matches("tags"));
                }
                "dynamic" => schema.dynamic_tags = true,
                "@server" => schema.side = Side::Server,
                "@client" => schema.side = Side::Client,
                _ => {}
            }
            continue;
        }
        headers_open = false;
        match schema.file_kind.as_deref() {
            Some("enum") => {
                if line == "end" {
                    break;
                }
                let variant = line.trim_end_matches(',').trim();
                if variant != "end"
                    && valid_identifier(variant)
                    && !schema.fields.iter().any(|known| known.name == variant)
                {
                    schema.fields.push(Field {
                        name: variant.to_owned(),
                        type_name: None,
                        private: false,
                        is_static: true,
                        reactive: false,
                        ready: false,
                        annotations: vec![],
                        annotation_args: Default::default(),
                        line: number,
                        replication_index: None,
                        inferred_type: None,
                    });
                }
                continue;
            }
            Some("struct") => {
                if line == "end" {
                    break;
                }
                if let Some(parsed) = field(line, line, number)
                    && parsed.name != "end"
                    && line[parsed.name.len()..].trim_start().starts_with(':')
                    && !schema.fields.iter().any(|known| known.name == parsed.name)
                {
                    schema.fields.push(parsed);
                }
                continue;
            }
            Some("interface") => {
                if line == "end" {
                    break;
                }
                if let Some(at) = keyword_at(line, "signal") {
                    if let Some((name, params)) = head(&format!("signal{}", &line[at..]), "signal")
                    {
                        schema.signals.push(Signal {
                            name,
                            params,
                            line: number,
                        });
                    }
                    continue;
                }
                if let Some(at) = keyword_at(line, "func") {
                    if let Some(method) = method(&line[at..], line, number)
                        && !schema.methods.iter().any(|known| known.name == method.name)
                    {
                        schema.methods.push(method);
                    }
                    continue;
                }
                continue;
            }
            _ => {}
        }
        if let Some(at) = keyword_at(line, "var").or_else(|| keyword_at(line, "const")) {
            let at = if keyword_at(line, "var").is_some() {
                at
            } else {
                keyword_at(line, "const").unwrap_or(at)
            };
            if let Some(field) = field(&line[at..], line, number)
                && !schema.fields.iter().any(|known| known.name == field.name)
            {
                schema.fields.push(field);
            }
            depth = (depth + block_delta_after(line, prev_continues)).max(0);
            prev_continues = line_continues_expr(line);
            continue;
        }
        if let Some(at) = keyword_at(line, "signal") {
            if let Some((name, params)) = head(&format!("signal{}", &line[at..]), "signal") {
                schema.signals.push(Signal {
                    name,
                    params,
                    line: number,
                });
            }
            depth = (depth + block_delta_after(line, prev_continues)).max(0);
            prev_continues = line_continues_expr(line);
            continue;
        }
        if let Some(at) = keyword_at(line, "func") {
            if let Some(method) = method(&line[at..], line, number)
                && !schema.methods.iter().any(|known| known.name == method.name)
            {
                schema.methods.push(method);
            }
            depth = (depth + block_delta_after(line, prev_continues)).max(0);
            prev_continues = line_continues_expr(line);
            continue;
        }
        if let Some(at) = keyword_at(line, "on") {
            if let Some((target, params)) = head(&format!("on{}", &line[at..]), "on") {
                schema.ons.push(Handler {
                    target,
                    params,
                    order: Order::default(),
                    line: number,
                });
            }
            depth = (depth + block_delta_after(line, prev_continues)).max(0);
            prev_continues = line_continues_expr(line);
            continue;
        }
        depth = (depth + block_delta_after(line, prev_continues)).max(0);
        prev_continues = line_continues_expr(line);
    }
    schema
}

fn value_of<'a>(line: &'a str, key: &str) -> &'a str {
    line[key.len()..].trim_start()
}

fn tags(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(str::trim)
        .filter(|tag| !tag.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The line without its leading `@annotation` or `@annotation(...)` words,
/// and the names of those annotations.
pub(crate) fn strip_annotations(line: &str) -> (&str, Vec<String>) {
    let mut rest = line.trim_start();
    let mut names = Vec::new();
    while let Some(after) = rest.strip_prefix('@') {
        let length = after
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .map(char::len_utf8)
            .sum::<usize>();
        if length == 0 {
            break;
        }
        names.push(after[..length].to_owned());
        let mut tail = &after[length..];
        if tail.starts_with('(') {
            let group = paren_group(tail, 0);
            // Past the closing parenthesis, or the whole rest when it has
            // not been typed yet.
            tail = tail.get(group.len() + 2..).unwrap_or("");
        }
        rest = tail.trim_start();
    }
    (rest, names)
}

/// Whether the line opens a member with a body: `func` or `on` after
/// nothing but annotations and modifiers.
pub(crate) fn opens_member(line: &str) -> bool {
    let (rest, _) = strip_annotations(line);
    for word in rest.split_whitespace() {
        match word {
            "private" | "static" | "override" | "reactive" | "async" => {}
            "func" | "on" => return true,
            _ => return word.starts_with("func(") || word.starts_with("on("),
        }
    }
    false
}

/// The keywords and `;` of a line of Luau, without what is inside strings.
fn code_words(line: &str) -> Vec<&str> {
    let mut words = Vec::new();
    let mut chars = line.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        if matches!(c, '"' | '\'' | '`') {
            while let Some((_, inner)) = chars.next() {
                if inner == '\\' {
                    chars.next();
                } else if inner == c {
                    break;
                }
            }
        } else if c == ';' {
            words.push(&line[at..at + 1]);
        } else if c.is_alphanumeric() || c == '_' {
            let mut end = at + c.len_utf8();
            while let Some((next, inner)) = chars.peek().copied() {
                if inner.is_alphanumeric() || inner == '_' {
                    end = next + inner.len_utf8();
                    chars.next();
                } else {
                    break;
                }
            }
            words.push(&line[at..end]);
        }
    }
    words
}

pub(crate) fn line_continues_expr(line: &str) -> bool {
    let trimmed = line.trim_end();
    if trimmed.is_empty() {
        return false;
    }
    if trimmed.ends_with([
        '=', ':', '(', '[', ',', '+', '-', '*', '/', '^', '%', '|', '&',
    ]) && !trimmed.ends_with("==")
        && !trimmed.ends_with("~=")
        && !trimmed.ends_with("<=")
        && !trimmed.ends_with(">=")
    {
        return true;
    }
    if trimmed.ends_with("..") || trimmed.ends_with("->") {
        return true;
    }
    let last_word = code_words(trimmed).last().copied().unwrap_or("");
    matches!(last_word, "return" | "and" | "or" | "not" | "elseif")
}

/// How many blocks the line opens, minus how many it closes. Words are
/// counted whole and outside strings, so `doubled` is not a `do`. An `if`
/// opens a block only as a statement: `local x = if a then b else c` has no
/// `end`. A `match` statement (the first word of its line, followed by the
/// value) has an `end` of its own; `string.match(...)` and a variable named
/// `match` do not.
#[cfg(test)]
fn block_delta(line: &str) -> i32 {
    block_delta_after(line, false)
}

pub(crate) fn block_delta_after(line: &str, prev_continues: bool) -> i32 {
    let mut delta = 0;
    let mut previous = "";
    let trimmed = line.trim_start();
    if !prev_continues
        && trimmed.strip_prefix("match").is_some_and(|rest| {
            rest.starts_with([' ', '\t'])
                && !rest.trim_start().starts_with(['=', ',', '.', ':', '('])
        })
    {
        delta += 1;
    }
    let words = code_words(line);
    // Single-line `if cond then a else b` (with an expression after `else` and no `end`)
    // is a Luau `if` expression, not a statement block.
    let inline_if_expr = words.first() == Some(&"if")
        && words.contains(&"then")
        && !words.contains(&"end")
        && words
            .iter()
            .rposition(|w| *w == "else")
            .is_some_and(|pos| pos + 1 < words.len());
    for word in words {
        match word {
            "function" | "do" | "repeat" => delta += 1,
            "if" if matches!(
                previous,
                "" | "then" | "else" | "do" | "repeat" | "end" | ";"
            ) && !(previous.is_empty() && (prev_continues || inline_if_expr)) =>
            {
                delta += 1
            }
            "end" | "until" => delta -= 1,
            _ => {}
        }
        previous = word;
    }
    delta + i32::from(opens_member(line))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn shared() -> Side {
        Side::Shared
    }
    #[test]
    fn a_match_statement_does_not_end_the_function_it_is_in() {
        // Before Round 8 the `end` of a `match` closed the function for this
        // index: the lines after it were read as declarations of the class.
        let source = "className Probe\n\
                      func Check(value: State)\n\
                      \x20   match value\n\
                      \x20   case State.Idle\n\
                      \x20       print(1)\n\
                      \x20   end\n\
                      \x20   var notAField: number = 1\n\
                      end\n\
                      var after: number = 2\n";
        let schema = parse_schema(source, "Probe.mint", shared());
        let fields: Vec<_> = schema.fields.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(fields, ["after"]);
        assert_eq!(block_delta("match value"), 1);
        assert_eq!(block_delta("local match = 1"), 0);
        assert_eq!(block_delta("match = 2"), 0);
        assert_eq!(block_delta("local a = string.match(s, p)"), 0);
    }
    #[test]
    fn keeps_every_member_in_any_order() {
        let source = "className Probe\n\
                      signal Boom(power: number)\n\
                      var Alpha: number = 1\n\
                      on Heartbeat(dt)\n  Alpha += dt\nend\n\
                      private var Beta: string = \"b\"\n\
                      reactive var Gamma: number = 3\n\
                      static var Delta: number = 4\n\
                      func Act()\n  Alpha += 1\nend\n\
                      private func Hide()\nend\n\
                      static func Total(): number\n  return 0\nend\n";
        let schema = parse_schema(source, "Probe.mint", shared());
        let fields: Vec<_> = schema.fields.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(fields, ["Alpha", "Beta", "Gamma", "Delta"]);
        let find = |name: &str| schema.fields.iter().find(|f| f.name == name).unwrap();
        assert!(find("Beta").private);
        assert!(find("Delta").is_static);
        assert!(find("Gamma").reactive);
        assert_eq!(schema.signals.len(), 1);
        assert_eq!(schema.signals[0].name, "Boom");
        assert_eq!(
            schema.signals[0].params[0].type_name.as_deref(),
            Some("number")
        );
        assert_eq!(schema.ons[0].target, "Heartbeat");
        assert_eq!(schema.ons[0].params[0].name, "dt");
        let methods: Vec<_> = schema
            .methods
            .iter()
            .map(|m| (m.name.as_str(), m.kind))
            .collect();
        assert_eq!(methods[0].0, "Act");
        assert_eq!(methods[1].0, "Hide");
        assert_eq!(methods[1].1, MethodKind::Private);
        assert_eq!(methods[2].0, "Total");
        assert_eq!(methods[2].1, MethodKind::Static);
    }
    #[test]
    fn survives_half_typed_lines() {
        let source = "className Probe\n\
                      signal Damaged(amount: number)\n\
                      var Elapsed: number = 0\n\
                      func Go()\n  Damaged:Con\nend\n";
        let schema = parse_schema(source, "Probe.mint", shared());
        assert_eq!(schema.signals[0].name, "Damaged");
        assert_eq!(schema.fields[0].name, "Elapsed");
        assert_eq!(schema.methods[0].name, "Go");
    }
    #[test]
    fn unterminated_call_does_not_hide_the_signal() {
        // The exact completion scenario: the call is open, the buffer ends there.
        let source = "className Probe\nsignal Damaged(amount: number)\nfunc Go()\n  Damaged:Connect(function(amount)\n";
        let schema = parse_schema(source, "Probe.mint", shared());
        assert_eq!(schema.signals[0].name, "Damaged");
        assert_eq!(schema.methods[0].name, "Go");
    }
    #[test]
    fn header_and_side_are_recognised() {
        let source = "--!strict\n@client\nclassName Hud\nextends Frame\ntags Hud, Widget\nvar Visible: boolean = true\n";
        let schema = parse_schema(source, "Hud.mint", shared());
        assert_eq!(schema.class_name.as_deref(), Some("Hud"));
        assert_eq!(schema.parent, "Frame");
        assert_eq!(schema.side, Side::Client);
        assert_eq!(schema.tags, ["Hud", "Widget"]);
        assert_eq!(schema.fields.len(), 1);
    }
    #[test]
    fn nested_ends_do_not_hide_members() {
        let source = "className Probe\nfunc Go()\n  if true then\n    print(1)\n  end\nend\nvar After: number = 1\n";
        let schema = parse_schema(source, "Probe.mint", shared());
        assert_eq!(schema.fields[0].name, "After");
        assert_eq!(schema.methods.len(), 1);
    }
    #[test]
    fn parameter_lists_keep_nested_types() {
        let schema = parse_schema(
            "className P\nsignal Hit(amount: number, source: Instance?, map: {string}, cb: (number) -> string)\n",
            "P.mint",
            shared(),
        );
        let params = &schema.signals[0].params;
        assert_eq!(params.len(), 4);
        assert_eq!(params[2].type_name.as_deref(), Some("{string}"));
        assert_eq!(params[3].type_name.as_deref(), Some("(number) -> string"));
    }
    #[test]
    fn missing_close_paren_still_reports_parameters() {
        let schema = parse_schema(
            "className P\nsignal Hit(amount: number\n",
            "P.mint",
            shared(),
        );
        assert_eq!(schema.signals[0].params[0].name, "amount");
    }

    #[test]
    fn blocks_are_counted_by_whole_words_outside_strings() {
        assert_eq!(block_delta("local doubled = redo + pretend"), 0);
        assert_eq!(block_delta("print(\"do then end function\")"), 0);
        assert_eq!(block_delta("for i = 1, 3 do"), 1);
        assert_eq!(block_delta("if a then return end"), 0);
        assert_eq!(block_delta("if a then"), 1);
        assert_eq!(block_delta("elseif b then"), 0);
        assert_eq!(block_delta("local x = if a then b else c"), 0);
        assert_eq!(block_delta("local f = function()"), 1);
        assert_eq!(block_delta("until done"), -1);
        assert_eq!(block_delta("static func Total(): number"), 1);
        assert_eq!(block_delta("@remote(server) private func Hit()"), 1);
        assert_eq!(
            block_delta("if on then"),
            1,
            "`on` as a name opens no member"
        );
    }

    #[test]
    fn members_after_a_body_and_annotated_members_are_kept() {
        let source = "@server\n@replicated(rate = 15)\nclassName Hero\n\n@replicated var hp: number = 100\nfunc Damage(amount: number)\n    local doubled = amount * 2\n    local text = \"do it\" .. tostring(doubled)\n    if doubled > 3 then hp -= doubled end\nend\n\nstatic func Make(): Hero\n    return Hero.new()\nend\nvar late: number = 1\n";
        let schema = parse_schema(source, "Hero.mint", shared());
        assert_eq!(schema.side, Side::Server);
        let fields: Vec<_> = schema.fields.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(fields, ["hp", "late"]);
        assert_eq!(schema.fields[0].annotations, ["replicated"]);
        assert_eq!(schema.fields[0].line, 5);
        let methods: Vec<_> = schema.methods.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(methods, ["Damage", "Make"]);
        assert!(matches!(schema.methods[1].kind, MethodKind::Static));
    }
}
