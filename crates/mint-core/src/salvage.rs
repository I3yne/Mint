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
fn split_top_level(text: &str) -> Vec<&str> {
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
fn paren_group(line: &str, open: usize) -> &str {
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
        annotations: vec![],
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
        annotations: vec![],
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
            | "dynamic"
            | "tracked"
            | "enum"
            | "struct"
    ) || first.starts_with('@')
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
    for (index, raw) in source.lines().enumerate() {
        let number = index + 1;
        let line = match raw.find("--") {
            Some(at) => &raw[..at],
            None => raw,
        }
        .trim();
        if line.is_empty() {
            continue;
        }
        if depth > 0 {
            depth += block_delta(line);
            if depth <= 0 {
                depth = 0;
            }
            continue;
        }
        if headers_open && is_header(line) {
            let mut words = line.split_whitespace();
            let key = words.next().unwrap_or("");
            let value = words.next().unwrap_or("");
            match key {
                "className" | "name" if valid_identifier(value) => {
                    schema.class_name = Some(value.to_owned());
                    schema.name = value.to_owned();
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
            depth += block_delta(line);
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
            depth += block_delta(line);
            continue;
        }
        if let Some(at) = keyword_at(line, "func") {
            if let Some(method) = method(&line[at..], line, number)
                && !schema.methods.iter().any(|known| known.name == method.name)
            {
                schema.methods.push(method);
            }
            depth += block_delta(line);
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
            depth += block_delta(line);
            continue;
        }
        depth += block_delta(line);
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

/// How much a line opens (or closes) for block tracking. `end` is covered by the
/// `)`/`end` half so `end)` on a completion line balances correctly.
fn block_delta(line: &str) -> i32 {
    let opens = line.matches("function").count() as i32
        + line.matches(" do").count() as i32
        + line.matches(" then").count() as i32
        + line.matches(" repeat").count() as i32
        + line.matches(" do$").count() as i32;
    let closes = line.matches("end").count() as i32 + line.matches("until").count() as i32;
    let member_open = i32::from(line.starts_with("func ") || line.starts_with("on "));
    opens + member_open - closes
}

#[cfg(test)]
mod tests {
    use super::*;
    fn shared() -> Side {
        Side::Shared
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
}
