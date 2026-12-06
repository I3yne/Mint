//! Completion from what Mint itself knows (Round 8, M2).
//!
//! The answer is computed from the position, never from a word list: the
//! lines above the cursor say whether it stands in the header of a class
//! file, between two members, or in a function body, and the words before it
//! on its line say what may come next. Where that cannot be told, the answer
//! is `None` and the editor shows nothing from Mint.
//!
//! **The rule of this module: an item is offered only where the compiler
//! accepts it.** Every condition below was first observed by compiling (the
//! notes are in `docs/PROGRESS.md`, "R8 M2"), and
//! `tests/complete_properties.rs` accepts every offered item, at every line
//! of every file of a project, and compiles the result. A condition that is
//! too strict costs a missing item. A condition that is too loose fails that
//! test.
//!
//! The index is lexical ([`crate::salvage`] and the scan below), so it works
//! on a buffer that does not compile.
use crate::{
    config::{Side, valid_identifier},
    plugins::PluginSet,
    salvage,
    schema::{ClassSchema, MethodKind, Parameter},
};
use std::collections::{BTreeSet, HashSet};

pub mod probe;

/// What kind of thing an item is. The server maps it to an LSP kind; the
/// property test uses it to know how to finish the line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemKind {
    /// A word of the language: `var`, `extends`, `local`.
    Keyword,
    /// An annotation that is a line of the class header (`@server`).
    ClassAnnotation,
    /// An annotation of the declaration that follows it (`@ready`).
    MemberAnnotation,
    Class,
    Component,
    Interface,
    /// A scheduled event or phase: `Heartbeat`, `Startup`.
    Event,
    Signal,
    Method,
    /// A Roblox service after `service`.
    Service,
    /// A field of the class, as a bare name in a function body.
    Field,
    Enum,
    Struct,
    /// An alias of `mint-packages.json`, after `package`.
    Package,
    /// A Luau built-in type, Roblox API type, or file-local `type` alias.
    Type,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub label: String,
    /// The text that replaces the typed word. Plain text, no placeholders.
    pub insert: String,
    pub kind: ItemKind,
    /// One short line for the menu.
    pub detail: String,
}

/// The items for a position, and where the word they replace starts and ends.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    /// Column (1-based, in characters) of the first character of the word
    /// being typed; the cursor's column when no word has been started.
    pub start: usize,
    /// Column (1-based, in characters) just past the word being replaced.
    pub end: usize,
    pub items: Vec<Item>,
}

/// One `.mint` file of the project other than the one being edited.
#[derive(Clone, Copy, Debug)]
pub struct File<'a> {
    /// The file name without `.mint`.
    pub stem: &'a str,
    pub text: &'a str,
}

/// One alias of mint-packages.json, offered after `package`. The engine
/// never reads the file; the caller passes what the project maps (an empty
/// list where there is no mapping file).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackageAlias {
    /// The alias used in `.mint` code.
    pub alias: String,
    /// The entry's `realm`: `true` for `server`, which only a server class
    /// may name (MINT1606).
    pub server: bool,
}

pub struct Request<'a> {
    /// The buffer, with `\n` line ends.
    pub text: &'a str,
    /// The file name of the buffer without `.mint`.
    pub stem: &'a str,
    /// 1-based line and column (in characters) of the cursor.
    pub line: usize,
    pub column: usize,
    /// `defaultSide` of `mint.config`.
    pub default_side: Option<Side>,
    /// Every other `.mint` file of the project.
    pub files: &'a [File<'a>],
    /// The enabled plugins: they own `@remote`, `@replicated`, `@bind`.
    pub plugins: &'a PluginSet,
    /// The aliases of `mint-packages.json`; empty without one.
    pub packages: &'a [PackageAlias],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FileKind {
    Class,
    System,
    Component,
    Interface,
    Enum,
    Struct,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LineClass {
    /// Empty, or only a comment.
    Blank,
    Header,
    Member,
    Body,
}

/// What is known before a line, and what the line turned out to be.
#[derive(Clone, Debug)]
struct LineState {
    /// Open blocks before the line: 0 between members.
    depth: i32,
    /// Every line above is a header line.
    headers_open: bool,
    /// Annotations on lines of their own directly above, waiting for a
    /// declaration.
    pending: Vec<String>,
    /// `@remote(...)` is among them: it has arguments.
    pending_remote_to: bool,
    /// Open `(`, `{` and `[` in the function body so far.
    brackets: i32,
    /// Open `(`, `{` and `[` at top level (`depth == 0`) so far.
    top_brackets: i32,
    /// A `func` or `on` parameter list `(` is still open above this line.
    sig_open: bool,
    /// The nearest code line above ends with an expression continuation.
    prev_continues: bool,
    /// Strictly inside an open `enum` / `struct` / `interface` block.
    special_inside: bool,
    /// The code of the nearest line above that has any.
    previous: String,
    class: LineClass,
    /// `Some(kind)` when the line stands in a `service { ... }` or
    /// `package { ... }` block (the opening line included).
    header_block: Option<&'static str>,
    /// A header line below the first member, where the compiler rejects it
    /// (MINT0102). A member typed above it would put it there.
    late_header: bool,
}

/// One `has field := Class.new(...) delegates A, B`.
#[derive(Clone, Debug)]
struct Owned {
    field: String,
    class: String,
    delegates: Vec<String>,
}

/// One file, as far as its text tells without compiling.
struct Summary<'a> {
    stem: &'a str,
    raw_text: &'a str,
    /// The name the file declares: `className`, or the name after
    /// `interface`, `enum`, `struct`.
    declared: Option<String>,
    kind: FileKind,
    side: Side,
    explicit_side: bool,
    parent: String,
    /// Header keywords present.
    keys: BTreeSet<&'static str>,
    uses: Vec<String>,
    /// Class annotations other than the side.
    annotations: Vec<String>,
    /// Annotations on members.
    member_annotations: BTreeSet<String>,
    replicated_fields: Vec<String>,
    owned: Vec<Owned>,
    /// Names after `requires var` and `requires func`.
    requires: Vec<String>,
    /// Those of them after `requires func`.
    required_funcs: Vec<String>,
    schema: ClassSchema,
    /// Roblox services and package aliases named by this file's `service`
    /// and `package` declarations, both forms, excluding the line the
    /// cursor is on (it is blanked). What is declared may not be offered
    /// again: the compiler rejects a duplicate.
    service_names: BTreeSet<String>,
    package_names: BTreeSet<String>,
    /// Names declared with `type Name ...` or `export type Name ...` at top level.
    type_aliases: BTreeSet<String>,
    /// Those of `type_aliases` that require no type arguments (`type Name = ...`).
    bare_type_aliases: BTreeSet<String>,
    /// Declared `(field, type)` pairs when `kind == FileKind::Struct`.
    struct_fields: Vec<(String, Option<String>)>,
    /// Declared member names when `kind == FileKind::Interface`.
    interface_members: BTreeSet<String>,
    words: HashSet<&'a str>,
    lines: Vec<LineState>,
    /// Lines that are not blank.
    significant: usize,
    /// The header says the same thing twice (two sides, one class
    /// annotation twice): the compiler rejects the file whatever follows.
    contradiction: bool,
}

impl Summary<'_> {
    fn name(&self) -> &str {
        self.declared.as_deref().unwrap_or(self.stem)
    }

    /// Fields, methods, signals, owned fields and what they forward, and the
    /// change signal of each reactive field.
    fn own_members(&self) -> BTreeSet<String> {
        let mut names = BTreeSet::new();
        if self.annotations.iter().any(|name| name == "bind") {
            names.insert("target".to_owned());
        }
        for field in &self.schema.fields {
            names.insert(field.name.clone());
            if field.reactive {
                names.insert(format!("{}Changed", field.name));
            }
        }
        names.extend(self.schema.methods.iter().map(|method| method.name.clone()));
        names.extend(self.schema.signals.iter().map(|signal| signal.name.clone()));
        names.extend(self.interface_members.iter().cloned());
        for owned in &self.owned {
            names.insert(owned.field.clone());
            names.extend(owned.delegates.iter().cloned());
        }
        names
    }

    /// Whether this file genuinely references `target` as an unshadowed class,
    /// type, or header target (matching `project_loader` `MINT0601` rules while
    /// ignoring comments, strings, local variables, parameters, fields, and
    /// table/member property names).
    fn actually_references(&self, target: &str) -> bool {
        if !self.words.contains(target) {
            return false;
        }
        let dummy = std::path::Path::new("");
        let type_mentions = |ty: &str| -> bool {
            let chunk = format!("type __MintRef = {ty}");
            crate::body::type_references(&chunk)
                .is_some_and(|refs| refs.iter().any(|r| r.name == target))
                || crate::body::typeof_value_references(&chunk, &[])
                    .is_ok_and(|refs| refs.iter().any(|r| r.0 == target))
        };
        let expr_mentions = |expr: &str, shadowed: &BTreeSet<String>| -> bool {
            if shadowed.contains(target) {
                return false;
            }
            let lowered = crate::body::prepass::transform(dummy, expr, expr, 0)
                .map(|p| p.text)
                .unwrap_or_else(|_| expr.to_owned());
            crate::body::free_references(&format!("\nreturn {lowered}"), &[], 1)
                .is_ok_and(|refs| refs.iter().any(|r| r.name == target))
                || (!self.type_aliases.contains(target)
                    && crate::body::type_references(&format!("local __x = {lowered}"))
                        .is_some_and(|refs| refs.iter().any(|r| r.name == target)))
        };
        match self.kind {
            FileKind::Enum => false,
            FileKind::Struct => match crate::data_file::parse(dummy, self.raw_text) {
                Ok(data) => {
                    if data.name == target {
                        return false;
                    }
                    let shadowed: BTreeSet<String> =
                        data.members.iter().map(|m| m.name.clone()).collect();
                    data.members.iter().any(|member| {
                        member.type_name.as_deref().is_some_and(type_mentions)
                            || member
                                .default
                                .as_deref()
                                .is_some_and(|def| expr_mentions(def, &shadowed))
                    })
                }
                Err(_) => true,
            },
            FileKind::Interface => match crate::interface_file::parse(dummy, self.raw_text) {
                Ok(iface) => {
                    iface.name != target
                        && iface.members.iter().any(|m| {
                            m.returns.as_deref().is_some_and(type_mentions)
                                || m.params
                                    .iter()
                                    .any(|p| p.type_name.as_deref().is_some_and(type_mentions))
                        })
                }
                Err(_) => true,
            },
            FileKind::Class | FileKind::System | FileKind::Component => {
                let Ok(class) = crate::skeleton::parse_class(dummy, self.raw_text, Some(self.side))
                else {
                    return true;
                };
                let schema = &class.header.schema;
                if schema.parent == target
                    || schema.components.iter().any(|c| c.target == target)
                    || schema.implements.iter().any(|i| i.name == target)
                    || schema
                        .annotation_args
                        .get("bind")
                        .is_some_and(|bound| bound == target)
                {
                    return true;
                }
                if !self.type_aliases.contains(target) {
                    let in_schema_types = schema
                        .fields
                        .iter()
                        .any(|f| f.type_name.as_deref().is_some_and(type_mentions))
                        || schema.methods.iter().any(|m| {
                            m.returns.as_deref().is_some_and(type_mentions)
                                || m.params
                                    .iter()
                                    .any(|p| p.type_name.as_deref().is_some_and(type_mentions))
                        })
                        || schema.signals.iter().any(|s| {
                            s.params
                                .iter()
                                .any(|p| p.type_name.as_deref().is_some_and(type_mentions))
                        })
                        || schema.ons.iter().any(|h| {
                            h.params
                                .iter()
                                .any(|p| p.type_name.as_deref().is_some_and(type_mentions))
                        })
                        || schema.requirements.iter().any(|r| {
                            r.type_name.as_deref().is_some_and(type_mentions)
                                || r.returns.as_deref().is_some_and(type_mentions)
                                || r.params
                                    .iter()
                                    .any(|p| p.type_name.as_deref().is_some_and(type_mentions))
                        });
                    if in_schema_types {
                        return true;
                    }
                }
                let own = self.own_members();
                for decl in &class.fields {
                    if let Some(init) = decl.initializer.as_deref()
                        && expr_mentions(init, &own)
                    {
                        return true;
                    }
                }
                for method in &schema.methods {
                    for param in &method.params {
                        if let Some(def) = param.default.as_deref()
                            && expr_mentions(def, &own)
                        {
                            return true;
                        }
                    }
                }
                for range in &class.passthrough {
                    if let Some(decl) = self.raw_text.get(range.clone()) {
                        if !self.type_aliases.contains(target)
                            && crate::body::type_references(decl)
                                .is_some_and(|refs| refs.iter().any(|r| r.name == target))
                        {
                            return true;
                        }
                        let locals =
                            crate::codegen::file_locals_before(&class, self.raw_text, range.start);
                        if !own.contains(target)
                            && !locals.iter().any(|l| l == target)
                            && crate::body::free_references(&format!("\n{decl}"), &[], 1)
                                .is_ok_and(|refs| refs.iter().any(|r| r.name == target))
                        {
                            return true;
                        }
                    }
                }
                for func in &class.functions {
                    let Some(body) = self.raw_text.get(func.body.clone()) else {
                        continue;
                    };
                    let lowered = crate::body::prepass::transform(
                        dummy,
                        body,
                        self.raw_text,
                        func.body.start,
                    )
                    .map(|p| p.text)
                    .unwrap_or_else(|_| body.to_owned());
                    if !self.type_aliases.contains(target)
                        && crate::body::type_references(&lowered)
                            .is_some_and(|refs| refs.iter().any(|r| r.name == target))
                    {
                        return true;
                    }
                    let locals =
                        crate::codegen::file_locals_before(&class, self.raw_text, func.body.start);
                    if !own.contains(target) && !locals.iter().any(|l| l == target) {
                        let params: Vec<_> = func
                            .params
                            .iter()
                            .map(|p| crate::body::ParamSpec {
                                name: p.name.clone(),
                                source_location: None,
                            })
                            .collect();
                        if crate::body::free_references(&format!("\n{lowered}"), &params, func.line)
                            .is_ok_and(|refs| refs.iter().any(|r| r.name == target))
                        {
                            return true;
                        }
                    }
                }
                false
            }
        }
    }
}

/// The line without its comment. Like the lenient index, a `--` inside a
/// string ends the line here too; the cost is a context that is not found.
fn code(raw: &str) -> &str {
    match raw.find("--") {
        Some(at) => &raw[..at],
        None => raw,
    }
    .trim()
}

fn long_bracket_eqs(bytes: &[u8], start: usize) -> Option<usize> {
    if bytes.get(start) != Some(&b'[') {
        return None;
    }
    let mut at = start + 1;
    while bytes.get(at) == Some(&b'=') {
        at += 1;
    }
    (bytes.get(at) == Some(&b'[')).then_some(at - start - 1)
}

fn skip_long_bracket(bytes: &[u8], start: usize, eqs: usize) -> usize {
    let mut at = start + 2 + eqs;
    while at < bytes.len() {
        if bytes[at] == b']' {
            let mut cursor = at + 1;
            let mut matched = 0usize;
            while matched < eqs && bytes.get(cursor) == Some(&b'=') {
                cursor += 1;
                matched += 1;
            }
            if matched == eqs && bytes.get(cursor) == Some(&b']') {
                return cursor + 1;
            }
        }
        at += 1;
    }
    bytes.len()
}

/// Identifier words outside comments and string literals (still scanning `{...}`
/// interpolations inside backtick strings).
fn words(text: &str) -> HashSet<&str> {
    let mut found = HashSet::new();
    let bytes = text.as_bytes();
    let mut i = 0usize;
    let mut interp_stack: Vec<usize> = Vec::new();
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'-' && bytes.get(i + 1) == Some(&b'-') {
            if let Some(eqs) = long_bracket_eqs(bytes, i + 2) {
                i = skip_long_bracket(bytes, i + 2, eqs);
            } else {
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
            }
            continue;
        }
        if b == b'"' || b == b'\'' {
            let quote = b;
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' {
                    i = (i + 2).min(bytes.len());
                    continue;
                }
                if bytes[i] == quote {
                    i += 1;
                    break;
                }
                i += 1;
            }
            continue;
        }
        if b == b'`' {
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' {
                    i = (i + 2).min(bytes.len());
                    continue;
                }
                if bytes[i] == b'`' {
                    i += 1;
                    break;
                }
                if bytes[i] == b'{' {
                    interp_stack.push(1);
                    i += 1;
                    break;
                }
                i += 1;
            }
            continue;
        }
        if let Some(depth) = interp_stack.last_mut() {
            if b == b'{' {
                *depth += 1;
                i += 1;
                continue;
            }
            if b == b'}' {
                *depth -= 1;
                i += 1;
                if *depth == 0 {
                    interp_stack.pop();
                    // Resume backtick string until closing `` ` `` or next `{`.
                    while i < bytes.len() {
                        if bytes[i] == b'\\' {
                            i = (i + 2).min(bytes.len());
                            continue;
                        }
                        if bytes[i] == b'`' {
                            i += 1;
                            break;
                        }
                        if bytes[i] == b'{' {
                            interp_stack.push(1);
                            i += 1;
                            break;
                        }
                        i += 1;
                    }
                }
                continue;
            }
        }
        if let Some(eqs) = long_bracket_eqs(bytes, i) {
            i = skip_long_bracket(bytes, i, eqs);
            continue;
        }
        if b.is_ascii_alphabetic() || b == b'_' {
            let from = i;
            i += 1;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            found.insert(&text[from..i]);
            continue;
        }
        // Skip non-identifier UTF-8 scalar cleanly.
        let step = text[i..].chars().next().map_or(1, char::len_utf8);
        i += step;
    }
    found
}

/// One `service` or `package` line's names, as far as they are written:
/// `A, B, C`, or a block opener with the first names on it (`{ A, B` or
/// `{ A, B }`). Anything else is not a name list this module can read.
fn block_value_names(value: &str) -> Vec<String> {
    let mut text = value.trim();
    text = text.strip_prefix('{').map(str::trim).unwrap_or(text);
    text = text.strip_suffix('}').map(str::trim).unwrap_or(text);
    name_list(text)
        .into_iter()
        .filter(|name| valid_identifier(name))
        .collect()
}

/// Names of a comma-separated list after a keyword.
fn name_list(rest: &str) -> Vec<String> {
    rest.split(',')
        .map(|name| name.trim().trim_matches(['"', '\'']).to_owned())
        .filter(|name| !name.is_empty())
        .collect()
}

/// `(`, `{`, `[` opened minus closed, outside strings.
fn bracket_delta(line: &str) -> i32 {
    let mut delta = 0;
    let mut quote = None;
    let mut chars = line.chars();
    while let Some(ch) = chars.next() {
        match quote {
            Some(_) if ch == '\\' => {
                chars.next();
            }
            Some(open) if ch == open => quote = None,
            Some(_) => {}
            None => match ch {
                '"' | '\'' | '`' => quote = Some(ch),
                '(' | '{' | '[' => delta += 1,
                ')' | '}' | ']' => delta -= 1,
                _ => {}
            },
        }
    }
    delta
}

/// `(` opened minus `)` closed, outside strings.
fn paren_delta(line: &str) -> i32 {
    let mut delta = 0;
    let mut quote = None;
    let mut chars = line.chars();
    while let Some(ch) = chars.next() {
        match quote {
            Some(_) if ch == '\\' => {
                chars.next();
            }
            Some(open) if ch == open => quote = None,
            Some(_) => {}
            None => match ch {
                '"' | '\'' | '`' => quote = Some(ch),
                '(' => delta += 1,
                ')' => delta -= 1,
                _ => {}
            },
        }
    }
    delta
}

/// `has field := Class.new(...) delegates A, B`, as far as it is written.
fn owned(rest: &str) -> Option<Owned> {
    let rest = rest.strip_prefix("has")?;
    if !rest.starts_with([' ', '\t']) {
        return None;
    }
    let (field, value) = rest.split_once(":=")?;
    let field = field.trim();
    if !valid_identifier(field) {
        return None;
    }
    let value = value.trim();
    let class: String = value
        .chars()
        .take_while(|ch| ch.is_alphanumeric() || *ch == '_')
        .collect();
    let class = if value[class.len()..].starts_with(".new(") {
        class
    } else {
        String::new()
    };
    let delegates = match value.rfind(" delegates") {
        Some(at) => name_list(&value[at + " delegates".len()..]),
        None => vec![],
    };
    Some(Owned {
        field: field.to_owned(),
        class,
        delegates,
    })
}

fn summarise<'a>(
    text: &'a str,
    stem: &'a str,
    default_side: Option<Side>,
    plugins: &PluginSet,
) -> Summary<'a> {
    let mut summary = Summary {
        stem,
        raw_text: text,
        declared: None,
        kind: FileKind::Class,
        side: default_side.unwrap_or(Side::Shared),
        explicit_side: false,
        parent: String::new(),
        keys: BTreeSet::new(),
        uses: vec![],
        annotations: vec![],
        member_annotations: BTreeSet::new(),
        replicated_fields: vec![],
        owned: vec![],
        requires: vec![],
        required_funcs: vec![],
        schema: salvage::parse_schema(
            text,
            &format!("{stem}.mint"),
            default_side.unwrap_or(Side::Shared),
        ),
        service_names: BTreeSet::new(),
        package_names: BTreeSet::new(),
        type_aliases: BTreeSet::new(),
        bare_type_aliases: BTreeSet::new(),
        struct_fields: vec![],
        interface_members: BTreeSet::new(),
        words: words(text),
        lines: vec![],
        significant: 0,
        contradiction: false,
    };
    let mut depth = 0i32;
    let mut headers_open = true;
    // Inside a `service { ... }` or `package { ... }` block, every line
    // belongs to the header until the closing brace, including blanks and
    // comments. The value is the keyword of the block, so the lines in it
    // can be recognised when the cursor is on one.
    let mut header_block: Option<&'static str> = None;
    let mut pending: Vec<String> = vec![];
    let mut pending_remote_to = false;
    let mut brackets = 0i32;
    let mut top_brackets = 0i32;
    let mut sig_parens = 0i32;
    let mut prev_continues = false;
    let mut previous = String::new();
    // `enum`, `struct` and `interface` files have no class members; track
    // whether we are still inside the top-level declaration block.
    let mut special = false;
    let mut special_depth = 0i32;
    for raw in text.split('\n') {
        let line = code(raw);
        summary.lines.push(LineState {
            depth,
            headers_open,
            pending: pending.clone(),
            pending_remote_to,
            brackets,
            top_brackets,
            sig_open: sig_parens > 0,
            prev_continues,
            special_inside: special && special_depth == 1,
            previous: previous.clone(),
            class: LineClass::Blank,
            header_block,
            late_header: false,
        });
        if line.is_empty() {
            continue;
        }
        let line_prev_continues = prev_continues && !starts_new_member_decl(line);
        prev_continues = salvage::line_continues_expr(line);
        summary.significant += 1;
        previous = line.to_owned();
        let index = summary.lines.len() - 1;
        if let Some(kind) = header_block {
            summary.lines[index].class = LineClass::Header;
            summary.lines[index].header_block = Some(kind);
            pending.clear();
            pending_remote_to = false;
            for word in line.split(',') {
                let name = word.trim().trim_matches(['{', '}']).trim();
                if valid_identifier(name) {
                    if kind == "service" {
                        summary.service_names.insert(name.to_owned());
                    } else {
                        summary.package_names.insert(name.to_owned());
                    }
                }
            }
            if line.contains('}') {
                header_block = None;
            }
            continue;
        }
        if sig_parens > 0 {
            summary.lines[index].class = LineClass::Member;
            sig_parens += paren_delta(line);
            top_brackets = (top_brackets + bracket_delta(line)).max(0);
            if sig_parens <= 0 {
                sig_parens = 0;
                top_brackets = 0;
                let extra = salvage::block_delta_after(line, false)
                    - i32::from(salvage::opens_member(line));
                depth = (1 + extra).max(0);
                brackets = if depth == 0 {
                    0
                } else {
                    bracket_delta(line).max(0)
                };
            }
            pending.clear();
            pending_remote_to = false;
            continue;
        }
        if special || depth > 0 {
            if special && special_depth == 1 && line != "end" {
                if summary.kind == FileKind::Struct {
                    if let Some((fname, ftail)) = line.split_once(':') {
                        let fname = fname.trim();
                        if valid_identifier(fname) {
                            let ftype = ftail.split_once('=').map_or(ftail, |(ty, _)| ty).trim();
                            summary.struct_fields.push((
                                fname.to_owned(),
                                (!ftype.is_empty()).then(|| ftype.to_owned()),
                            ));
                        }
                    } else if valid_identifier(line) {
                        summary.struct_fields.push((line.to_owned(), None));
                    }
                } else if summary.kind == FileKind::Interface
                    && let Some(after_kw) = line
                        .strip_prefix("func")
                        .or_else(|| line.strip_prefix("signal"))
                        .filter(|rest| rest.starts_with([' ', '\t']))
                {
                    let mname: String = after_kw
                        .trim_start()
                        .chars()
                        .take_while(|ch| ch.is_alphanumeric() || *ch == '_')
                        .collect();
                    if valid_identifier(&mname) {
                        summary.interface_members.insert(mname);
                    }
                }
            }
            summary.lines[index].class = LineClass::Body;
            if special {
                if line == "end" {
                    special_depth = (special_depth - 1).max(0);
                }
                top_brackets = (top_brackets + bracket_delta(line)).max(0);
            } else {
                depth = (depth + salvage::block_delta_after(line, line_prev_continues)).max(0);
                brackets = if depth == 0 {
                    0
                } else {
                    (brackets + bracket_delta(line)).max(0)
                };
            }
            pending.clear();
            pending_remote_to = false;
            continue;
        }
        let (rest, annotations) = salvage::strip_annotations(line);
        if headers_open {
            if let Some(first) = annotations.first() {
                // parser.rs: a class annotation, or one that may stand in
                // the header when no declaration follows on its line.
                let side = matches!(first.as_str(), "server" | "client");
                let claims = side
                    || plugins.annotation(first).is_some_and(|annotation| {
                        annotation.target == "class" || (annotation.class_header && rest.is_empty())
                    });
                if claims {
                    summary.lines[index].class = LineClass::Header;
                    if side {
                        summary.contradiction |= summary.explicit_side;
                        summary.side = if first == "server" {
                            Side::Server
                        } else {
                            Side::Client
                        };
                        summary.explicit_side = true;
                    } else {
                        summary.contradiction |= summary.annotations.contains(first);
                        summary.annotations.push(first.clone());
                    }
                    continue;
                }
                headers_open = false;
            } else {
                let mut parts = line.splitn(2, [' ', '\t']);
                let first = parts.next().unwrap_or("");
                let value = parts.next().unwrap_or("").trim();
                let second = value.split([' ', '\t', ',']).next().unwrap_or("");
                if matches!(first, "enum" | "struct" | "interface")
                    && summary.keys.is_empty()
                    && !summary.explicit_side
                {
                    summary.kind = match first {
                        "enum" => FileKind::Enum,
                        "struct" => FileKind::Struct,
                        _ => FileKind::Interface,
                    };
                    if valid_identifier(second) {
                        summary.declared = Some(second.to_owned());
                    }
                    summary.lines[index].class = LineClass::Body;
                    special = true;
                    special_depth = if line.ends_with(" end") || line == "end" {
                        0
                    } else {
                        1
                    };
                    headers_open = false;
                    continue;
                }
                let key: Option<&'static str> = match first {
                    "extends" | "use"
                        if value.is_empty()
                            || valid_identifier(second)
                            || value.starts_with(['"', '\'']) =>
                    {
                        Some(if first == "extends" { "extends" } else { "use" })
                    }
                    "className" | "name" if value.is_empty() || valid_identifier(second) => {
                        Some("className")
                    }
                    "tags" if value.is_empty() || valid_identifier(second) => Some("tags"),
                    "service"
                        if value.is_empty()
                            || valid_identifier(second)
                            || value.starts_with('{') =>
                    {
                        Some("service")
                    }
                    "package"
                        if value.is_empty()
                            || valid_identifier(second)
                            || value.starts_with('{') =>
                    {
                        Some("package")
                    }
                    "implements" if value.is_empty() || valid_identifier(second) => {
                        Some("implements")
                    }
                    "pooled" if value.is_empty() || second.parse::<usize>().is_ok() => {
                        Some("pooled")
                    }
                    "dynamic" if second == "tags" => Some("dynamic tags"),
                    "tracked" if second == "tags" => Some("tracked tags"),
                    _ => None,
                };
                if let Some(key) = key {
                    summary.lines[index].class = LineClass::Header;
                    summary.keys.insert(key);
                    match key {
                        "extends" => summary.parent = second.trim_matches(['"', '\'']).to_owned(),
                        "className" if valid_identifier(second) => {
                            summary.declared = Some(second.to_owned())
                        }
                        "use" => summary.uses = name_list(value),
                        _ => {}
                    }
                    if key == "service" || key == "package" {
                        for name in block_value_names(value) {
                            if key == "service" {
                                summary.service_names.insert(name);
                            } else {
                                summary.package_names.insert(name);
                            }
                        }
                        if value.contains('{') && !value.contains('}') {
                            header_block = Some(key);
                            // The opening line is a name position too.
                            summary.lines[index].header_block = Some(key);
                        }
                    }
                    continue;
                }
                headers_open = false;
            }
        }
        summary.lines[index].class = LineClass::Member;
        if annotations.is_empty() && top_brackets == 0 && !line_prev_continues {
            let mut parts = line.split([' ', '\t']).filter(|part| !part.is_empty());
            let (first, second) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
            let looks_like_expr = second.starts_with(['=', ':', '.', '(']);
            summary.lines[index].late_header = !looks_like_expr
                && (matches!(
                    first,
                    "extends"
                        | "use"
                        | "className"
                        | "name"
                        | "tags"
                        | "service"
                        | "package"
                        | "implements"
                        | "pooled"
                ) || (matches!(first, "dynamic" | "tracked") && second == "tags"));
        }
        if !annotations.is_empty() && rest.is_empty() {
            summary
                .member_annotations
                .extend(annotations.iter().cloned());
            pending.extend(annotations);
            pending_remote_to |= line.contains("@remote(");
            continue;
        }
        pending_remote_to = false;
        let mut all = std::mem::take(&mut pending);
        all.extend(annotations);
        if all.iter().any(|name| name == "replicated")
            && let Some(at) = rest.find("var ")
        {
            let name: String = rest[at + 4..]
                .trim_start()
                .chars()
                .take_while(|ch| ch.is_alphanumeric() || *ch == '_')
                .collect();
            summary.replicated_fields.push(name);
        }
        summary.member_annotations.extend(all);
        if let Some(owned) = owned(rest) {
            summary.owned.push(owned);
        }
        if let Some(requirement) = rest.strip_prefix("requires ") {
            let mut parts = requirement.split_whitespace();
            let keyword = parts.next();
            if matches!(keyword, Some("var" | "func")) {
                let name: String = parts
                    .next()
                    .unwrap_or("")
                    .chars()
                    .take_while(|ch| ch.is_alphanumeric() || *ch == '_')
                    .collect();
                if keyword == Some("func") {
                    summary.required_funcs.push(name.clone());
                }
                summary.requires.push(name);
            }
        }
        let type_decl = rest
            .strip_prefix("export")
            .filter(|after| after.starts_with([' ', '\t']))
            .map_or(rest, str::trim_start)
            .strip_prefix("type")
            .filter(|after| after.starts_with([' ', '\t']))
            .map(str::trim_start);
        if let Some(after_type) = type_decl {
            let alias_name: String = after_type
                .chars()
                .take_while(|ch| ch.is_alphanumeric() || *ch == '_')
                .collect();
            if valid_identifier(&alias_name) {
                let rem = after_type[alias_name.len()..].trim_start();
                let bare = if rem.starts_with('=') {
                    true
                } else if let Some(inner) = rem
                    .strip_prefix('<')
                    .and_then(|s| s.split_once('>').map(|(params, _)| params))
                {
                    inner.split(',').all(|param| param.contains('='))
                } else {
                    false
                };
                summary.type_aliases.insert(alias_name.clone());
                if bare {
                    summary.bare_type_aliases.insert(alias_name);
                }
            }
        }
        let opens_sig = salvage::opens_member(line);
        let p_delta = paren_delta(line);
        if opens_sig && p_delta > 0 {
            sig_parens = p_delta;
            top_brackets = (top_brackets + bracket_delta(line)).max(0);
        } else {
            depth = (depth + salvage::block_delta_after(line, line_prev_continues)).max(0);
            if depth == 0 {
                top_brackets = (top_brackets + bracket_delta(line)).max(0);
                brackets = 0;
            } else {
                top_brackets = 0;
                brackets = bracket_delta(line).max(0);
            }
        }
    }
    summary.kind = match (summary.kind, summary.parent.as_str()) {
        (FileKind::Class, "System") => FileKind::System,
        (FileKind::Class, "Component") => FileKind::Component,
        (kind, _) => kind,
    };
    summary
}

const LUAU_BUILTIN_TYPES: [&str; 10] = [
    "boolean", "number", "string", "any", "buffer", "never", "nil", "thread", "unknown", "vector",
];
const WIRE_BUILTIN_TYPES: [&str; 3] = ["boolean", "number", "string"];
const WIRE_ROBLOX_TYPES: [&str; 4] = ["Vector2", "Vector3", "CFrame", "Color3"];

/// Roblox Instance classes and DataTypes verified as bare types in both the
/// repo's API dump and `@roblox` Luau definitions (`data/roblox-types.json`).
fn roblox_types() -> &'static [String] {
    static ROBLOX_TYPES: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    ROBLOX_TYPES.get_or_init(|| {
        let data: serde_json::Value =
            serde_json::from_str(include_str!("../../../data/roblox-types.json"))
                .unwrap_or(serde_json::Value::Null);
        data["types"]
            .as_array()
            .map(|list| {
                list.iter()
                    .filter_map(|entry| entry.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default()
    })
}

/// Creatable Roblox Instance classes (`data/instance-classes.json`), for `Instance.new("...")`.
fn instance_classes() -> &'static [String] {
    static INSTANCE_CLASSES: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    INSTANCE_CLASSES.get_or_init(|| {
        let data: serde_json::Value =
            serde_json::from_str(include_str!("../../../data/instance-classes.json"))
                .unwrap_or(serde_json::Value::Null);
        data["classes"]
            .as_array()
            .map(|list| {
                list.iter()
                    .filter_map(|entry| entry.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default()
    })
}

/// If `prefix` ends inside the first string argument of `Instance.new("..."` or `Instance.new('...'`,
/// returns `(start_col, end_col)` (1-based character columns) of the text inside the quotes.
fn instance_new_string_span(chars: &[char], cursor: usize) -> Option<(usize, usize)> {
    let mut quote = None;
    let mut quote_idx = 0usize;
    let mut i = 0usize;
    while i < cursor {
        let ch = chars[i];
        match quote {
            Some(_) if ch == '\\' => {
                i = (i + 2).min(cursor);
                continue;
            }
            Some(q) if ch == q => quote = None,
            Some(_) => {}
            None if matches!(ch, '"' | '\'') => {
                quote = Some(ch);
                quote_idx = i;
            }
            None => {}
        }
        i += 1;
    }
    let open_q = quote?;
    let before_quote: String = chars[..quote_idx].iter().collect();
    let trimmed = before_quote.trim_end();
    let head = trimmed.strip_suffix("Instance.new(")?;
    if head
        .chars()
        .next_back()
        .is_some_and(|ch| ch.is_alphanumeric() || ch == '_' || ch == '.' || ch == ':')
    {
        return None;
    }
    let mut end_idx = cursor;
    while end_idx < chars.len() && chars[end_idx] != open_q && chars[end_idx] != '\n' {
        if chars[end_idx] == '\\' {
            end_idx = (end_idx + 2).min(chars.len());
        } else {
            end_idx += 1;
        }
    }
    Some((quote_idx + 2, end_idx + 1))
}

/// Top-level `local` and `const` variable/function names declared on lines `0..limit`.
fn file_locals_above(
    lines: &[&str],
    states: &[LineState],
    limit: usize,
) -> Vec<(String, &'static str)> {
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    for idx in 0..limit.min(lines.len()).min(states.len()) {
        if states[idx].depth != 0 || states[idx].sig_open {
            continue;
        }
        let trimmed = code(lines[idx]).trim_start();
        for (kw, tag) in [("const", "const"), ("local", "local")] {
            let Some(rest) = trimmed
                .strip_prefix(kw)
                .filter(|s| s.starts_with([' ', '\t']))
                .map(str::trim_start)
            else {
                continue;
            };
            if let Some(after_fn) = rest
                .strip_prefix("function")
                .filter(|s| s.starts_with([' ', '\t']))
                .map(str::trim_start)
            {
                let fn_name: String = after_fn
                    .chars()
                    .take_while(|ch| ch.is_alphanumeric() || *ch == '_')
                    .collect();
                if valid_identifier(&fn_name) && seen.insert(fn_name.clone()) {
                    out.push((fn_name, "local function"));
                }
                continue;
            }
            let lhs = rest
                .split_once('=')
                .map_or(rest, |(before_eq, _)| before_eq);
            for part in lhs.split(',') {
                let name = part.split(':').next().unwrap_or("").trim();
                if valid_identifier(name) && seen.insert(name.to_owned()) {
                    out.push((name.to_owned(), tag));
                }
            }
        }
    }
    out
}

/// Variants declared in an `enum Name ... end` file, in declaration order.
fn enum_variants_of(raw_text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut inside = false;
    for raw in raw_text.lines() {
        let line = code(raw).trim();
        if line.is_empty() {
            continue;
        }
        if !inside {
            if line.starts_with("enum ") {
                inside = true;
            }
            continue;
        }
        if line == "end" {
            break;
        }
        if valid_identifier(line) && !out.iter().any(|v| v == line) {
            out.push(line.to_owned());
        }
    }
    out
}

struct Event {
    name: String,
    phase: bool,
    server: bool,
    client: bool,
    params: Vec<(String, String)>,
}

fn events() -> &'static [Event] {
    static EVENTS: std::sync::OnceLock<Vec<Event>> = std::sync::OnceLock::new();
    EVENTS.get_or_init(|| {
        let data: serde_json::Value =
            serde_json::from_str(include_str!("../../../data/events.json"))
                .unwrap_or(serde_json::Value::Null);
        data["events"]
            .as_array()
            .map(|events| {
                events
                    .iter()
                    .filter_map(|event| {
                        let sides: Vec<&str> = event["sides"]
                            .as_array()?
                            .iter()
                            .filter_map(|side| side.as_str())
                            .collect();
                        Some(Event {
                            name: event["name"].as_str()?.to_owned(),
                            phase: event["kind"] == "phase",
                            server: sides.contains(&"server"),
                            client: sides.contains(&"client"),
                            params: event["params"]
                                .as_array()?
                                .iter()
                                .filter_map(|param| {
                                    Some((
                                        param["name"].as_str()?.to_owned(),
                                        param["type"].as_str()?.to_owned(),
                                    ))
                                })
                                .collect(),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default()
    })
}

/// Roblox services with the sides they exist on (`data/sides.json`, the
/// list the compiler checks `service` lines against).
fn services() -> &'static [(String, bool, bool)] {
    static SERVICES: std::sync::OnceLock<Vec<(String, bool, bool)>> = std::sync::OnceLock::new();
    SERVICES.get_or_init(|| {
        let data: serde_json::Value =
            serde_json::from_str(include_str!("../../../data/sides.json"))
                .unwrap_or(serde_json::Value::Null);
        data["services"]
            .as_object()
            .map(|services| {
                services
                    .iter()
                    .map(|(name, entry)| {
                        let on = |side: &str| {
                            entry["sides"]
                                .as_array()
                                .is_some_and(|sides| sides.iter().any(|found| found == side))
                        };
                        (name.clone(), on("server"), on("client"))
                    })
                    .collect()
            })
            .unwrap_or_default()
    })
}

/// Something that exists on `server` and `client` can be used by a class
/// of this side. A shared class runs on both.
fn on_side(side: Side, server: bool, client: bool) -> bool {
    match side {
        Side::Server => server,
        Side::Client => client,
        Side::Shared => server && client,
    }
}

fn parameters(params: &[Parameter]) -> String {
    params
        .iter()
        .map(|param| match &param.type_name {
            Some(type_name) => format!("{}: {type_name}", param.name),
            None => param.name.clone(),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn item(label: &str, kind: ItemKind, detail: impl Into<String>) -> Item {
    Item {
        label: label.to_owned(),
        insert: label.to_owned(),
        kind,
        detail: detail.into(),
    }
}

/// The file being edited among the others.
struct World<'a> {
    me: Summary<'a>,
    others: Vec<Summary<'a>>,
    plugins: &'a PluginSet,
    /// The aliases of mint-packages.json, or an empty list without one.
    packages: &'a [PackageAlias],
}

impl World<'_> {
    fn named(&self, name: &str) -> Option<&Summary<'_>> {
        self.others
            .iter()
            .find(|other| other.declared.as_deref() == Some(name))
    }

    /// Another file references this class by its declared name.
    fn referenced_elsewhere(&self) -> bool {
        let Some(mine) = self.me.declared.as_deref() else {
            return false;
        };
        self.others
            .iter()
            .any(|other| other.actually_references(mine))
    }

    fn has_child(&self) -> bool {
        let Some(mine) = self.me.declared.as_deref() else {
            return false;
        };
        self.others
            .iter()
            .any(|other| !other.parent.is_empty() && other.parent == mine)
    }

    /// A chain of real references leads from `start` back to the file being
    /// edited: referring to `start` from here would close a cycle (MINT0601).
    fn leads_back(&self, start: &Summary<'_>) -> bool {
        let Some(mine) = self.me.declared.as_deref() else {
            return false;
        };
        let mut seen = vec![false; self.others.len()];
        let mut queue: Vec<&Summary<'_>> = vec![start];
        while let Some(current) = queue.pop() {
            if current.actually_references(mine) {
                return true;
            }
            for (index, other) in self.others.iter().enumerate() {
                if !seen[index]
                    && !std::ptr::eq(other, current)
                    && other
                        .declared
                        .as_deref()
                        .is_some_and(|name| current.actually_references(name))
                {
                    seen[index] = true;
                    queue.push(other);
                }
            }
        }
        false
    }

    /// A class on `side` may refer to one on `target`.
    fn visible(&self, target: Side) -> bool {
        target == Side::Shared || target == self.me.side
    }

    /// Members of a class with those of its parents and of the components it
    /// uses.
    fn members_of(&self, summary: &Summary<'_>) -> BTreeSet<String> {
        let mut names = summary.own_members();
        let mut parent = summary.parent.as_str();
        for _ in 0..8 {
            let Some(found) = self.named(parent) else {
                break;
            };
            names.extend(found.own_members());
            parent = found.parent.as_str();
        }
        for used in &summary.uses {
            if let Some(component) = self.named(used) {
                names.extend(component.own_members());
                for inner in &component.uses {
                    if let Some(component) = self.named(inner) {
                        names.extend(component.own_members());
                    }
                }
            }
        }
        names
    }

    fn plugin(&self, annotation: &str) -> bool {
        self.plugins.annotation(annotation).is_some()
    }

    /// Roblox services this class may declare: those of its side.
    fn fitting_services(&self) -> Vec<&'static str> {
        services()
            .iter()
            .filter(|(_, server, client)| on_side(self.me.side, *server, *client))
            .map(|(name, _, _)| name.as_str())
            .collect()
    }

    /// Aliases of mint-packages.json this class may declare: every one on
    /// a server class, the shared ones otherwise (MINT1606). The engine
    /// never reads the file; the caller passed the aliases in.
    fn fitting_packages(&self) -> Vec<&PackageAlias> {
        self.packages
            .iter()
            .filter(|alias| !alias.server || self.me.side == Side::Server)
            .collect()
    }

    /// The service or package names this class may still declare, given the
    /// names already on the line (`known`): those that fit the side and the
    /// class has not declared elsewhere in the file. `None` when one of the
    /// names on the line does not fit at all.
    fn name_items(&self, kind: &str, known: &[String]) -> Option<Vec<Item>> {
        if kind == "service" {
            let fitting = self.fitting_services();
            return known
                .iter()
                .all(|name| fitting.contains(&name.as_str()))
                .then(|| {
                    fitting
                        .into_iter()
                        .filter(|name| {
                            !known.iter().any(|listed| listed == name)
                                && !self.me.service_names.contains(*name)
                        })
                        .map(|name| item(name, ItemKind::Service, "Roblox service"))
                        .collect()
                });
        }
        let fitting = self.fitting_packages();
        known
            .iter()
            .all(|name| fitting.iter().any(|alias| alias.alias == *name))
            .then(|| {
                fitting
                    .into_iter()
                    .filter(|alias| {
                        !known.contains(&alias.alias)
                            && !self.me.package_names.contains(&alias.alias)
                    })
                    .map(|alias| {
                        item(
                            &alias.alias,
                            ItemKind::Package,
                            format!(
                                "package ({})",
                                if alias.server { "server" } else { "shared" }
                            ),
                        )
                    })
                    .collect()
            })
    }

    // --- targets -----------------------------------------------------------

    fn extends_targets(&self) -> Vec<Item> {
        let me = &self.me;
        let mut items = vec![];
        if me.kind != FileKind::Class
            || me.keys.contains("extends")
            || self.has_child()
            || me.annotations.iter().any(|name| name == "bind")
        {
            return items;
        }
        let mine = me.own_members();
        if me.annotations.is_empty() && !me.keys.contains("pooled") {
            for other in &self.others {
                let Some(name) = other.declared.as_deref() else {
                    continue;
                };
                if other.kind == FileKind::Class
                    && other.parent.is_empty()
                    && other.annotations.is_empty()
                    && !other.keys.contains("pooled")
                    && self.visible(other.side)
                    && !self.leads_back(other)
                    && !me.owned.iter().any(|owned| owned.class == name)
                    && self.members_of(other).is_disjoint(&mine)
                {
                    items.push(item(
                        name,
                        ItemKind::Class,
                        format!("class ({})", other.side.as_str()),
                    ));
                }
            }
        }
        // A class becomes a System or a Component only while it has nothing
        // those cannot have, and nothing refers to it as a class.
        let plain_members = me.owned.is_empty()
            && !me.member_annotations.contains("ready")
            && !me.words.contains("override")
            && !self.referenced_elsewhere();
        let allowed = |keys: &[&str]| me.keys.iter().all(|key| keys.contains(key));
        if plain_members
            && allowed(&["className", "service", "package", "implements"])
            && me.annotations.iter().all(|name| name == "replicated")
        {
            items.push(item("System", ItemKind::Class, "a singleton module"));
        }
        if plain_members
            && !me.explicit_side
            && allowed(&["className", "tags", "implements"])
            && me.annotations.is_empty()
            && me.member_annotations.is_empty()
            && !me.schema.fields.iter().any(|field| field.is_static)
            && !me
                .schema
                .methods
                .iter()
                .any(|method| method.kind == MethodKind::Static)
        {
            items.push(item("Component", ItemKind::Class, "a mixin for `use`"));
        }
        items
    }

    fn use_targets(&self, listed: &[String]) -> Vec<Item> {
        let me = &self.me;
        if !matches!(me.kind, FileKind::Class | FileKind::Component)
            || me.annotations.iter().any(|name| name == "bind")
            || self.has_child()
        {
            return vec![];
        }
        // Components nest to depth two: host, component, component.
        let used_by_component = self.others.iter().any(|other| {
            other.kind == FileKind::Component && other.uses.iter().any(|name| name == me.name())
        });
        let mut taken = self.members_of(me);
        for name in listed {
            if let Some(component) = self.named(name) {
                taken.extend(self.members_of(component));
            }
        }
        self.others
            .iter()
            .filter_map(|other| {
                let name = other.declared.as_deref()?;
                let nested_ok = if me.kind == FileKind::Component {
                    other.uses.is_empty() && !used_by_component
                } else {
                    other
                        .uses
                        .iter()
                        .all(|inner| self.named(inner).is_some_and(|inner| inner.uses.is_empty()))
                };
                (other.kind == FileKind::Component
                    && !other.explicit_side
                    && !listed.iter().any(|known| known == name)
                    && nested_ok
                    && !self.leads_back(other)
                    && self.members_of(other).is_disjoint(&taken)
                    && !other
                        .requires
                        .iter()
                        .any(|required| me.replicated_fields.contains(required)))
                .then(|| item(name, ItemKind::Component, "component"))
            })
            .collect()
    }

    fn implements_targets(&self, listed: &[String]) -> Vec<Item> {
        self.others
            .iter()
            .filter_map(|other| {
                let name = other.declared.as_deref()?;
                (other.kind == FileKind::Interface && !listed.iter().any(|known| known == name))
                    .then(|| item(name, ItemKind::Interface, "interface"))
            })
            .collect()
    }

    fn has_targets(&self) -> Vec<Item> {
        if self.me.kind != FileKind::Class {
            return vec![];
        }
        self.others
            .iter()
            .filter_map(|other| {
                let name = other.declared.as_deref()?;
                (other.kind == FileKind::Class
                    && other.annotations.is_empty()
                    && self.visible(other.side)
                    && !self.leads_back(other))
                .then(|| {
                    item(
                        name,
                        ItemKind::Class,
                        format!("class ({})", other.side.as_str()),
                    )
                })
            })
            .collect()
    }

    /// Public instance methods of a class and its parents that this class
    /// can forward.
    fn delegate_targets(&self, class: &str, listed: &[String]) -> Vec<Item> {
        if self.me.kind != FileKind::Class {
            return vec![];
        }
        let taken = self.members_of(&self.me);
        let mut items: Vec<Item> = vec![];
        let mut current = self.named(class);
        for _ in 0..8 {
            let Some(summary) = current else { break };
            if summary.kind != FileKind::Class {
                break;
            }
            for method in &summary.schema.methods {
                if matches!(method.kind, MethodKind::Public | MethodKind::Override)
                    && !method.name.starts_with('_')
                    && !taken.contains(&method.name)
                    && !listed.contains(&method.name)
                    && !items.iter().any(|known| known.label == method.name)
                {
                    items.push(item(
                        &method.name,
                        ItemKind::Method,
                        format!("{}({})", method.name, parameters(&method.params)),
                    ));
                }
            }
            current = self.named(&summary.parent);
        }
        items
    }

    fn override_targets(&self) -> Vec<Item> {
        let me = &self.me;
        if me.kind != FileKind::Class {
            return vec![];
        }
        let Some(parent) = self.named(&me.parent) else {
            return vec![];
        };
        parent
            .schema
            .methods
            .iter()
            .filter(|method| {
                matches!(method.kind, MethodKind::Public | MethodKind::Override)
                    && !me.schema.methods.iter().any(|own| own.name == method.name)
            })
            .map(|method| {
                let mut text = format!("{}({})", method.name, parameters(&method.params));
                if let Some(returns) = &method.returns {
                    text.push_str(&format!(": {returns}"));
                }
                Item {
                    label: method.name.clone(),
                    insert: text.clone(),
                    kind: ItemKind::Method,
                    detail: format!("{} of {}", text, parent.name()),
                }
            })
            .collect()
    }

    fn on_targets(&self) -> Vec<Item> {
        let me = &self.me;
        let mut items = vec![];
        // Signals: the class's own, and for a class those of its parents.
        let mut sources: Vec<&Summary<'_>> = vec![me];
        if me.kind == FileKind::Class {
            let mut parent = me.parent.as_str();
            for _ in 0..8 {
                let Some(found) = self.named(parent) else {
                    break;
                };
                sources.push(found);
                parent = found.parent.as_str();
            }
        }
        for source in &sources {
            for signal in &source.schema.signals {
                if !items.iter().any(|known: &Item| known.label == signal.name) {
                    let text = format!("{}({})", signal.name, parameters(&signal.params));
                    items.push(Item {
                        label: signal.name.clone(),
                        insert: text,
                        kind: ItemKind::Signal,
                        detail: format!("signal of {}", source.name()),
                    });
                }
            }
        }
        // Events: one handler for each in a class and its parents.
        let handled: BTreeSet<&str> = sources
            .iter()
            .flat_map(|source| source.schema.ons.iter().map(|on| on.target.as_str()))
            .collect();
        for event in events() {
            let available = on_side(me.side, event.server, event.client);
            if available
                && !handled.contains(event.name.as_str())
                && !items.iter().any(|known| known.label == event.name)
            {
                let params = event
                    .params
                    .iter()
                    .map(|(name, type_name)| format!("{name}: {type_name}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                items.push(Item {
                    label: event.name.clone(),
                    insert: format!("{}({params})", event.name),
                    kind: ItemKind::Event,
                    detail: if event.phase {
                        "phase".into()
                    } else {
                        "RunService event".into()
                    },
                });
            }
        }
        items
    }

    /// This class can be a `@bind` view: an explicit client class with no
    /// parent, no components, no pool and no member named `target`.
    fn bind_fits(&self) -> bool {
        let me = &self.me;
        self.plugin("bind")
            && me.explicit_side
            && me.side == Side::Client
            && me.kind == FileKind::Class
            && me.parent.is_empty()
            && me.uses.is_empty()
            && me.annotations.is_empty()
            && !me.keys.contains("pooled")
            && !self.members_of(me).contains("target")
            && !me
                .schema
                .methods
                .iter()
                .any(|method| method.name == "_init" && !method.params.is_empty())
            && !self.referenced_elsewhere()
    }

    fn bind_targets(&self) -> Vec<Item> {
        self.others
            .iter()
            .filter_map(|other| {
                let name = other.declared.as_deref()?;
                (other.kind == FileKind::Class
                    && other.explicit_side
                    && other.side == Side::Server
                    && (other.annotations.iter().any(|name| name == "replicated")
                        || !other.replicated_fields.is_empty()))
                .then(|| item(name, ItemKind::Class, "replicated server class"))
            })
            .collect()
    }

    // --- annotations --------------------------------------------------------

    /// `@server` or `@client` can be added: nothing here needs the other
    /// side, and nothing elsewhere refers to this class.
    fn side_fits(&self, side: Side) -> bool {
        let me = &self.me;
        if me.explicit_side || me.kind == FileKind::Component || self.referenced_elsewhere() {
            return false;
        }
        let other_side_class = self.others.iter().any(|other| {
            other.side != Side::Shared
                && other.side != side
                && other
                    .declared
                    .as_deref()
                    .is_some_and(|name| me.actually_references(name))
        });
        let wrong_event = me.schema.ons.iter().any(|on| {
            events().iter().any(|event| {
                event.name == on.target
                    && !(if side == Side::Server {
                        event.server
                    } else {
                        event.client
                    })
            })
        });
        let replicates = me.annotations.iter().any(|name| name == "replicated")
            || me.member_annotations.contains("replicated");
        !other_side_class
            && !wrong_event
            && !me.member_annotations.contains("remote")
            && !(side == Side::Client && replicates)
            && !(side == Side::Server && me.annotations.iter().any(|name| name == "bind"))
    }

    fn header_annotations(&self) -> Vec<Item> {
        let me = &self.me;
        let mut items = vec![];
        for (name, side) in [("server", Side::Server), ("client", Side::Client)] {
            if self.side_fits(side) {
                items.push(item(
                    name,
                    ItemKind::ClassAnnotation,
                    format!("this class exists on the {name} only"),
                ));
            }
        }
        let server = me.explicit_side && me.side == Side::Server;
        if self.plugin("replicated")
            && server
            && me.annotations.is_empty()
            && (me.kind == FileKind::System
                || (me.kind == FileKind::Class && me.parent.is_empty() && me.uses.is_empty()))
        {
            items.push(item(
                "replicated",
                ItemKind::ClassAnnotation,
                "replicate this class to clients",
            ));
        }
        if self.bind_fits() && !self.bind_targets().is_empty() {
            items.push(item(
                "bind",
                ItemKind::ClassAnnotation,
                "one instance for each replica of a server class",
            ));
        }
        if self.plugin("component") && me.kind == FileKind::Class && me.annotations.is_empty() {
            items.push(item(
                "component",
                ItemKind::ClassAnnotation,
                "bind this class to a CollectionService tag",
            ));
        }
        for plugin in &self.plugins.plugins {
            if matches!(plugin.name.as_str(), "replication" | "component" | "input") {
                continue;
            }
            for ann in &plugin.annotations {
                if (ann.target == "class" || ann.class_header)
                    && !me.annotations.iter().any(|existing| existing == &ann.name)
                    && !items.iter().any(|existing| existing.label == ann.name)
                {
                    items.push(item(
                        &ann.name,
                        ItemKind::ClassAnnotation,
                        format!("@{} (plugin {})", ann.name, plugin.name),
                    ));
                }
            }
        }
        items
    }

    /// `@replicated` on a field.
    fn replicated_field_fits(&self) -> bool {
        let me = &self.me;
        self.plugin("replicated")
            && me.explicit_side
            && me.side == Side::Server
            && (me.kind == FileKind::System
                || (me.kind == FileKind::Class
                    && me.parent.is_empty()
                    && me.uses.is_empty()
                    && !self.has_child()))
    }

    /// `@remote` on a function: the label to offer.
    fn remote_fits(&self) -> Option<&'static str> {
        let me = &self.me;
        let fits = self.plugin("remote")
            && me.explicit_side
            && matches!(me.kind, FileKind::Class | FileKind::System)
            && me.annotations.is_empty()
            && (me.member_annotations.contains("remote") || !self.referenced_elsewhere());
        fits.then(|| {
            if me.side == Side::Server {
                "remote"
            } else {
                "remote(to = all)"
            }
        })
    }

    fn ready_fits(&self) -> bool {
        self.me.kind == FileKind::Class
    }

    fn custom_member_annotation_target(&self, name: &str) -> Option<&str> {
        for plugin in &self.plugins.plugins {
            if matches!(plugin.name.as_str(), "replication" | "component" | "input") {
                continue;
            }
            for ann in &plugin.annotations {
                if ann.name == name && matches!(ann.target.as_str(), "field" | "func") {
                    return Some(ann.target.as_str());
                }
            }
        }
        None
    }

    fn member_annotations(&self) -> Vec<Item> {
        let mut items = vec![];
        if self.ready_fits() {
            items.push(item(
                "ready",
                ItemKind::MemberAnnotation,
                "set this field in the ready phase",
            ));
        }
        if self.replicated_field_fits() {
            items.push(item(
                "replicated",
                ItemKind::MemberAnnotation,
                "replicate this field to clients",
            ));
        }
        if let Some(label) = self.remote_fits() {
            let detail = if label == "remote" {
                "a function the client calls on the server"
            } else {
                "a function the server calls on clients"
            };
            items.push(item(label, ItemKind::MemberAnnotation, detail));
        }
        for plugin in &self.plugins.plugins {
            if matches!(plugin.name.as_str(), "replication" | "component" | "input") {
                continue;
            }
            for ann in &plugin.annotations {
                if matches!(ann.target.as_str(), "field" | "func")
                    && !items.iter().any(|existing| existing.label == ann.name)
                {
                    items.push(item(
                        &ann.name,
                        ItemKind::MemberAnnotation,
                        format!("@{} on {} (plugin {})", ann.name, ann.target, plugin.name),
                    ));
                }
            }
        }
        items
    }

    // --- declarations --------------------------------------------------------

    /// What may follow the annotations and modifiers written so far, on a
    /// line between members. `None`: the words so far are not a valid start.
    ///
    /// `remote_to`: the `@remote` among the annotations has arguments
    /// (`to = ...`), which only a remote that runs on clients takes.
    fn after(
        &self,
        annotations: &[String],
        modifiers: &[&str],
        remote_to: bool,
    ) -> Option<Vec<Item>> {
        let me = &self.me;
        if remote_to && me.side != Side::Client {
            return None;
        }
        let has = |name: &str| annotations.iter().any(|known| known == name);
        let (ready, replicated, mut remote) = (has("ready"), has("replicated"), has("remote"));
        let mut custom_field_only = false;
        let mut custom_func_only = false;
        for name in annotations {
            let fits = match name.as_str() {
                "ready" => self.ready_fits(),
                "replicated" => self.replicated_field_fits(),
                "remote" => self.remote_fits().is_some(),
                other => match self.custom_member_annotation_target(other) {
                    Some("field") => {
                        custom_field_only = true;
                        true
                    }
                    Some("func") => {
                        custom_func_only = true;
                        true
                    }
                    _ => false,
                },
            };
            if !fits {
                return None;
            }
        }
        if custom_field_only && custom_func_only {
            return None;
        }
        if custom_func_only && (ready || replicated) {
            return None;
        }
        if custom_field_only && remote {
            return None;
        }
        if annotations.len() > 1 && (remote || (ready && replicated)) {
            return None;
        }
        if custom_func_only {
            remote = false;
        }
        let rank = |modifier: &str| match modifier {
            "private" => 1,
            "static" => 2,
            "reactive" => 3,
            _ => 0,
        };
        let mut items: Vec<Item> = vec![];
        let mut push = |label: &str, detail: &str| {
            if !items.iter().any(|known| known.label == label) {
                items.push(item(label, ItemKind::Keyword, detail));
            }
        };
        let component = me.kind == FileKind::Component;
        let overrides = !self.override_targets().is_empty();
        // A field: annotations, then private, static, reactive in that
        // order, then `var`.
        let ascending = modifiers
            .windows(2)
            .all(|pair| rank(pair[0]) < rank(pair[1]));
        let is_static = modifiers.contains(&"static");
        // `static reactive` is rejected (MINT0721), `static` in a component
        // too, and `@ready` and `@replicated` are for instance fields.
        let static_fits =
            !is_static || (!component && !ready && !replicated && !modifiers.contains(&"reactive"));
        let private_fits = !(replicated && modifiers.contains(&"private"));
        if !remote
            && !custom_func_only
            && ascending
            && static_fits
            && private_fits
            && modifiers.iter().all(|modifier| rank(modifier) > 0)
        {
            let last = modifiers.last().map_or(0, |modifier| rank(modifier));
            push("var", "a field");
            if last < 1 && !replicated {
                push("private", "not part of the public type");
            }
            if last < 2 && !component && !ready && !replicated {
                push("static", "one value for the class");
            }
            if last < 3 && !is_static {
                push("reactive", "a field with a change signal");
            }
        }
        // A function: at most one of private, static, override.
        if !ready && !replicated && !custom_field_only {
            match modifiers {
                [] => {
                    if !remote {
                        push("func", "a method");
                        push("private", "not part of the public type");
                        if overrides && annotations.is_empty() {
                            push("override", "replace a method of the parent");
                        }
                    }
                    if !component {
                        push("static", "one value for the class");
                    }
                }
                ["static"] if !component => push("func", "a method"),
                ["private"] if !remote => push("func", "a method"),
                ["override"] if !remote && overrides && annotations.is_empty() => {
                    push("func", "a method")
                }
                _ => {}
            }
        }
        if items.is_empty() { None } else { Some(items) }
    }

    /// The members of the class that a function body may name without a
    /// qualifier. `declaration` is the line that opens the function.
    ///
    /// Measured (`docs/PROGRESS.md`, "R8 M3"): an instance function sees the
    /// class's own fields, functions and signals, and the public instance
    /// members and static functions of its parents; a static function sees
    /// only static members.
    fn body_names(&self, declaration: &str) -> Vec<Item> {
        let me = &self.me;
        let words: Vec<&str> = declaration.split_whitespace().collect();
        let keyword = words
            .iter()
            .position(|word| *word == "func" || *word == "on")
            .unwrap_or(words.len());
        let system = me.kind == FileKind::System;
        let in_static = !system && words[..keyword].contains(&"static");
        let mut items: Vec<Item> = vec![];
        let mut seen: BTreeSet<String> = BTreeSet::new();
        let mut add = |items: &mut Vec<Item>, label: &str, kind: ItemKind, detail: String| {
            if seen.insert(label.to_owned()) {
                items.push(item(label, kind, detail));
            }
        };
        let field_detail = |field: &crate::schema::Field| match &field.type_name {
            Some(type_name) => format!("var {}: {type_name}", field.name),
            None => format!("var {}", field.name),
        };
        let method_detail = |method: &crate::schema::Method| {
            format!("func {}({})", method.name, parameters(&method.params))
        };
        for field in &me.schema.fields {
            if !in_static || field.is_static {
                add(
                    &mut items,
                    &field.name,
                    ItemKind::Field,
                    field_detail(field),
                );
            }
        }
        if !in_static {
            for owned in &me.owned {
                add(
                    &mut items,
                    &owned.field,
                    ItemKind::Field,
                    format!("has {} := {}.new()", owned.field, owned.class),
                );
            }
        }
        for method in &me.schema.methods {
            if !in_static || method.kind == MethodKind::Static {
                add(
                    &mut items,
                    &method.name,
                    ItemKind::Method,
                    method_detail(method),
                );
            }
        }
        if !in_static {
            for signal in &me.schema.signals {
                add(
                    &mut items,
                    &signal.name,
                    ItemKind::Signal,
                    format!("signal {}({})", signal.name, parameters(&signal.params)),
                );
            }
        }
        let mut parent = me.parent.as_str();
        for _ in 0..8 {
            let Some(found) = self.named(parent) else {
                break;
            };
            if !in_static {
                for field in &found.schema.fields {
                    if !field.private && !field.is_static {
                        add(
                            &mut items,
                            &field.name,
                            ItemKind::Field,
                            field_detail(field),
                        );
                    }
                }
                for signal in &found.schema.signals {
                    add(
                        &mut items,
                        &signal.name,
                        ItemKind::Signal,
                        format!("signal {}({})", signal.name, parameters(&signal.params)),
                    );
                }
            }
            for method in &found.schema.methods {
                let fits = match method.kind {
                    MethodKind::Static => true,
                    MethodKind::Private => false,
                    MethodKind::Public | MethodKind::Override => !in_static,
                };
                if fits {
                    add(
                        &mut items,
                        &method.name,
                        ItemKind::Method,
                        method_detail(method),
                    );
                }
            }
            parent = found.parent.as_str();
        }
        if !in_static {
            // What a component asks of the class it is used in, and what
            // the components this class uses bring.
            for name in &me.requires {
                if me.required_funcs.contains(name) {
                    add(
                        &mut items,
                        name,
                        ItemKind::Method,
                        format!("requires func {name}"),
                    );
                } else {
                    add(
                        &mut items,
                        name,
                        ItemKind::Field,
                        format!("requires var {name}"),
                    );
                }
            }
            for used in &me.uses {
                let Some(found) = self.named(used) else {
                    continue;
                };
                for method in &found.schema.methods {
                    if method.kind == MethodKind::Public {
                        add(
                            &mut items,
                            &method.name,
                            ItemKind::Method,
                            format!("{} (use {used})", method_detail(method)),
                        );
                    }
                }
            }
        }
        // The names the project declares, on a side this file may refer to.
        // luau-lsp knows such a name only once the generated module
        // requires it, which is after its first use.
        for other in std::iter::once(me).chain(&self.others) {
            let Some(name) = other.declared.as_deref() else {
                continue;
            };
            // A name whose file already leads back to this one would close
            // a circle of imports (MINT0601).
            let own = std::ptr::eq(other, me);
            if !self.visible(other.side) || (!own && self.leads_back(other)) {
                continue;
            }
            let (kind, word) = match other.kind {
                FileKind::Class => (ItemKind::Class, "class"),
                FileKind::System => (ItemKind::Class, "System"),
                FileKind::Component => (ItemKind::Component, "component"),
                FileKind::Interface => (ItemKind::Interface, "interface"),
                FileKind::Enum => (ItemKind::Enum, "enum"),
                FileKind::Struct => (ItemKind::Struct, "struct"),
            };
            add(
                &mut items,
                name,
                kind,
                format!("{word} ({})", other.side.as_str()),
            );
        }
        for svc in &me.service_names {
            add(
                &mut items,
                svc,
                ItemKind::Service,
                "Roblox service".to_owned(),
            );
        }
        for pkg in &me.package_names {
            add(&mut items, pkg, ItemKind::Package, "package".to_owned());
        }
        for plugin in &self.plugins.plugins {
            for module in &plugin.modules {
                if module.name != "Net" && self.visible(module.side) {
                    add(
                        &mut items,
                        &module.name,
                        ItemKind::Class,
                        format!("plugin module ({})", plugin.name),
                    );
                }
            }
        }
        items
    }

    /// Names valid in an expression outside a `func`/`on` body (`var`, `const`,
    /// `local`, `struct` default, `func` parameter default).
    fn expr_items(
        &self,
        lines: &[&str],
        cur_idx: usize,
        allow_self: bool,
        in_class_member: bool,
    ) -> Vec<Item> {
        let me = &self.me;
        let mut items = Vec::new();
        let mut seen = BTreeSet::new();
        let mut add = |items: &mut Vec<Item>, label: &str, kind: ItemKind, detail: String| {
            if seen.insert(label.to_owned()) {
                items.push(item(label, kind, detail));
            }
        };

        if allow_self {
            for candidate in self.body_names("func _ready()") {
                add(
                    &mut items,
                    &candidate.label,
                    candidate.kind,
                    candidate.detail,
                );
            }
        } else if in_class_member {
            for field in &me.schema.fields {
                if field.is_static && field.line <= cur_idx {
                    let detail = match &field.type_name {
                        Some(ty) => format!("static var {}: {ty}", field.name),
                        None => format!("static var {}", field.name),
                    };
                    add(&mut items, &field.name, ItemKind::Field, detail);
                }
            }
            for method in &me.schema.methods {
                if method.kind == MethodKind::Static {
                    add(
                        &mut items,
                        &method.name,
                        ItemKind::Method,
                        format!(
                            "static func {}({})",
                            method.name,
                            parameters(&method.params)
                        ),
                    );
                }
            }
            let mut parent = me.parent.as_str();
            for _ in 0..8 {
                let Some(found) = self.named(parent) else {
                    break;
                };
                for method in &found.schema.methods {
                    if method.kind == MethodKind::Static {
                        add(
                            &mut items,
                            &method.name,
                            ItemKind::Method,
                            format!(
                                "static func {}({})",
                                method.name,
                                parameters(&method.params)
                            ),
                        );
                    }
                }
                parent = found.parent.as_str();
            }
        }

        for (local_name, tag) in file_locals_above(lines, &me.lines, cur_idx) {
            add(
                &mut items,
                &local_name,
                ItemKind::Field,
                format!("{tag} {local_name}"),
            );
        }

        for svc in &me.service_names {
            add(
                &mut items,
                svc,
                ItemKind::Service,
                "Roblox service".to_owned(),
            );
        }
        for pkg in &me.package_names {
            add(&mut items, pkg, ItemKind::Package, "package".to_owned());
        }
        for plugin in &self.plugins.plugins {
            for module in &plugin.modules {
                if module.name != "Net" && self.visible(module.side) {
                    add(
                        &mut items,
                        &module.name,
                        ItemKind::Class,
                        format!("plugin module ({})", plugin.name),
                    );
                }
            }
        }

        for other in std::iter::once(me).chain(&self.others) {
            let Some(name) = other.declared.as_deref() else {
                continue;
            };
            let own = std::ptr::eq(other, me);
            if !self.visible(other.side) || (!own && self.leads_back(other)) {
                continue;
            }
            // Do not offer `SelfClass` inside its own `var`/`struct` field initializer
            // unless it declares static members (avoiding recursive `SelfClass.new()`).
            if own
                && !allow_self
                && !other.schema.fields.iter().any(|f| f.is_static)
                && !other
                    .schema
                    .methods
                    .iter()
                    .any(|m| m.kind == MethodKind::Static)
            {
                continue;
            }
            let (kind, word) = match other.kind {
                FileKind::Class => (ItemKind::Class, "class"),
                FileKind::System => (ItemKind::Class, "System"),
                FileKind::Component => (ItemKind::Component, "component"),
                FileKind::Interface => (ItemKind::Interface, "interface"),
                FileKind::Enum => (ItemKind::Enum, "enum"),
                FileKind::Struct => (ItemKind::Struct, "struct"),
            };
            add(
                &mut items,
                name,
                kind,
                format!("{word} ({})", other.side.as_str()),
            );
        }

        items
    }

    /// Deterministic `.` or `:` members when the receiver immediately before `.`/`:`
    /// is a known Mint `Enum`, `Struct`, `Interface`, `Class`, `System`, or `has` field.
    fn receiver_member_items(
        &self,
        before: &str,
        for_has_init: bool,
        allow_self: bool,
    ) -> Option<Vec<Item>> {
        let (head, is_colon) = if let Some(h) = before.strip_suffix('.') {
            if h.ends_with('.') {
                return None;
            }
            (h, false)
        } else {
            let h = before.strip_suffix(':')?;
            if h.ends_with(':') {
                return None;
            }
            (h, true)
        };
        let recv_len = head
            .chars()
            .rev()
            .take_while(|ch| ch.is_alphanumeric() || *ch == '_')
            .count();
        if recv_len == 0 {
            return None;
        }
        let split_byte = head
            .char_indices()
            .rev()
            .nth(recv_len - 1)
            .map_or(0, |(idx, _)| idx);
        let receiver = &head[split_byte..];
        let before_recv = head[..split_byte].trim_end();
        if before_recv.ends_with(['.', ':']) {
            return None;
        }

        let mut items = Vec::new();
        let mut seen = BTreeSet::new();
        let mut add = |items: &mut Vec<Item>, label: &str, kind: ItemKind, detail: String| {
            if seen.insert(label.to_owned()) {
                items.push(item(label, kind, detail));
            }
        };

        if allow_self
            && !for_has_init
            && let Some(owned) = self.me.owned.iter().find(|o| o.field == receiver)
            && let Some(target) = self.named(&owned.class)
        {
            if is_colon {
                let mut cur = Some(target);
                for _ in 0..8 {
                    let Some(cls) = cur else { break };
                    for method in &cls.schema.methods {
                        if matches!(method.kind, MethodKind::Public | MethodKind::Override) {
                            add(
                                &mut items,
                                &method.name,
                                ItemKind::Method,
                                format!("func {}({})", method.name, parameters(&method.params)),
                            );
                        }
                    }
                    cur = self.named(&cls.parent);
                }
            } else {
                let mut cur = Some(target);
                for _ in 0..8 {
                    let Some(cls) = cur else { break };
                    for field in &cls.schema.fields {
                        if !field.private && !field.is_static {
                            add(
                                &mut items,
                                &field.name,
                                ItemKind::Field,
                                format!("var {}", field.name),
                            );
                        }
                    }
                    for sig in &cls.schema.signals {
                        add(
                            &mut items,
                            &sig.name,
                            ItemKind::Signal,
                            format!("signal {}({})", sig.name, parameters(&sig.params)),
                        );
                    }
                    cur = self.named(&cls.parent);
                }
            }
            return Some(items);
        }

        let target = std::iter::once(&self.me)
            .chain(&self.others)
            .find(|s| s.declared.as_deref() == Some(receiver) && self.visible(s.side))?;
        let own = std::ptr::eq(target, &self.me);
        if !own && self.leads_back(target) {
            return None;
        }

        match target.kind {
            FileKind::Enum if !is_colon && !for_has_init => {
                for variant in enum_variants_of(target.raw_text) {
                    add(
                        &mut items,
                        &variant,
                        ItemKind::Field,
                        format!("{receiver}.{variant}"),
                    );
                }
                Some(items)
            }
            FileKind::Struct if !is_colon && !for_has_init => {
                add(
                    &mut items,
                    "new",
                    ItemKind::Method,
                    format!("{receiver}.new(...)"),
                );
                add(
                    &mut items,
                    "clone",
                    ItemKind::Method,
                    format!("{receiver}.clone(value)"),
                );
                Some(items)
            }
            FileKind::Interface if !is_colon && !for_has_init => {
                add(
                    &mut items,
                    "is",
                    ItemKind::Method,
                    format!("{receiver}.is(value): boolean"),
                );
                add(
                    &mut items,
                    "cast",
                    ItemKind::Method,
                    format!("{receiver}.cast(value): {receiver}?"),
                );
                Some(items)
            }
            FileKind::Class if !is_colon => {
                add(
                    &mut items,
                    "new",
                    ItemKind::Method,
                    format!("{receiver}.new(...)"),
                );
                if !for_has_init {
                    add(
                        &mut items,
                        "is",
                        ItemKind::Method,
                        format!("{receiver}.is(value): boolean"),
                    );
                    add(
                        &mut items,
                        "cast",
                        ItemKind::Method,
                        format!("{receiver}.cast(value): {receiver}?"),
                    );
                }
                let mut cur = Some(target);
                for _ in 0..8 {
                    let Some(cls) = cur else { break };
                    let is_self_cls = std::ptr::eq(cls, &self.me);
                    if !for_has_init {
                        for field in &cls.schema.fields {
                            if field.is_static && (is_self_cls || !field.private) {
                                add(
                                    &mut items,
                                    &field.name,
                                    ItemKind::Field,
                                    format!("static var {}", field.name),
                                );
                            }
                        }
                    }
                    for method in &cls.schema.methods {
                        if method.kind == MethodKind::Static
                            && (!for_has_init
                                || method
                                    .returns
                                    .as_deref()
                                    .is_some_and(|ret| ret.trim() == receiver))
                        {
                            add(
                                &mut items,
                                &method.name,
                                ItemKind::Method,
                                format!(
                                    "static func {}({})",
                                    method.name,
                                    parameters(&method.params)
                                ),
                            );
                        }
                    }
                    cur = self.named(&cls.parent);
                }
                Some(items)
            }
            FileKind::System if !for_has_init => {
                if is_colon {
                    for method in &target.schema.methods {
                        if matches!(method.kind, MethodKind::Public | MethodKind::Override) {
                            add(
                                &mut items,
                                &method.name,
                                ItemKind::Method,
                                format!("func {}({})", method.name, parameters(&method.params)),
                            );
                        }
                    }
                } else {
                    for field in &target.schema.fields {
                        if own || !field.private {
                            add(
                                &mut items,
                                &field.name,
                                ItemKind::Field,
                                format!("var {}", field.name),
                            );
                        }
                    }
                    for sig in &target.schema.signals {
                        add(
                            &mut items,
                            &sig.name,
                            ItemKind::Signal,
                            format!("signal {}({})", sig.name, parameters(&sig.params)),
                        );
                    }
                    for method in &target.schema.methods {
                        if method.kind == MethodKind::Static {
                            add(
                                &mut items,
                                &method.name,
                                ItemKind::Method,
                                format!(
                                    "static func {}({})",
                                    method.name,
                                    parameters(&method.params)
                                ),
                            );
                        }
                    }
                }
                Some(items)
            }
            _ => None,
        }
    }

    fn struct_default_expr_items(
        &self,
        before: &str,
        suffix_code: &str,
        lines: &[&str],
        cur_idx: usize,
    ) -> Option<Vec<Item>> {
        if !valid_type_suffix(suffix_code, true) || !has_top_level_eq(before) {
            return None;
        }
        let (lhs, rhs) = split_first_top_level_eq(before)?;
        let (fname, _) = lhs.split_once(':')?;
        if !valid_identifier(fname.trim()) || probe::last_type_cast_rhs(rhs).is_some() {
            return None;
        }
        if let Some(dot_items) = self.receiver_member_items(rhs.trim_end(), false, false) {
            return Some(dot_items);
        }
        let rhs_trim = rhs.trim();
        let expr_open = rhs_trim.is_empty()
            || rhs_trim.ends_with([
                '(', ',', '{', '[', '+', '-', '*', '/', '%', '^', '=', '<', '>', '#',
            ])
            || rhs_trim.ends_with("..")
            || ["and", "or", "not", "if", "then", "else", "elseif"]
                .into_iter()
                .any(|kw| {
                    rhs_trim.strip_suffix(kw).is_some_and(|h| {
                        h.is_empty()
                            || !h
                                .chars()
                                .next_back()
                                .is_some_and(|c| c.is_alphanumeric() || c == '_')
                    })
                });
        expr_open
            .then(|| self.expr_items(lines, cur_idx, false, false))
            .filter(|items| !items.is_empty())
    }

    fn outside_decl_expr_items(
        &self,
        state: &LineState,
        before: &str,
        suffix_code: &str,
        lines: &[&str],
        cur_idx: usize,
    ) -> Option<Vec<Item>> {
        if !valid_type_suffix(suffix_code, true) || probe::last_type_cast_rhs(before).is_some() {
            return None;
        }
        let (after_ann, same_line_anns) = salvage::strip_annotations(before);
        if before.starts_with('@') && same_line_anns.is_empty() {
            return None;
        }
        let mut annotations = state.pending.clone();
        annotations.extend(same_line_anns);
        let remote_to = state.pending_remote_to || before.contains("@remote(");
        let has_ready = annotations.iter().any(|a| a == "ready");
        let mut modifiers: Vec<&str> = Vec::new();
        let mut rest = after_ann.trim_start();
        while let Some((kw, next)) = ["private", "static", "override", "reactive"]
            .into_iter()
            .find_map(|kw| {
                rest.strip_prefix(kw)
                    .filter(|s| s.starts_with([' ', '\t']))
                    .map(|s| (kw, s))
            })
        {
            modifiers.push(kw);
            rest = next.trim_start();
        }

        let (rhs, allow_self, in_class_member, for_has_init) = if let Some(after_var) = rest
            .strip_prefix("var")
            .filter(|s| s.starts_with([' ', '\t']))
            .map(str::trim_start)
        {
            let allowed = self.after(&annotations, &modifiers, remote_to)?;
            if !allowed.iter().any(|it| it.label == "var") {
                return None;
            }
            let rhs = if let Some((_, r)) = after_var.split_once(":=") {
                r
            } else {
                split_first_top_level_eq(after_var)?.1
            };
            (rhs, has_ready, true, false)
        } else if let Some(after_kw) = rest
            .strip_prefix("const")
            .or_else(|| rest.strip_prefix("local"))
            .filter(|s| s.starts_with([' ', '\t']))
            .map(str::trim_start)
        {
            if !annotations.is_empty() || !modifiers.is_empty() || remote_to {
                return None;
            }
            if after_kw
                .strip_prefix("function")
                .is_some_and(|s| s.is_empty() || s.starts_with([' ', '\t']))
            {
                return None;
            }
            let (_, rhs) = split_first_top_level_eq(after_kw)?;
            (rhs, false, false, false)
        } else if let Some(after_has) = rest
            .strip_prefix("has")
            .filter(|s| s.starts_with([' ', '\t']))
            .map(str::trim_start)
        {
            if !annotations.is_empty()
                || !modifiers.is_empty()
                || remote_to
                || self.me.kind != FileKind::Class
            {
                return None;
            }
            let (fname, rhs) = after_has.split_once(":=")?;
            if !valid_identifier(fname.trim())
                || rhs
                    .split(|c: char| !(c.is_alphanumeric() || c == '_'))
                    .any(|w| w == "delegates")
            {
                return None;
            }
            let rhs_trim = rhs.trim();
            if rhs_trim.is_empty() {
                return Some(self.has_targets());
            }
            let in_call = rhs_trim.contains('(')
                && split_top_level_delims(&rhs_trim[rhs_trim.find('(').unwrap_or(0) + 1..], &[','])
                    .is_some()
                && !has_unmatched_close_paren(rhs_trim);
            (rhs, false, true, !in_call)
        } else {
            let after_func = rest
                .strip_prefix("func")
                .filter(|s| s.starts_with([' ', '\t']))
                .map(str::trim_start)?;
            let allowed = self.after(&annotations, &modifiers, remote_to)?;
            if !allowed.iter().any(|it| it.label == "func") {
                return None;
            }
            let name_len = after_func
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .count();
            if name_len == 0 {
                return None;
            }
            let inside = after_func[name_len..].trim_start().strip_prefix('(')?;
            if has_unmatched_close_paren(inside) {
                return None;
            }
            let segs = split_top_level_delims(inside, &[','])?;
            let current = segs.last()?;
            let (_, rhs) = if let Some((pname, after_colon)) = current.split_once(':') {
                if !valid_identifier(pname.trim()) || pname.trim() == "self" {
                    return None;
                }
                split_first_top_level_eq(after_colon)?
            } else {
                let (pname, rhs) = split_first_top_level_eq(current)?;
                if !valid_identifier(pname.trim()) || pname.trim() == "self" {
                    return None;
                }
                (pname, rhs)
            };
            (rhs, false, true, false)
        };

        if let Some(dot_items) =
            self.receiver_member_items(rhs.trim_end(), for_has_init, allow_self)
        {
            return Some(dot_items);
        }
        if for_has_init {
            return None;
        }
        let rhs_trim = rhs.trim();
        let expr_open = rhs_trim.is_empty()
            || rhs_trim.ends_with([
                '(', ',', '{', '[', '+', '-', '*', '/', '%', '^', '=', '<', '>', '#',
            ])
            || rhs_trim.ends_with("..")
            || ["and", "or", "not", "if", "then", "else", "elseif"]
                .into_iter()
                .any(|kw| {
                    rhs_trim.strip_suffix(kw).is_some_and(|h| {
                        h.is_empty()
                            || !h
                                .chars()
                                .next_back()
                                .is_some_and(|c| c.is_alphanumeric() || c == '_')
                    })
                });
        expr_open
            .then(|| self.expr_items(lines, cur_idx, allow_self, in_class_member))
            .filter(|items| !items.is_empty())
    }

    fn annotation_arg_items(
        &self,
        before: &str,
        lines: &[&str],
        cur_idx: usize,
        header_ok: bool,
        member_ok: bool,
    ) -> Option<Vec<Item>> {
        if let Some(inside) = before.strip_prefix("@replicated(") {
            if !header_ok || inside.contains(')') {
                return None;
            }
            let segs = split_top_level_delims(inside, &[','])?;
            let (current, earlier) = segs.split_last()?;
            if current.contains('=') {
                return None;
            }
            let used: BTreeSet<&str> = earlier
                .iter()
                .filter_map(|s| s.split_once('=').map(|(k, _)| k.trim()))
                .collect();
            let mut items = Vec::new();
            for (k, detail) in [
                ("rate", "replication rate in Hz (1..120)"),
                ("chunk", "objects per snapshot message"),
            ] {
                if !used.contains(k) {
                    items.push(item(k, ItemKind::Keyword, detail));
                }
            }
            return Some(items);
        }

        let inside = before.strip_prefix("@remote(")?;
        if !member_ok || inside.contains(')') {
            return None;
        }
        let segs = split_top_level_delims(inside, &[','])?;
        let (current, earlier) = segs.split_last()?;
        let used: BTreeSet<&str> = earlier
            .iter()
            .filter_map(|s| s.split_once('=').map(|(k, _)| k.trim()))
            .collect();

        // Parse parameters of the `func` declaration immediately below `@remote(...)` if present.
        let mut func_params: Vec<(String, String)> = Vec::new();
        for next_line in lines.iter().skip(cur_idx + 1).take(4) {
            let trimmed = code(next_line).trim();
            if trimmed.is_empty() || trimmed.starts_with('@') {
                continue;
            }
            if let Some(pos) = trimmed.find("func ")
                && let Some(open) = trimmed[pos..].find('(').map(|o| pos + o)
            {
                let inner = salvage::paren_group(&trimmed[open..], 0);
                if let Some(parts) = split_top_level_commas(inner) {
                    for part in parts {
                        if let Some((pname, pty)) = part.split_once(':') {
                            let pty_clean = pty
                                .split_once('=')
                                .map_or(pty, |(t, _)| t)
                                .trim()
                                .trim_end_matches('?')
                                .trim();
                            func_params.push((pname.trim().to_owned(), pty_clean.to_owned()));
                        }
                    }
                }
            }
            break;
        }

        if let Some((key, val)) = current.split_once('=') {
            let key = key.trim();
            let val = val.trim_start();
            if key == "to" && !val.contains(['{', ',', ' ']) {
                return Some(vec![
                    item("all", ItemKind::Keyword, "broadcast to all clients"),
                    item("player", ItemKind::Keyword, "send to one target Player"),
                    item(
                        "except",
                        ItemKind::Keyword,
                        "broadcast to all except one Player",
                    ),
                ]);
            }
            if key == "reliable" && !val.contains(['{', ',', ' ']) {
                return Some(vec![
                    item("true", ItemKind::Keyword, "reliable ordered delivery"),
                    item(
                        "false",
                        ItemKind::Keyword,
                        "unreliable lower-latency delivery",
                    ),
                ]);
            }
            if let Some(brace_inner) = val.strip_prefix('{')
                && !brace_inner.contains('}')
            {
                let v_segs = split_top_level_delims(brace_inner, &[','])?;
                let (v_cur, v_earlier) = v_segs.split_last()?;
                if v_cur.contains('=') {
                    return None;
                }
                let v_used: BTreeSet<&str> = v_earlier
                    .iter()
                    .filter_map(|s| s.split_once('=').map(|(k, _)| k.trim()))
                    .collect();
                let pty = func_params
                    .iter()
                    .find(|(p, _)| p == key)
                    .map(|(_, t)| t.as_str())
                    .unwrap_or("");
                let allowed: &[(&str, &str)] = match pty {
                    "number" => &[
                        ("min", "minimum allowed numeric value"),
                        ("max", "maximum allowed numeric value"),
                    ],
                    "string" => &[("maxLen", "maximum byte length of string")],
                    t if t.starts_with('{') => &[("maxCount", "maximum array element count")],
                    _ => &[
                        ("min", "minimum allowed numeric value"),
                        ("max", "maximum allowed numeric value"),
                        ("maxLen", "maximum byte length of string"),
                        ("maxCount", "maximum array element count"),
                    ],
                };
                let mut items = Vec::new();
                for &(lk, detail) in allowed {
                    if !v_used.contains(lk) {
                        items.push(item(lk, ItemKind::Keyword, detail));
                    }
                }
                return Some(items);
            }
            return None;
        }

        if !current.trim().is_empty() {
            return None;
        }
        let mut items = Vec::new();
        if self.me.side == Side::Client {
            for (k, detail) in [
                ("to", "target clients (all, player, except)"),
                ("reliable", "whether delivery is reliable"),
            ] {
                if !used.contains(k) {
                    items.push(item(k, ItemKind::Keyword, detail));
                }
            }
        } else {
            for (k, detail) in [
                ("rate", "max calls per window per player"),
                ("window", "rate-limit window in seconds"),
                ("timeout", "request timeout in seconds"),
                ("reliable", "whether delivery is reliable"),
            ] {
                if !used.contains(k) {
                    items.push(item(k, ItemKind::Keyword, detail));
                }
            }
            for (pname, pty) in &func_params {
                if pname != "player"
                    && !used.contains(pname.as_str())
                    && (pty == "number"
                        || pty == "string"
                        || pty.starts_with('{')
                        || pty.is_empty())
                {
                    items.push(item(
                        pname,
                        ItemKind::Field,
                        "parameter validation rules { ... }",
                    ));
                }
            }
        }
        Some(items)
    }

    fn on_order_items(&self, rest: &str, glued: bool) -> Option<Vec<Item>> {
        let open = rest.find('(')?;
        let group = salvage::paren_group(&rest[open..], 0);
        let after_paren = rest.get(open + group.len() + 2..)?;
        let tail = after_paren.trim();
        if tail.is_empty() {
            if glued {
                return None;
            }
            return Some(vec![
                item(
                    "before",
                    ItemKind::Keyword,
                    "run before another class or System",
                ),
                item(
                    "after",
                    ItemKind::Keyword,
                    "run after another class or System",
                ),
                item("priority", ItemKind::Keyword, "numeric execution priority"),
            ]);
        }

        // Tokenize `tail` into words and commas to see whether we stand at a new
        // order keyword or at a target list after `before`/`after`.
        let mut used_clauses = BTreeSet::new();
        let mut active_clause: Option<&str> = None;
        let mut listed_targets = BTreeSet::new();
        let mut expect_target = false;
        let mut expect_priority_num = false;
        let mut i = 0usize;
        let bytes = tail.as_bytes();
        while i < bytes.len() {
            if bytes[i].is_ascii_whitespace() {
                i += 1;
                continue;
            }
            if bytes[i] == b',' {
                if active_clause.is_none() || expect_target || expect_priority_num {
                    return None;
                }
                expect_target = true;
                i += 1;
                continue;
            }
            let start = i;
            if bytes[i] == b'-' {
                i += 1;
            }
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            if i == start {
                return None;
            }
            let tok = &tail[start..i];
            if matches!(tok, "before" | "after" | "priority") {
                if expect_target || expect_priority_num || !used_clauses.insert(tok) {
                    return None;
                }
                if tok == "priority" {
                    active_clause = None;
                    expect_priority_num = true;
                } else {
                    active_clause = Some(tok);
                    listed_targets.clear();
                    expect_target = true;
                }
            } else if expect_priority_num {
                if tok.parse::<i64>().is_err() {
                    return None;
                }
                expect_priority_num = false;
            } else if expect_target {
                if !valid_identifier(tok) {
                    return None;
                }
                listed_targets.insert(tok.to_owned());
                expect_target = false;
            } else {
                return None;
            }
        }

        if expect_priority_num {
            return None;
        }
        if expect_target {
            if glued && !tail.ends_with(',') {
                return None;
            }
            let items = self
                .others
                .iter()
                .filter_map(|other| {
                    let name = other.declared.as_deref()?;
                    (matches!(other.kind, FileKind::Class | FileKind::System)
                        && self.visible(other.side)
                        && !listed_targets.contains(name))
                    .then(|| {
                        let word = if other.kind == FileKind::System {
                            "System"
                        } else {
                            "class"
                        };
                        item(
                            name,
                            ItemKind::Class,
                            format!("{word} ({})", other.side.as_str()),
                        )
                    })
                })
                .collect();
            return Some(items);
        }

        if glued {
            return None;
        }
        let mut items = Vec::new();
        for (kw, detail) in [
            ("before", "run before another class or System"),
            ("after", "run after another class or System"),
            ("priority", "numeric execution priority"),
        ] {
            if !used_clauses.contains(kw) {
                items.push(item(kw, ItemKind::Keyword, detail));
            }
        }
        if items.is_empty() { None } else { Some(items) }
    }

    fn match_case_items(&self, before: &str, lines: &[&str], cur_idx: usize) -> Option<Vec<Item>> {
        let rest = before
            .strip_prefix("case")
            .filter(|s| s.is_empty() || s.starts_with([' ', '\t']))?
            .trim_start();
        let mut used_variants = BTreeSet::new();
        if !rest.is_empty() {
            let inner = rest.strip_suffix(',')?;
            for part in inner.split(',') {
                used_variants.insert(part.trim().to_owned());
            }
        }

        // Find the nearest unmatched `match <scrutinee>` above `cur_idx` and any
        // variants already handled in earlier `case` arms of the same `match`.
        let mut depth = 0i32;
        let mut scrutinee = None;
        let mut match_line_idx = 0usize;
        for idx in (0..cur_idx).rev() {
            let trimmed = code(lines[idx]).trim();
            if trimmed == "end" {
                depth += 1;
            } else if let Some(expr) = trimmed
                .strip_prefix("match")
                .filter(|s| s.starts_with([' ', '\t']))
                .map(str::trim)
            {
                if depth == 0 {
                    scrutinee = Some(expr.to_owned());
                    match_line_idx = idx;
                    break;
                }
                depth -= 1;
            } else if trimmed.starts_with("if ")
                || trimmed.starts_with("for ")
                || trimmed.starts_with("while ")
                || trimmed.starts_with("func ")
                || trimmed.starts_with("on ")
            {
                if depth == 0 {
                    break;
                }
                depth -= 1;
            }
        }
        let scrutinee = scrutinee?;
        for line in &lines[match_line_idx + 1..cur_idx] {
            let trimmed = code(line).trim();
            if let Some(arms) = trimmed
                .strip_prefix("case")
                .filter(|s| s.starts_with([' ', '\t']))
                .map(str::trim)
            {
                for part in arms.split(',') {
                    used_variants.insert(part.trim().to_owned());
                }
            }
        }

        // Resolve the enum name of `scrutinee` from parameters, fields, or local bindings.
        let mut enum_name: Option<String> = None;
        if valid_identifier(&scrutinee) {
            for idx in (0..match_line_idx).rev() {
                let trimmed = code(lines[idx]).trim();
                if let Some(after_local) = trimmed
                    .strip_prefix("local")
                    .or_else(|| trimmed.strip_prefix("const"))
                    .filter(|s| s.starts_with([' ', '\t']))
                    .map(str::trim_start)
                    && let Some((lhs, rhs)) = after_local.split_once('=')
                {
                    let lhs = lhs.trim();
                    if let Some((vname, vty)) = lhs.split_once(':') {
                        if vname.trim() == scrutinee {
                            enum_name = Some(vty.trim().to_owned());
                            break;
                        }
                    } else if lhs == scrutinee
                        && let Some((ename, _)) = rhs.trim().split_once('.')
                    {
                        enum_name = Some(ename.trim().to_owned());
                        break;
                    }
                }
                if trimmed.contains("func ") || trimmed.contains("on ") {
                    if let Some(open) = trimmed.find('(') {
                        let group = salvage::paren_group(&trimmed[open..], 0);
                        for seg in group.split(',') {
                            if let Some((pname, pty)) = seg.split_once(':')
                                && pname.trim() == scrutinee
                            {
                                let clean_ty = pty
                                    .split_once('=')
                                    .map_or(pty, |(t, _)| t)
                                    .trim()
                                    .trim_end_matches('?')
                                    .trim();
                                enum_name = Some(clean_ty.to_owned());
                                break;
                            }
                        }
                    }
                    break;
                }
            }
            if enum_name.is_none()
                && let Some(field) = self.me.schema.fields.iter().find(|f| f.name == scrutinee)
                && let Some(ty) = &field.type_name
            {
                enum_name = Some(ty.trim().trim_end_matches('?').trim().to_owned());
            }
        }

        let target_enums: Vec<&Summary<'_>> = if let Some(ename) = enum_name.as_deref() {
            self.others
                .iter()
                .filter(|o| {
                    o.kind == FileKind::Enum
                        && o.declared.as_deref() == Some(ename)
                        && self.visible(o.side)
                })
                .collect()
        } else {
            self.others
                .iter()
                .filter(|o| o.kind == FileKind::Enum && self.visible(o.side))
                .collect()
        };

        let mut items = Vec::new();
        for en in target_enums {
            let Some(ename) = en.declared.as_deref() else {
                continue;
            };
            for variant in enum_variants_of(en.raw_text) {
                let full = format!("{ename}.{variant}");
                if !used_variants.contains(&full) {
                    items.push(item(&full, ItemKind::Enum, format!("enum {ename}")));
                }
            }
        }
        Some(items)
    }

    fn is_target_items(&self) -> Vec<Item> {
        let mut items = Vec::new();
        for other in std::iter::once(&self.me).chain(&self.others) {
            let Some(name) = other.declared.as_deref() else {
                continue;
            };
            let own = std::ptr::eq(other, &self.me);
            if !self.visible(other.side) || (!own && self.leads_back(other)) {
                continue;
            }
            match other.kind {
                FileKind::Class => items.push(item(
                    name,
                    ItemKind::Class,
                    format!("class ({})", other.side.as_str()),
                )),
                FileKind::Interface => items.push(item(
                    name,
                    ItemKind::Interface,
                    format!("interface ({})", other.side.as_str()),
                )),
                _ => {}
            }
        }
        items
    }

    fn replicate_field_items(&self) -> Option<Vec<Item>> {
        if !self.plugin("replicated") || self.me.side != Side::Server {
            return None;
        }
        let mut items = Vec::new();
        for fname in &self.me.replicated_fields {
            items.push(item(fname, ItemKind::Field, "@replicated var"));
        }
        Some(items)
    }

    fn header_keywords(&self, alone: bool) -> Vec<Item> {
        let me = &self.me;
        let mut items = vec![];
        let mut push =
            |label: &str, detail: &str| items.push(item(label, ItemKind::Keyword, detail));
        let class = me.kind == FileKind::Class;
        let bind = me.annotations.iter().any(|name| name == "bind");
        if !me.keys.contains("extends") && !self.extends_targets().is_empty() {
            push("extends", "the parent class, System or Component");
        }
        if !me.keys.contains("className") {
            push("className", "the name of this class");
        }
        if !me.keys.contains("use") && !self.use_targets(&[]).is_empty() {
            push("use", "compose components into this class");
        }
        if !me.keys.contains("implements") && !self.implements_targets(&[]).is_empty() {
            push("implements", "interfaces this class provides");
        }
        if !me.keys.contains("service") {
            push("service", "Roblox services this class uses");
        }
        if !me.keys.contains("package") {
            push(
                "package",
                "packages this class uses (from mint-packages.json)",
            );
        }
        if !me.keys.contains("tags") && me.kind != FileKind::System {
            push("tags", "static tags of every instance");
        }
        if class && !me.keys.contains("dynamic tags") {
            push("dynamic tags", "allow AddTag and RemoveTag");
        }
        if class && !me.keys.contains("tracked tags") {
            push("tracked tags", "tags Mint keeps lists of");
        }
        if class
            && !bind
            && !me.keys.contains("pooled")
            && !self.has_child()
            && me.parent.is_empty()
        {
            push("pooled", "reuse destroyed instances");
        }
        if alone {
            push("enum", "an enum; the whole file");
            push("struct", "a struct; the whole file");
            push("interface", "an interface; the whole file");
        }
        items
    }

    fn member_keywords(&self) -> Vec<Item> {
        let me = &self.me;
        let mut items = self.after(&[], &[], false).unwrap_or_default();
        let mut push =
            |label: &str, detail: &str| items.push(item(label, ItemKind::Keyword, detail));
        push("signal", "a signal of this class");
        if !self.on_targets().is_empty() {
            push("on", "handle a signal or a scheduled event");
        }
        if me.kind == FileKind::Class {
            push("has", "own an object, and forward some of its methods");
        }
        if me.kind == FileKind::Component {
            push("requires", "a member the host must have");
        }
        push("type", "a type alias");
        push("export", "export a type alias");
        items
    }

    fn is_wire_type(&self, text: &str, depth: usize) -> bool {
        if depth > 4 {
            return false;
        }
        let text = text.trim();
        if let Some(inner) = text.strip_suffix('?') {
            return self.is_wire_type(inner, depth + 1);
        }
        if let Some(inner) = text.strip_prefix('{').and_then(|s| s.strip_suffix('}')) {
            return self.is_wire_type(inner, depth + 1);
        }
        if WIRE_BUILTIN_TYPES.contains(&text) || WIRE_ROBLOX_TYPES.contains(&text) {
            return true;
        }
        self.others.iter().any(|other| {
            other.declared.as_deref() == Some(text)
                && other.side == Side::Shared
                && !self.leads_back(other)
                && match other.kind {
                    FileKind::Enum => true,
                    FileKind::Struct => {
                        !other.struct_fields.is_empty()
                            && other.struct_fields.iter().all(|(_, fty)| {
                                fty.as_deref()
                                    .is_some_and(|t| self.is_wire_type(t, depth + 1))
                            })
                    }
                    _ => false,
                }
        })
    }

    fn wire_type_items(&self) -> Vec<Item> {
        let mut items = Vec::new();
        let mut seen = BTreeSet::new();
        let mut add = |items: &mut Vec<Item>, label: &str, kind: ItemKind, detail: String| {
            if seen.insert(label.to_owned()) {
                items.push(item(label, kind, detail));
            }
        };
        for ty in WIRE_BUILTIN_TYPES {
            add(&mut items, ty, ItemKind::Type, "Luau type".to_owned());
        }
        for other in &self.others {
            let Some(name) = other.declared.as_deref() else {
                continue;
            };
            if !self.is_wire_type(name, 0) {
                continue;
            }
            let (kind, word) = match other.kind {
                FileKind::Enum => (ItemKind::Enum, "enum"),
                FileKind::Struct => (ItemKind::Struct, "struct"),
                _ => continue,
            };
            add(
                &mut items,
                name,
                kind,
                format!("{word} ({})", other.side.as_str()),
            );
        }
        for ty in WIRE_ROBLOX_TYPES {
            add(&mut items, ty, ItemKind::Type, "Roblox type".to_owned());
        }
        items
    }

    fn type_items(&self, excluded: &BTreeSet<String>) -> Vec<Item> {
        let me = &self.me;
        let mut items = Vec::new();
        let mut seen = excluded.clone();
        let mut add = |items: &mut Vec<Item>, label: &str, kind: ItemKind, detail: String| {
            if seen.insert(label.to_owned()) {
                items.push(item(label, kind, detail));
            }
        };
        for ty in LUAU_BUILTIN_TYPES {
            add(&mut items, ty, ItemKind::Type, "Luau type".to_owned());
        }
        for alias in &me.bare_type_aliases {
            add(&mut items, alias, ItemKind::Type, "type alias".to_owned());
        }
        for other in std::iter::once(me).chain(&self.others) {
            let Some(name) = other.declared.as_deref() else {
                continue;
            };
            let own = std::ptr::eq(other, me);
            if !self.visible(other.side) || (!own && self.leads_back(other)) {
                continue;
            }
            let (kind, word) = match other.kind {
                FileKind::Class => (ItemKind::Class, "class"),
                FileKind::System => (ItemKind::Class, "System"),
                FileKind::Component => (ItemKind::Component, "component"),
                FileKind::Interface => (ItemKind::Interface, "interface"),
                FileKind::Enum => (ItemKind::Enum, "enum"),
                FileKind::Struct => (ItemKind::Struct, "struct"),
            };
            add(
                &mut items,
                name,
                kind,
                format!("{word} ({})", other.side.as_str()),
            );
        }
        for ty in roblox_types() {
            add(&mut items, ty, ItemKind::Type, "Roblox type".to_owned());
        }
        items
    }

    fn is_known_type(&self, candidate: &str) -> bool {
        LUAU_BUILTIN_TYPES.contains(&candidate)
            || self.me.bare_type_aliases.contains(candidate)
            || std::iter::once(&self.me).chain(&self.others).any(|other| {
                let own = std::ptr::eq(other, &self.me);
                other.declared.as_deref() == Some(candidate)
                    && self.visible(other.side)
                    && (own || !self.leads_back(other))
            })
            || roblox_types()
                .binary_search_by(|probe| probe.as_str().cmp(candidate))
                .is_ok()
    }

    fn valid_complete_type_expr(&self, text: &str) -> bool {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return false;
        }
        // Top-level union / intersection
        if let Some(branches) = split_top_level_union_or_inter(trimmed)
            && branches.len() > 1
        {
            let mut seen_bare = BTreeSet::new();
            for (op, branch) in branches {
                if !self.valid_complete_type_expr(branch) {
                    return false;
                }
                if op != Some('&') {
                    let base = branch.trim().trim_end_matches('?').trim();
                    if valid_identifier(base) && !seen_bare.insert(base.to_owned()) {
                        return false;
                    }
                }
            }
            return true;
        }
        // Top-level function type `(params) -> Ret` or `<T>(params) -> Ret`
        if let Some((lhs, rhs)) = split_top_level_arrow(trimmed) {
            let lhs = lhs.trim();
            let lhs = if lhs.starts_with('<') {
                lhs.split_once('>').map_or(lhs, |(_, rest)| rest.trim())
            } else {
                lhs
            };
            return lhs.starts_with('(')
                && lhs.ends_with(')')
                && self.valid_complete_type_expr(rhs);
        }
        let base = trimmed.trim_end_matches('?').trim();
        if base.is_empty() {
            return false;
        }
        if (base.starts_with('{') && base.ends_with('}'))
            || (base.starts_with('(') && base.ends_with(')'))
        {
            return balanced_type_brackets(base);
        }
        if let Some(rest) = base.strip_prefix("typeof")
            && rest.trim_start().starts_with('(')
            && base.ends_with(')')
        {
            return balanced_type_brackets(base);
        }
        if let Some((head, args)) = base.split_once('<')
            && base.ends_with('>')
        {
            let head = head.trim();
            let inner = &args[..args.len() - 1];
            let head_ok = valid_identifier(head)
                && (self.me.type_aliases.contains(head) || self.is_known_type(head));
            let pkg_ok = head.split_once('.').is_some_and(|(pkg, name)| {
                self.me.package_names.contains(pkg.trim()) && valid_identifier(name.trim())
            });
            return (head_ok || pkg_ok)
                && split_top_level_commas(inner)
                    .is_some_and(|parts| parts.iter().all(|p| self.valid_complete_type_expr(p)));
        }
        if let Some((pkg, name)) = base.split_once('.') {
            return self.me.package_names.contains(pkg.trim()) && valid_identifier(name.trim());
        }
        matches!(base, "true" | "false")
            || (base.starts_with(['"', '\'']) && base.len() >= 2 && base.ends_with(&base[..1]))
            || (valid_identifier(base) && self.is_known_type(base))
    }

    fn type_expr_prefix(&self, text: &str) -> Option<BTreeSet<String>> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Some(BTreeSet::new());
        }
        if let Some(branches) = split_top_level_union_or_inter(trimmed)
            && branches.len() > 1
        {
            let ((last_op, last_branch), earlier) = branches.split_last()?;
            let mut seen_union = BTreeSet::new();
            for (op, branch) in earlier {
                let b = branch.trim();
                if !self.valid_complete_type_expr(b) {
                    return None;
                }
                if *op != Some('&') {
                    let base = b.trim_end_matches('?').trim();
                    if valid_identifier(base) && !seen_union.insert(base.to_owned()) {
                        return None;
                    }
                }
            }
            let inner = self.type_expr_prefix(last_branch)?;
            if last_branch.trim().is_empty() && *last_op == Some('|') {
                return Some(seen_union);
            }
            return Some(inner);
        }

        // Scan open brackets in `trimmed` (ignoring `>` in `->`).
        let mut stack: Vec<(char, usize)> = Vec::new();
        let mut prev = '\0';
        for (idx, ch) in trimmed.char_indices() {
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
                _ => {}
            }
            prev = ch;
        }

        if let Some(&(open_ch, open_idx)) = stack.last() {
            let before_open = trimmed[..open_idx].trim();
            let inside_open = &trimmed[open_idx + 1..];
            return match open_ch {
                '<' => {
                    let head = stack
                        .get(stack.len().wrapping_sub(2))
                        .map_or(before_open, |&(_, outer_idx)| {
                            trimmed[outer_idx + 1..open_idx].trim()
                        });
                    let head = head
                        .rsplit([':', ',', '|', '&', '(', '{', '[', '=', '>'])
                        .next()
                        .unwrap_or(head)
                        .trim();
                    if head.is_empty() || head == "typeof" {
                        return None;
                    }
                    let head_ok = valid_identifier(head)
                        || head.split_once('.').is_some_and(|(pkg, name)| {
                            valid_identifier(pkg.trim()) && valid_identifier(name.trim())
                        });
                    if !head_ok {
                        return None;
                    }
                    let parts = split_top_level_delims(inside_open, &[','])?;
                    let (last, earlier) = parts.split_last()?;
                    if !earlier.iter().all(|p| self.valid_complete_type_expr(p)) {
                        return None;
                    }
                    self.type_expr_prefix(last)
                }
                '[' => {
                    let outer_is_brace = stack
                        .get(stack.len().wrapping_sub(2))
                        .is_some_and(|&(ch, _)| ch == '{');
                    if !outer_is_brace {
                        return None;
                    }
                    self.type_expr_prefix(inside_open)
                }
                '{' => {
                    let segs = split_top_level_delims(inside_open, &[',', ';'])?;
                    let (last_seg, _) = segs.split_last()?;
                    let seg = last_seg.trim_start();
                    let seg = seg
                        .strip_prefix("read")
                        .or_else(|| seg.strip_prefix("write"))
                        .filter(|rest| rest.starts_with([' ', '\t', '[']))
                        .map_or(seg, str::trim_start);
                    if let Some(after_bracket) = seg.strip_prefix('[') {
                        let (_, after_close) = after_bracket.split_once(']')?;
                        let rhs = after_close.trim_start().strip_prefix(':')?;
                        if rhs.starts_with(':') {
                            return None;
                        }
                        self.type_expr_prefix(rhs)
                    } else if let Some((fname, rhs)) = seg.split_once(':') {
                        if rhs.starts_with(':') || !valid_identifier(fname.trim()) {
                            return None;
                        }
                        self.type_expr_prefix(rhs)
                    } else if segs.len() == 1 {
                        // Array-table shorthand `{ | }`
                        self.type_expr_prefix(seg)
                    } else {
                        None
                    }
                }
                '(' => {
                    if before_open.ends_with("typeof") {
                        return None;
                    }
                    let segs = split_top_level_delims(inside_open, &[','])?;
                    let (last_seg, _) = segs.split_last()?;
                    let seg = last_seg.trim_start();
                    if let Some(after_dots) = seg.strip_prefix("...") {
                        let rhs = after_dots.trim_start().strip_prefix(':')?;
                        if rhs.starts_with(':') {
                            return None;
                        }
                        self.type_expr_prefix(rhs)
                    } else if let Some((pname, rhs)) = seg.split_once(':') {
                        if rhs.starts_with(':') || !valid_identifier(pname.trim()) {
                            return None;
                        }
                        self.type_expr_prefix(rhs)
                    } else {
                        self.type_expr_prefix(seg)
                    }
                }
                _ => None,
            };
        }

        if let Some((lhs, rhs)) = split_top_level_arrow(trimmed) {
            let lhs = lhs.trim();
            let lhs = if lhs.starts_with('<') {
                lhs.split_once('>').map_or(lhs, |(_, rest)| rest.trim())
            } else {
                lhs
            };
            if lhs.starts_with('(') && lhs.ends_with(')') && balanced_type_brackets(lhs) {
                return self.type_expr_prefix(rhs);
            }
        }
        None
    }

    fn is_free_member_name(&self, name: &str) -> bool {
        valid_identifier(name)
            && !self.members_of(&self.me).contains(name)
            && !self.me.requires.iter().any(|req| req == name)
    }

    fn local_type_items(&self, before: &str, suffix_code: &str) -> Option<Vec<Item>> {
        if !valid_type_suffix(suffix_code, true) {
            return None;
        }
        let rest = before
            .strip_prefix("local")
            .or_else(|| before.strip_prefix("const"))
            .filter(|after| after.starts_with([' ', '\t']))?
            .trim_start();
        if has_top_level_eq(rest) {
            return None;
        }
        let (var_name, rhs) = rest.split_once(':')?;
        if rhs.starts_with(':') || !valid_identifier(var_name.trim()) {
            return None;
        }
        let already = self.type_expr_prefix(rhs)?;
        Some(self.type_items(&already))
    }

    fn cast_type_items(&self, before: &str, suffix_code: &str) -> Option<Vec<Item>> {
        if !valid_type_suffix(suffix_code, false) {
            return None;
        }
        let rhs = probe::last_type_cast_rhs(before)?;
        let already = self.type_expr_prefix(rhs)?;
        Some(self.type_items(&already))
    }

    fn struct_field_type_items(&self, before: &str, suffix_code: &str) -> Option<Vec<Item>> {
        if !valid_type_suffix(suffix_code, true) || has_top_level_eq(before) {
            return None;
        }
        let (fname, rhs) = before.split_once(':')?;
        let fname = fname.trim();
        if rhs.starts_with(':')
            || !valid_identifier(fname)
            || self
                .me
                .struct_fields
                .iter()
                .any(|(existing, _)| existing == fname)
        {
            return None;
        }
        let already = self.type_expr_prefix(rhs)?;
        Some(self.type_items(&already))
    }

    fn interface_member_type_items(&self, before: &str, suffix_code: &str) -> Option<Vec<Item>> {
        let kw = before.split([' ', '\t']).next().unwrap_or("");
        if !matches!(kw, "func" | "signal") {
            return None;
        }
        let after_kw = before[kw.len()..].strip_prefix([' ', '\t'])?.trim_start();
        let mname: String = after_kw
            .chars()
            .take_while(|ch| ch.is_alphanumeric() || *ch == '_')
            .collect();
        if !self.is_free_member_name(&mname) {
            return None;
        }
        let after_name = after_kw[mname.len()..].trim_start();
        self.signature_type_items(after_name, suffix_code, kw == "func", false)
    }

    fn signature_type_items(
        &self,
        after_name: &str,
        suffix_code: &str,
        allow_return: bool,
        remote: bool,
    ) -> Option<Vec<Item>> {
        let inside = after_name.strip_prefix('(')?;
        // Walk `inside` tracking nested parentheses/braces/brackets/angles.
        let mut depth_paren = 1i32;
        let mut depth_other = 0i32;
        let mut close_at = None;
        for (idx, ch) in inside.char_indices() {
            match ch {
                '(' => depth_paren += 1,
                ')' => {
                    depth_paren -= 1;
                    if depth_paren == 0 {
                        close_at = Some(idx);
                        break;
                    }
                }
                '{' | '[' | '<' => depth_other += 1,
                '}' | ']' | '>' => {
                    depth_other -= 1;
                    if depth_other < 0 {
                        return None;
                    }
                }
                _ => {}
            }
        }
        if let Some(close) = close_at {
            // Cursor is after `)`: must be return-type position `): <ret_prefix>`.
            if !allow_return || !valid_type_suffix(suffix_code, false) {
                return None;
            }
            let params_str = inside[..close].trim();
            let parsed_params = parse_completed_params(params_str)?;
            let after_close = inside[close + 1..].trim_start();
            let ret_prefix = after_close.strip_prefix(':')?;
            if ret_prefix.starts_with(':') {
                return None;
            }
            if remote {
                if !suffix_code.is_empty() || self.me.side == Side::Client {
                    return None;
                }
                let first = parsed_params.first()?;
                if first.0 != "player" || first.1.as_deref() != Some("Player") {
                    return None;
                }
                if !parsed_params[1..]
                    .iter()
                    .all(|(_, ty)| ty.as_deref().is_some_and(|t| self.is_wire_type(t, 0)))
                {
                    return None;
                }
                if !ret_prefix.trim().is_empty() {
                    return None;
                }
                return Some(self.wire_type_items());
            }
            let already = self.type_expr_prefix(ret_prefix)?;
            return Some(self.type_items(&already));
        }

        // Cursor is inside `(` before `)`.
        if !valid_type_suffix(suffix_code, true) {
            return None;
        }
        let segments = split_top_level_commas(inside)?;
        let (current, earlier) = segments.split_last()?;
        let mut seen_names = BTreeSet::new();
        let mut parsed_earlier = Vec::with_capacity(earlier.len());
        for seg in earlier {
            let (pname, pty) = parse_one_param(seg)?;
            if pname == "self" || !seen_names.insert(pname.clone()) {
                return None;
            }
            parsed_earlier.push((pname, pty));
        }
        if has_top_level_eq(current) {
            return None;
        }
        let (cur_name, cur_rhs) = current.split_once(':')?;
        let cur_name = cur_name.trim();
        if cur_rhs.starts_with(':')
            || !valid_identifier(cur_name)
            || cur_name == "self"
            || !seen_names.insert(cur_name.to_owned())
        {
            return None;
        }
        if let Some(after_comma) = suffix_code.strip_prefix(',')
            && has_unmatched_close_paren(after_comma)
        {
            let tail_params = after_comma
                .split_once(')')
                .map_or(after_comma, |(before_close, _)| before_close);
            for seg in split_top_level_commas(tail_params)? {
                let seg = seg.trim();
                if !seg.is_empty() {
                    let (tname, _) = parse_one_param(seg)?;
                    if tname == "self" || !seen_names.insert(tname) {
                        return None;
                    }
                }
            }
        }
        if remote {
            if !cur_rhs.trim().is_empty() {
                return None;
            }
            return match self.me.side {
                Side::Server => {
                    if parsed_earlier.is_empty() {
                        (cur_name == "player")
                            .then(|| vec![item("Player", ItemKind::Type, "Roblox type")])
                    } else {
                        let first = parsed_earlier.first()?;
                        if first.0 != "player" || first.1.as_deref() != Some("Player") {
                            return None;
                        }
                        if !parsed_earlier[1..]
                            .iter()
                            .all(|(_, ty)| ty.as_deref().is_some_and(|t| self.is_wire_type(t, 0)))
                        {
                            return None;
                        }
                        Some(self.wire_type_items())
                    }
                }
                Side::Client => {
                    if parsed_earlier.is_empty() && cur_name == "player" {
                        return None;
                    }
                    if !parsed_earlier
                        .iter()
                        .all(|(_, ty)| ty.as_deref().is_some_and(|t| self.is_wire_type(t, 0)))
                    {
                        return None;
                    }
                    Some(self.wire_type_items())
                }
                Side::Shared => None,
            };
        }
        let already = self.type_expr_prefix(cur_rhs)?;
        Some(self.type_items(&already))
    }

    fn member_type_or_luau_items(
        &self,
        state: &LineState,
        before: &str,
        glued: bool,
        suffix_code: &str,
        mid_word: bool,
    ) -> Option<Vec<Item>> {
        if state.pending.is_empty() {
            if !mid_word && suffix_code.is_empty() && !glued && before == "export" {
                return Some(vec![item("type", ItemKind::Keyword, "a type alias")]);
            }
            if let Some(items) = self.local_type_items(before, suffix_code) {
                return Some(items);
            }
            // `type Name = |` and `export type Name = |`
            if valid_type_suffix(suffix_code, false) {
                let after_type = before
                    .strip_prefix("export")
                    .filter(|rest| rest.starts_with([' ', '\t']))
                    .map_or(before, str::trim_start)
                    .strip_prefix("type")
                    .filter(|rest| rest.starts_with([' ', '\t']))
                    .map(str::trim_start);
                if let Some(after_type) = after_type {
                    let (lhs, rhs) = split_first_top_level_eq(after_type)?;
                    if rhs.starts_with('=') {
                        return None;
                    }
                    let lhs = lhs.trim();
                    let alias_name: String = lhs
                        .chars()
                        .take_while(|ch| ch.is_alphanumeric() || *ch == '_')
                        .collect();
                    let rem = lhs[alias_name.len()..].trim();
                    let params_ok = rem.is_empty()
                        || rem
                            .strip_prefix('<')
                            .and_then(|s| s.strip_suffix('>'))
                            .is_some_and(|inner| {
                                !inner.trim().is_empty()
                                    && split_top_level_commas(inner).is_some_and(|parts| {
                                        parts.iter().all(|p| {
                                            let p = p.split_once('=').map_or(*p, |(n, _)| n).trim();
                                            valid_identifier(p)
                                        })
                                    })
                            });
                    if !params_ok
                        || !valid_identifier(&alias_name)
                        || alias_name == self.me.name()
                        || alias_name == self.me.stem
                        || self.me.type_aliases.contains(&alias_name)
                    {
                        return None;
                    }
                    let mut excluded = self.type_expr_prefix(rhs)?;
                    excluded.insert(alias_name);
                    return Some(self.type_items(&excluded));
                }
            }
            // `requires var name: |` and `requires func Name(...): |`
            if self.me.kind == FileKind::Component
                && let Some(req_rest) = before
                    .strip_prefix("requires")
                    .filter(|rest| rest.starts_with([' ', '\t']))
                    .map(str::trim_start)
            {
                if let Some(after_var) = req_rest
                    .strip_prefix("var")
                    .filter(|rest| rest.starts_with([' ', '\t']))
                    .map(str::trim_start)
                {
                    if !valid_type_suffix(suffix_code, false) || has_top_level_eq(after_var) {
                        return None;
                    }
                    let (vname, rhs) = after_var.split_once(':')?;
                    let vname = vname.trim();
                    if rhs.starts_with(':') || !self.is_free_member_name(vname) {
                        return None;
                    }
                    let already = self.type_expr_prefix(rhs)?;
                    return Some(self.type_items(&already));
                }
                if let Some(after_func) = req_rest
                    .strip_prefix("func")
                    .filter(|rest| rest.starts_with([' ', '\t']))
                    .map(str::trim_start)
                {
                    let fname: String = after_func
                        .chars()
                        .take_while(|ch| ch.is_alphanumeric() || *ch == '_')
                        .collect();
                    if !self.is_free_member_name(&fname) {
                        return None;
                    }
                    let after_name = after_func[fname.len()..].trim_start();
                    return self.signature_type_items(after_name, suffix_code, true, false);
                }
            }
        }

        // `[annotations] [modifiers] var / func / signal / on ...`
        let (after_annotations, same_line) = salvage::strip_annotations(before);
        if before.starts_with('@') && same_line.is_empty() {
            return None;
        }
        let mut annotations = state.pending.clone();
        annotations.extend(same_line);
        let remote_to = state.pending_remote_to || before.contains("@remote(");

        let mut mod_end = 0usize;
        let mut modifiers: Vec<&str> = Vec::new();
        let mut cursor_str = after_annotations.trim_start();
        while let Some(word) = cursor_str.split([' ', '\t', '(']).next() {
            if MODIFIERS.contains(&word) {
                let after_mod = &cursor_str[word.len()..];
                if !after_mod.starts_with([' ', '\t']) {
                    break;
                }
                modifiers.push(word);
                cursor_str = after_mod.trim_start();
                mod_end = after_annotations.len() - cursor_str.len();
            } else {
                break;
            }
        }
        let decl = after_annotations[mod_end..].trim_start();
        let kw = decl.split([' ', '\t']).next().unwrap_or("");
        match kw {
            "var" => {
                if !valid_type_suffix(suffix_code, true) {
                    return None;
                }
                let allowed = self.after(&annotations, &modifiers, remote_to)?;
                if !allowed.iter().any(|it| it.label == "var") {
                    return None;
                }
                let after_var = decl["var".len()..].strip_prefix([' ', '\t'])?.trim_start();
                if has_top_level_eq(after_var) {
                    return None;
                }
                let (vname, rhs) = after_var.split_once(':')?;
                let vname = vname.trim();
                if rhs.starts_with(':') || !self.is_free_member_name(vname) {
                    return None;
                }
                if annotations.iter().any(|a| a == "replicated") {
                    if !(suffix_code.is_empty()
                        || (suffix_code.starts_with('=') && !suffix_code.starts_with("==")))
                        || vname.starts_with("__r")
                        || matches!(vname, "id" | "Destroy" | "HasTag" | "AddTag" | "RemoveTag")
                        || (self.me.kind == FileKind::System
                            && matches!(vname, "onReady" | "isReady"))
                        || !rhs.trim().is_empty()
                    {
                        return None;
                    }
                    return Some(self.wire_type_items());
                }
                let already = self.type_expr_prefix(rhs)?;
                Some(self.type_items(&already))
            }
            "func" => {
                let allowed = self.after(&annotations, &modifiers, remote_to)?;
                if !allowed.iter().any(|it| it.label == "func") {
                    return None;
                }
                let after_func = decl["func".len()..].strip_prefix([' ', '\t'])?.trim_start();
                let fname: String = after_func
                    .chars()
                    .take_while(|ch| ch.is_alphanumeric() || *ch == '_')
                    .collect();
                if modifiers == ["override"] {
                    let valid_override = self.override_targets().iter().any(|it| {
                        it.label
                            .split('(')
                            .next()
                            .is_some_and(|target| target == fname)
                    });
                    if !valid_override {
                        return None;
                    }
                } else if !self.is_free_member_name(&fname) {
                    return None;
                }
                let after_name = after_func[fname.len()..].trim_start();
                let remote = annotations.iter().any(|a| a == "remote");
                self.signature_type_items(after_name, suffix_code, true, remote)
            }
            "signal" => {
                if !annotations.is_empty() || !modifiers.is_empty() || remote_to {
                    return None;
                }
                let after_sig = decl["signal".len()..]
                    .strip_prefix([' ', '\t'])?
                    .trim_start();
                let sname: String = after_sig
                    .chars()
                    .take_while(|ch| ch.is_alphanumeric() || *ch == '_')
                    .collect();
                if !self.is_free_member_name(&sname) {
                    return None;
                }
                let after_name = after_sig[sname.len()..].trim_start();
                self.signature_type_items(after_name, suffix_code, false, false)
            }
            "on" => {
                if !annotations.is_empty() || !modifiers.is_empty() || remote_to {
                    return None;
                }
                let after_on = decl["on".len()..].strip_prefix([' ', '\t'])?.trim_start();
                let tname: String = after_on
                    .chars()
                    .take_while(|ch| ch.is_alphanumeric() || *ch == '_')
                    .collect();
                let valid_target = self.on_targets().iter().any(|it| {
                    it.label
                        .split('(')
                        .next()
                        .is_some_and(|target| target == tname)
                });
                if !valid_target {
                    return None;
                }
                let after_name = after_on[tname.len()..].trim_start();
                self.signature_type_items(after_name, suffix_code, false, false)
            }
            _ => None,
        }
    }
}

fn valid_type_suffix(suffix_code: &str, allow_eq: bool) -> bool {
    let suffix_code = suffix_code.trim_start();
    suffix_code.is_empty()
        || (allow_eq && suffix_code.starts_with('=') && !suffix_code.starts_with("=="))
        || suffix_code.starts_with(['}', ')', ']', '>', ',', ';', '|', '&', '?'])
        || suffix_code.starts_with("->")
}

fn has_unmatched_close_paren(text: &str) -> bool {
    let mut depth = 0i32;
    let mut prev = '\0';
    for ch in text.chars() {
        match ch {
            '(' | '{' | '[' | '<' => depth += 1,
            ')' => {
                if depth == 0 {
                    return true;
                }
                depth -= 1;
            }
            '}' | ']' => depth = (depth - 1).max(0),
            '>' if prev != '-' => depth = (depth - 1).max(0),
            _ => {}
        }
        prev = ch;
    }
    false
}

fn balanced_type_brackets(text: &str) -> bool {
    let mut stack = Vec::new();
    let mut prev = '\0';
    for ch in text.chars() {
        match ch {
            '(' | '{' | '[' | '<' => stack.push(ch),
            ')' => match stack.pop() {
                Some('(') => {}
                _ => return false,
            },
            '}' => match stack.pop() {
                Some('{') => {}
                _ => return false,
            },
            ']' => match stack.pop() {
                Some('[') => {}
                _ => return false,
            },
            '>' if prev != '-' => match stack.pop() {
                Some('<') => {}
                _ => return false,
            },
            _ => {}
        }
        prev = ch;
    }
    stack.is_empty()
}

fn has_top_level_eq(text: &str) -> bool {
    split_first_top_level_eq(text).is_some()
}

fn split_first_top_level_eq(text: &str) -> Option<(&str, &str)> {
    let mut depth = 0i32;
    let mut prev = '\0';
    let bytes = text.as_bytes();
    for (idx, ch) in text.char_indices() {
        match ch {
            '(' | '{' | '[' | '<' => depth += 1,
            ')' | '}' | ']' => depth = (depth - 1).max(0),
            '>' if prev != '-' => depth = (depth - 1).max(0),
            '=' if depth == 0
                && prev != '='
                && prev != '~'
                && prev != '<'
                && prev != '>'
                && prev != ':'
                && bytes.get(idx + 1) != Some(&b'=') =>
            {
                return Some((&text[..idx], &text[idx + 1..]));
            }
            _ => {}
        }
        prev = ch;
    }
    None
}

fn split_top_level_arrow(text: &str) -> Option<(&str, &str)> {
    let mut depth = 0i32;
    let mut prev = '\0';
    let bytes = text.as_bytes();
    for (idx, ch) in text.char_indices() {
        match ch {
            '(' | '{' | '[' | '<' => depth += 1,
            ')' | '}' | ']' => depth = (depth - 1).max(0),
            '>' if prev != '-' => depth = (depth - 1).max(0),
            '-' if depth == 0 && bytes.get(idx + 1) == Some(&b'>') => {
                return Some((&text[..idx], &text[idx + 2..]));
            }
            _ => {}
        }
        prev = ch;
    }
    None
}

fn split_top_level_union_or_inter(text: &str) -> Option<Vec<(Option<char>, &str)>> {
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut prev = '\0';
    let mut start = 0usize;
    let mut pending_op = None;
    for (idx, ch) in text.char_indices() {
        match ch {
            '(' | '{' | '[' | '<' => depth += 1,
            ')' | '}' | ']' => {
                depth -= 1;
                if depth < 0 {
                    return None;
                }
            }
            '>' if prev != '-' => {
                depth -= 1;
                if depth < 0 {
                    return None;
                }
            }
            '|' | '&' if depth == 0 => {
                if text.as_bytes().get(idx + 1) == Some(&(ch as u8)) {
                    return None;
                }
                parts.push((pending_op, &text[start..idx]));
                pending_op = Some(ch);
                start = idx + 1;
            }
            _ => {}
        }
        prev = ch;
    }
    parts.push((pending_op, &text[start..]));
    Some(parts)
}

fn split_top_level_delims<'a>(text: &'a str, delims: &[char]) -> Option<Vec<&'a str>> {
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut prev = '\0';
    let mut start = 0usize;
    for (idx, ch) in text.char_indices() {
        match ch {
            '(' | '{' | '[' | '<' => depth += 1,
            ')' | '}' | ']' => {
                depth -= 1;
                if depth < 0 {
                    return None;
                }
            }
            '>' if prev != '-' => {
                depth -= 1;
                if depth < 0 {
                    return None;
                }
            }
            _ if depth == 0 && delims.contains(&ch) => {
                parts.push(&text[start..idx]);
                start = idx + 1;
            }
            _ => {}
        }
        prev = ch;
    }
    parts.push(&text[start..]);
    Some(parts)
}

fn split_top_level_commas(text: &str) -> Option<Vec<&str>> {
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut prev = '\0';
    let mut start = 0usize;
    for (idx, ch) in text.char_indices() {
        match ch {
            '(' | '{' | '[' | '<' => depth += 1,
            ')' | '}' | ']' => {
                depth -= 1;
                if depth < 0 {
                    return None;
                }
            }
            '>' if prev != '-' => {
                depth -= 1;
                if depth < 0 {
                    return None;
                }
            }
            ',' if depth == 0 => {
                parts.push(&text[start..idx]);
                start = idx + 1;
            }
            _ => {}
        }
        prev = ch;
    }
    if depth != 0 {
        return None;
    }
    parts.push(&text[start..]);
    Some(parts)
}

fn parse_one_param(seg: &str) -> Option<(String, Option<String>)> {
    let seg = seg.trim();
    let without_default = seg.split_once('=').map_or(seg, |(lhs, _)| lhs.trim());
    if let Some((pname, pty)) = without_default.split_once(':') {
        let pname = pname.trim();
        let pty = pty.trim();
        if !valid_identifier(pname) || pty.starts_with(':') {
            return None;
        }
        Some((pname.to_owned(), (!pty.is_empty()).then(|| pty.to_owned())))
    } else {
        valid_identifier(without_default).then(|| (without_default.to_owned(), None))
    }
}

fn parse_completed_params(params_str: &str) -> Option<Vec<(String, Option<String>)>> {
    if params_str.trim().is_empty() {
        return Some(Vec::new());
    }
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for seg in split_top_level_commas(params_str)? {
        let (pname, pty) = parse_one_param(seg)?;
        if pname == "self" || !seen.insert(pname.clone()) {
            return None;
        }
        out.push((pname, pty));
    }
    Some(out)
}

/// The start of a statement in a function body: nothing open, and the line
/// above does not continue onto this one.
fn statement_start(state: &LineState) -> bool {
    if state.brackets != 0 {
        return false;
    }
    let previous = state.previous.trim();
    // A Luau attribute on the line above waits for a function.
    if previous.starts_with('@') {
        return false;
    }
    let first = previous.split([' ', '\t', '(']).next().unwrap_or("");
    // After `return` nothing may follow in the block; directly under `match`
    // only `case` may stand.
    if matches!(first, "return" | "break" | "continue" | "match") {
        return false;
    }
    let last_word: String = previous
        .chars()
        .rev()
        .take_while(|ch| ch.is_alphanumeric() || *ch == '_')
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    if matches!(
        last_word.as_str(),
        "and"
            | "or"
            | "not"
            | "local"
            | "return"
            | "function"
            | "in"
            | "until"
            | "if"
            | "elseif"
            | "while"
            | "for"
    ) {
        return false;
    }
    !previous.ends_with([
        ',', '=', '+', '-', '*', '/', '%', '^', '<', '>', '~', '.', ':', '(', '{', '[', '#', '&',
        '|', '\\',
    ])
}

/// Where a value may start on a line of a function body: after an operator,
/// an opening bracket, a comma, or a word that takes an expression. Not
/// where a name is declared (`local a, b`, the names of a `for`, the
/// parameters of a function), and not after `.` or `:`.
fn value_start(before: &str, glued: bool) -> bool {
    let first = before
        .split(|ch: char| !(ch.is_alphanumeric() || ch == '_'))
        .next()
        .unwrap_or("");
    let words: Vec<&str> = before
        .split(|ch: char| !(ch.is_alphanumeric() || ch == '_'))
        .filter(|word| !word.is_empty())
        .collect();
    if words.contains(&"function") {
        return false;
    }
    // A line that starts like a declaration or an annotation is not a
    // statement, whatever follows on it.
    if before.starts_with('@')
        || matches!(
            first,
            "has"
                | "var"
                | "signal"
                | "func"
                | "on"
                | "private"
                | "static"
                | "reactive"
                | "override"
                | "requires"
                | "className"
                | "extends"
                | "use"
                | "implements"
                | "service"
                | "package"
                | "tags"
                | "tracked"
                | "dynamic"
                | "pooled"
                | "interface"
                | "enum"
                | "struct"
                | "type"
                | "export"
                | "const"
        )
    {
        return false;
    }
    if matches!(first, "local" | "const" | "for") && !before.contains('=') && !words.contains(&"in")
    {
        return false;
    }
    if before.ends_with("..") {
        return true;
    }
    if before.ends_with([
        '=', '(', ',', '+', '-', '*', '/', '%', '^', '<', '>', '{', '[', '#',
    ]) {
        return true;
    }
    let last: String = before
        .chars()
        .rev()
        .take_while(|ch| ch.is_alphanumeric() || *ch == '_')
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    !glued
        && matches!(
            last.as_str(),
            "return" | "if" | "elseif" | "while" | "until" | "and" | "or" | "not" | "in" | "match"
        )
}

/// Whether the compiler knows `name` as a global in a function body (the
/// names that are never MINT0320 "unknown name").
pub fn known_global(name: &str) -> bool {
    crate::codegen::known_globals()
        .iter()
        .any(|known| known == name)
}

fn starts_new_member_decl(code_line: &str) -> bool {
    let trimmed = code_line.trim_start();
    if trimmed.starts_with('@') {
        return true;
    }
    let first = trimmed
        .split(|ch: char| !(ch.is_alphanumeric() || ch == '_'))
        .next()
        .unwrap_or("");
    matches!(
        first,
        "var"
            | "func"
            | "signal"
            | "on"
            | "has"
            | "requires"
            | "type"
            | "export"
            | "private"
            | "static"
            | "override"
            | "reactive"
    )
}

const MODIFIERS: [&str; 4] = ["private", "static", "override", "reactive"];

/// Completion at a position, from Mint's own index. `None` when the context
/// is not one this module knows; `Some` with no items when it is known and
/// nothing fits.
pub fn complete(request: &Request<'_>) -> Option<Answer> {
    let lines: Vec<&str> = request.text.split('\n').collect();
    let raw = lines.get(request.line.checked_sub(1)?)?;
    let chars: Vec<char> = raw.chars().collect();
    let cursor = request.column.checked_sub(1)?;
    if cursor > chars.len() {
        return None;
    }
    let prefix: String = chars[..cursor].iter().collect();
    let suffix: String = chars[cursor..].iter().collect();
    let suffix_word_len = chars[cursor..]
        .iter()
        .take_while(|ch| ch.is_alphanumeric() || **ch == '_')
        .count();
    let mid_word = suffix_word_len > 0;
    let suffix_trimmed = suffix.trim();
    let suffix_after_word: String = chars[cursor + suffix_word_len..].iter().collect();
    let suffix_after_word_code = code(&suffix_after_word);
    // `Instance.new("...")` / `Instance.new('...')` creatable Roblox class names.
    if !prefix.contains("--")
        && let Some((str_start, str_end)) = instance_new_string_span(&chars, cursor)
    {
        let items = instance_classes()
            .iter()
            .map(|cls| item(cls, ItemKind::Class, "Roblox Instance class"))
            .collect();
        return Some(Answer {
            start: str_start,
            end: str_end,
            items,
        });
    }
    // In a comment or a string.
    if prefix.contains("--")
        || prefix
            .chars()
            .filter(|ch| matches!(ch, '"' | '\'' | '`'))
            .count()
            % 2
            == 1
    {
        return None;
    }
    let word_length = prefix
        .chars()
        .rev()
        .take_while(|ch| ch.is_alphanumeric() || *ch == '_')
        .count();
    let start = cursor - word_length + 1;
    let word_end = cursor + 1;
    let type_end = cursor + suffix_word_len + 1;
    let typed: String = chars[cursor - word_length..cursor].iter().collect();
    if typed.chars().next().is_some_and(|ch| ch.is_ascii_digit()) {
        return None;
    }
    let before: String = chars[..cursor - word_length].iter().collect();
    let glued = before.chars().last().is_some_and(|ch| {
        // A comma and a `{` leave the position open for the next name of a
        // list, so they do not glue.
        !ch.is_whitespace() && ch != ',' && ch != '{'
    });
    let before = before.trim();

    // The file without the line being typed: what the cursor's line is
    // depends on the lines around it, not on its own half-written text.
    let cur_idx = request.line - 1;
    let mut blanked = String::with_capacity(request.text.len());
    for (index, line) in lines.iter().enumerate() {
        if index > 0 {
            blanked.push('\n');
        }
        if index != cur_idx {
            blanked.push_str(line);
        }
    }
    let me = summarise(
        &blanked,
        request.stem,
        request.default_side,
        request.plugins,
    );
    if me.kind == FileKind::Enum {
        return None;
    }
    let state = me.lines.get(cur_idx)?.clone();
    let type_answer = |items: Vec<Item>| {
        Some(Answer {
            start,
            end: type_end,
            items,
        })
    };
    let answer = |items: Vec<Item>| {
        Some(Answer {
            start,
            end: word_end,
            items,
        })
    };

    if matches!(me.kind, FileKind::Struct | FileKind::Interface) {
        if !state.special_inside {
            return None;
        }
        let kind = me.kind;
        let world = World {
            me,
            others: request
                .files
                .iter()
                .map(|file| summarise(file.text, file.stem, request.default_side, request.plugins))
                .collect(),
            plugins: request.plugins,
            packages: request.packages,
        };
        let items = if kind == FileKind::Struct {
            world
                .struct_field_type_items(before, suffix_after_word_code)
                .or_else(|| {
                    world.struct_default_expr_items(before, suffix_after_word_code, &lines, cur_idx)
                })
        } else {
            world.interface_member_type_items(before, suffix_after_word_code)
        };
        return items.and_then(type_answer);
    }

    if me.contradiction && state.depth == 0 {
        return None;
    }
    let header_below = me.lines[request.line..]
        .iter()
        .any(|line| line.class == LineClass::Header || line.late_header);
    let unindented_new_decl = !raw.starts_with([' ', '\t']) && starts_new_member_decl(before);
    let in_multiline_decl = state.depth == 0
        && !state.headers_open
        && state.header_block.is_none()
        && !unindented_new_decl
        && (state.sig_open
            || state.top_brackets > 0
            || (state.prev_continues && !starts_new_member_decl(before)));
    let alone = me.significant == 0;
    let header_ok = state.headers_open && !in_multiline_decl;
    let member_ok = state.depth == 0 && !header_below && !in_multiline_decl;
    let body = state.depth > 0;
    let others: Vec<Summary<'_>> = request
        .files
        .iter()
        .map(|file| summarise(file.text, file.stem, request.default_side, request.plugins))
        .collect();
    let world = World {
        me,
        others,
        plugins: request.plugins,
        packages: request.packages,
    };

    if body {
        if statement_start(&state)
            && let Some(items) = world.local_type_items(before, suffix_after_word_code)
        {
            return type_answer(items);
        }
        if let Some(items) = world.cast_type_items(before, suffix_after_word_code) {
            return type_answer(items);
        }
        let declaration = (0..request.line - 1)
            .rev()
            .find(|index| {
                world
                    .me
                    .lines
                    .get(*index)
                    .is_some_and(|line| line.depth == 0 && !line.sig_open)
            })
            .and_then(|index| lines.get(index))
            .map_or("", |line| code(line));
        let in_static = declaration
            .split(|ch: char| !(ch.is_alphanumeric() || ch == '_'))
            .any(|word| word == "static");
        if valid_type_suffix(suffix_after_word_code, false) {
            if let Some(items) = world.receiver_member_items(before, false, !in_static) {
                return type_answer(items);
            }
            if !glued
                && before
                    .strip_suffix("is")
                    .is_some_and(|h| h.ends_with([' ', '\t', ')']))
            {
                return type_answer(world.is_target_items());
            }
            if before.strip_suffix("replicate(").is_some_and(|h| {
                h.is_empty()
                    || !h
                        .chars()
                        .next_back()
                        .is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '.' || c == ':')
            }) && let Some(items) = world.replicate_field_items()
            {
                return type_answer(items);
            }
            if !glued
                && (before == "case"
                    || before
                        .strip_prefix("case")
                        .is_some_and(|s| s.starts_with([' ', '\t'])))
                && let Some(items) = world.match_case_items(before, &lines, cur_idx)
            {
                return type_answer(items);
            }
        }
        if mid_word || !suffix_trimmed.is_empty() {
            return None;
        }
        let statement = before.is_empty() && statement_start(&state);
        let mut items: Vec<Item> = vec![];
        // Statement keywords, at the start of a statement.
        if statement {
            items.extend(
                [
                    ("local", "a local variable"),
                    ("if", "if ... then ... end"),
                    ("for", "for ... do ... end"),
                    ("while", "while ... do ... end"),
                    ("repeat", "repeat ... until"),
                ]
                .into_iter()
                .map(|(label, detail)| item(label, ItemKind::Keyword, detail)),
            );
        }
        // The class's own members, where a name is used: Mint writes them
        // without `self`, so no Luau tool knows them as names.
        if statement || value_start(before, glued) {
            for candidate in world.body_names(declaration) {
                if !items
                    .iter()
                    .any(|existing| existing.label == candidate.label)
                {
                    items.push(candidate);
                }
            }
            for (local_name, tag) in file_locals_above(&lines, &world.me.lines, cur_idx) {
                if !items.iter().any(|existing| existing.label == local_name) {
                    items.push(item(
                        &local_name,
                        ItemKind::Field,
                        format!("{tag} {local_name}"),
                    ));
                }
            }
        } else if !statement {
            return None;
        }
        return answer(items);
    }

    // Multi-line member type annotations (`var name:\n    |`, `var pos: {\n    x: |\n}`,
    // `func move(\n    position: |\n)`).
    if in_multiline_decl && !header_below {
        let mut decl_idx = cur_idx;
        while decl_idx > 0 {
            let prev_idx = decl_idx - 1;
            let prev_state = &world.me.lines[prev_idx];
            if prev_state.class == LineClass::Blank {
                decl_idx = prev_idx;
                continue;
            }
            decl_idx = prev_idx;
            if !prev_state.sig_open && prev_state.top_brackets == 0 && !prev_state.prev_continues {
                break;
            }
        }
        if world
            .me
            .lines
            .get(decl_idx)
            .is_some_and(|s| s.class == LineClass::Member)
        {
            let mut joined_before = String::new();
            for line in &lines[decl_idx..cur_idx] {
                let piece = code(line);
                if !piece.is_empty() {
                    if !joined_before.is_empty() {
                        joined_before.push(' ');
                    }
                    joined_before.push_str(piece);
                }
            }
            if !before.is_empty() {
                if !joined_before.is_empty() {
                    joined_before.push(' ');
                }
                joined_before.push_str(before);
            }
            let mut joined_suffix = suffix_after_word_code.to_owned();
            for line in lines.iter().skip(request.line).take(8) {
                let piece = code(line);
                if !piece.is_empty() {
                    if !joined_suffix.is_empty() {
                        joined_suffix.push(' ');
                    }
                    joined_suffix.push_str(piece);
                }
            }
            let mut decl_blanked = String::with_capacity(request.text.len());
            for (index, line) in lines.iter().enumerate() {
                if index > 0 {
                    decl_blanked.push('\n');
                }
                if !(decl_idx..=cur_idx).contains(&index) {
                    decl_blanked.push_str(line);
                }
            }
            let me_decl = summarise(
                &decl_blanked,
                request.stem,
                request.default_side,
                request.plugins,
            );
            if let Some(decl_state) = me_decl.lines.get(decl_idx).cloned() {
                let decl_world = World {
                    me: me_decl,
                    others: world.others,
                    plugins: request.plugins,
                    packages: request.packages,
                };
                if let Some(items) = decl_world.member_type_or_luau_items(
                    &decl_state,
                    &joined_before,
                    false,
                    &joined_suffix,
                    mid_word,
                ) {
                    return type_answer(items);
                }
                if let Some(items) = decl_world.outside_decl_expr_items(
                    &decl_state,
                    &joined_before,
                    &joined_suffix,
                    &lines,
                    cur_idx,
                ) {
                    return type_answer(items);
                }
            }
            return None;
        }
    }

    // The names of a list as far as it is written: `A, B,` means the
    // complete names A and B. An empty string means an empty list; a
    // string without a trailing comma means the list is not finished.
    let listed = |rest: &str| -> Option<Vec<String>> {
        if rest.is_empty() {
            return Some(vec![]);
        }
        let inner = rest.strip_suffix(',')?;
        let names: Vec<&str> = inner.split(',').map(str::trim).collect();
        names
            .iter()
            .all(|name| valid_identifier(name))
            .then(|| names.into_iter().map(str::to_owned).collect())
    };

    // A line in a `service { ... }` or `package { ... }` block: a
    // comma-separated list of names, and nothing else. The line the cursor
    // is on may itself open a block, which the lines above cannot say.
    let opening = ["service", "package"].into_iter().find(|kind| {
        before
            .strip_prefix(kind)
            .is_some_and(|rest| rest.trim_start().starts_with('{'))
    });
    if let Some(kind) = state.header_block.or(opening) {
        if mid_word || !suffix_trimmed.is_empty() || !header_ok {
            return None;
        }
        let written = before
            .strip_prefix(kind)
            .map(str::trim)
            .map_or(before, |rest| {
                rest.strip_prefix('{').map_or(rest, str::trim)
            });
        let known = listed(written)?;
        return answer(world.name_items(kind, &known)?);
    }

    if member_ok
        && let Some(items) =
            world.member_type_or_luau_items(&state, before, glued, suffix_after_word_code, mid_word)
    {
        return type_answer(items);
    }
    if member_ok
        && let Some(items) =
            world.outside_decl_expr_items(&state, before, suffix_after_word_code, &lines, cur_idx)
    {
        return type_answer(items);
    }
    if (header_ok || member_ok)
        && state.pending.is_empty()
        && valid_type_suffix(suffix_after_word_code, true)
        && let Some(items) =
            world.annotation_arg_items(before, &lines, cur_idx, header_ok, member_ok)
    {
        return type_answer(items);
    }
    if mid_word || !suffix_trimmed.is_empty() {
        return None;
    }

    // `@name`
    if before == "@" {
        if !state.pending.is_empty() {
            return None;
        }
        let mut items = vec![];
        if header_ok {
            items.extend(world.header_annotations());
        }
        if member_ok {
            for candidate in world.member_annotations() {
                if !items
                    .iter()
                    .any(|known: &Item| known.label == candidate.label)
                {
                    items.push(candidate);
                }
            }
        }
        return answer(items);
    }
    if before == "@bind(" {
        if !header_ok || !state.pending.is_empty() || !world.bind_fits() {
            return None;
        }
        return answer(world.bind_targets());
    }
    // Everything else starts with a word that is complete.
    if glued {
        return None;
    }

    // The start of a line.
    if before.is_empty() {
        let mut items = vec![];
        if !state.pending.is_empty() {
            if !member_ok {
                return None;
            }
            return answer(world.after(&state.pending, &[], state.pending_remote_to)?);
        }
        if header_ok {
            items.extend(world.header_keywords(alone));
        }
        if member_ok {
            items.extend(world.member_keywords());
        }
        return answer(items);
    }

    // Header lines.
    let (first, rest) = match before.split_once([' ', '\t']) {
        Some((first, rest)) => (first, rest.trim()),
        None => (before, ""),
    };
    if state.pending.is_empty() && header_ok {
        match first {
            "extends" if rest.is_empty() => return answer(world.extends_targets()),
            "className" if rest.is_empty() && !world.me.keys.contains("className") => {
                let free = valid_identifier(request.stem)
                    && !world
                        .others
                        .iter()
                        .any(|other| other.declared.as_deref() == Some(request.stem));
                return answer(if free {
                    vec![item(request.stem, ItemKind::Class, "the file's name")]
                } else {
                    vec![]
                });
            }
            // The names already on the line must be ones that fit, or the
            // line is not one this module can continue.
            "use" if !world.me.keys.contains("use") => {
                let known = listed(rest)?;
                let fitting = world.use_targets(&[]);
                if !known
                    .iter()
                    .all(|name| fitting.iter().any(|item| item.label == *name))
                {
                    return None;
                }
                return answer(world.use_targets(&known));
            }
            "implements" if !world.me.keys.contains("implements") => {
                let known = listed(rest)?;
                let fitting = world.implements_targets(&[]);
                if !known
                    .iter()
                    .all(|name| fitting.iter().any(|item| item.label == *name))
                {
                    return None;
                }
                return answer(world.implements_targets(&known));
            }
            // Several service and package declarations in one class are
            // legal; the names already declared (here or on another line,
            // this line's own names being charged to `known`) are not
            // offered again.
            "service" => {
                let known = listed(rest)?;
                return answer(world.name_items("service", &known)?);
            }
            "package" => {
                let known = listed(rest)?;
                return answer(world.name_items("package", &known)?);
            }
            _ => {}
        }
    }
    if !member_ok {
        return None;
    }

    // Members.
    if state.pending.is_empty() {
        if before == "on" {
            return answer(world.on_targets());
        }
        if first == "on"
            && rest.contains('(')
            && let Some(items) = world.on_order_items(rest, glued)
        {
            return answer(items);
        }
        if before == "override func" {
            return answer(world.override_targets());
        }
        if before == "requires" && world.me.kind == FileKind::Component {
            return answer(vec![
                item(
                    "var",
                    ItemKind::Keyword,
                    "require a field on the host class",
                ),
                item(
                    "func",
                    ItemKind::Keyword,
                    "require a method on the host class",
                ),
            ]);
        }
        if first == "has" {
            // `has field :=` and `has field := Class.new(...) [| | delegates A,]`
            let (field, value) = rest.split_once(":=")?;
            if !valid_identifier(field.trim()) || world.me.kind != FileKind::Class {
                return None;
            }
            let value = value.trim();
            if value.is_empty() {
                return answer(world.has_targets());
            }
            let class: String = value
                .chars()
                .take_while(|ch| ch.is_alphanumeric() || *ch == '_')
                .collect();
            let after_cls = value[class.len()..].strip_prefix('.')?;
            let ctor_len = after_cls
                .chars()
                .take_while(|ch| ch.is_alphanumeric() || *ch == '_')
                .count();
            if ctor_len == 0 {
                return None;
            }
            let call = &after_cls[ctor_len..];
            if !call.starts_with('(') {
                return None;
            }
            let arguments = salvage::paren_group(call, 0);
            let tail = call.get(arguments.len() + 2..)?.trim();
            if tail.is_empty() {
                if !world.delegate_targets(&class, &[]).is_empty() {
                    return answer(vec![item(
                        "delegates",
                        ItemKind::Keyword,
                        "forward methods from the owned object",
                    )]);
                }
                return None;
            }
            let names = tail.strip_prefix("delegates")?;
            if !names.is_empty() && !names.starts_with([' ', '\t']) {
                return None;
            }
            let known = listed(names.trim())?;
            let fitting = world.delegate_targets(&class, &[]);
            let mut seen = BTreeSet::new();
            if !known
                .iter()
                .all(|name| seen.insert(name) && fitting.iter().any(|item| item.label == *name))
            {
                return None;
            }
            return answer(world.delegate_targets(&class, &known));
        }
    }

    // Annotations and modifiers, each complete, then the next word.
    let (after_annotations, same_line) = salvage::strip_annotations(before);
    if before.starts_with('@') && same_line.is_empty() {
        return None;
    }
    let mut annotations = state.pending.clone();
    annotations.extend(same_line);
    let modifiers: Vec<&str> = after_annotations.split_whitespace().collect();
    if !modifiers.iter().all(|word| MODIFIERS.contains(word)) {
        return None;
    }
    let remote_to = state.pending_remote_to || before.contains("@remote(");
    answer(world.after(&annotations, &modifiers, remote_to)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(text: &str, files: &[(&str, &str)]) -> Option<Vec<String>> {
        labels_with(text, files, &[])
    }

    fn labels_with(
        text: &str,
        files: &[(&str, &str)],
        packages: &[PackageAlias],
    ) -> Option<Vec<String>> {
        // `|` marks the cursor.
        let at = text.find('|').expect("a cursor");
        let clean = format!("{}{}", &text[..at], &text[at + 1..]);
        let line = text[..at].matches('\n').count() + 1;
        let column = text[..at].rsplit('\n').next().unwrap_or("").chars().count() + 1;
        let files: Vec<File<'_>> = files
            .iter()
            .map(|(stem, text)| File { stem, text })
            .collect();
        let plugins = PluginSet::load(std::path::Path::new("."), &["replication".to_owned()])
            .expect("the built-in plugin");
        complete(&Request {
            text: &clean,
            stem: "Probe",
            line,
            column,
            default_side: Some(Side::Shared),
            files: &files,
            plugins: &plugins,
            packages,
        })
        .map(|answer| answer.items.into_iter().map(|item| item.label).collect())
    }

    fn shared(alias: &str) -> PackageAlias {
        PackageAlias {
            alias: alias.to_owned(),
            server: false,
        }
    }

    fn server_only(alias: &str) -> PackageAlias {
        PackageAlias {
            alias: alias.to_owned(),
            server: true,
        }
    }

    #[test]
    fn an_empty_file_offers_what_a_file_can_start_with() {
        let found = labels("|", &[]).unwrap();
        for expected in [
            "className",
            "service",
            "package",
            "tags",
            "enum",
            "struct",
            "interface",
            "var",
            "func",
            "signal",
            "on",
        ] {
            assert!(
                found.iter().any(|label| label == expected),
                "{expected} is missing from {found:?}"
            );
        }
        assert!(
            !found
                .iter()
                .any(|label| label == "requires" || label == "override" || label == "local")
        );
    }

    #[test]
    fn header_keywords_stop_where_the_members_start() {
        let found = labels("className Probe\nvar a: number = 1\n|", &[]).unwrap();
        assert!(found.contains(&"var".to_owned()));
        assert!(!found.contains(&"tags".to_owned()), "{found:?}");
        // Above a header line only header keywords fit.
        let found = labels("|\nclassName Probe\n", &[]).unwrap();
        assert!(found.contains(&"tags".to_owned()));
        assert!(!found.contains(&"var".to_owned()), "{found:?}");
        assert!(!found.contains(&"className".to_owned()), "{found:?}");
    }

    #[test]
    fn a_function_body_offers_statement_keywords_only_at_a_statement_and_names_where_a_value_begins()
     {
        // At a statement: the keywords, then the names of the class and the
        // project (what luau-lsp adds comes through `mint lsp`).
        let found = labels("className Probe\nfunc F()\n    |\nend\n", &[]).unwrap();
        assert_eq!(
            found,
            ["local", "if", "for", "while", "repeat", "F", "Probe"]
        );
        assert_eq!(
            labels(
                "className Probe\nfunc F()\n    local t = {\n        |\n    }\nend\n",
                &[]
            ),
            None
        );
        assert_eq!(
            labels("className Probe\nfunc F()\n    return 1\n    |\nend\n", &[]),
            None
        );
        assert_eq!(
            labels(
                "className Probe\nfunc F()\n    local a = 1 +\n    |\nend\n",
                &[]
            ),
            None
        );
        // Where a value begins: the names, no statement keyword.
        assert_eq!(
            labels("className Probe\nfunc F()\n    local a = |\nend\n", &[]).unwrap(),
            ["F", "Probe"]
        );
    }

    #[test]
    fn modifiers_follow_the_order_the_compiler_accepts() {
        let source = |line: &str| format!("className Probe\n{line}|\n");
        assert_eq!(
            labels(&source("private "), &[]).unwrap(),
            ["var", "static", "reactive", "func"]
        );
        assert_eq!(labels(&source("private static "), &[]).unwrap(), ["var"]);
        assert_eq!(labels(&source("static "), &[]).unwrap(), ["var", "func"]);
        assert_eq!(labels(&source("reactive "), &[]).unwrap(), ["var"]);
        assert_eq!(labels(&source("reactive private "), &[]), None);
        assert_eq!(
            labels(&source("override "), &[]),
            None,
            "no parent, nothing to override"
        );
        assert_eq!(
            labels(&source("@ready "), &[]).unwrap(),
            ["var", "private", "reactive"]
        );
        assert_eq!(
            labels(&source("@ready\n"), &[]).unwrap(),
            ["var", "private", "reactive"]
        );
        assert_eq!(
            labels(&source("@replicated "), &[]),
            None,
            "not a @server class"
        );
    }

    #[test]
    fn nothing_is_offered_where_the_context_is_not_known() {
        assert_eq!(labels("className Probe\nvar a: number = |\n", &[]), None);
        assert_eq!(
            labels("className Probe\nvar a: number = 1 -- no|\n", &[]),
            None
        );
        assert_eq!(labels("className Probe\nvar a: string = \"x|\n", &[]), None);
        assert_eq!(labels("className Probe\nfu|nc F()\nend\n", &[]), None);
        assert_eq!(labels("enum Probe\n    |\nend\n", &[]), None);
        assert_eq!(labels("interface Probe\n|\nend\n", &[]), None);
    }

    #[test]
    fn types_and_top_level_luau_constructs_are_offered() {
        let other = [("Enemy", "className Enemy\nvar hp: number = 1\n")];
        let top = labels("className Probe\n|\n", &other).unwrap();
        assert!(top.iter().any(|l| l == "type") && top.iter().any(|l| l == "export"));
        assert_eq!(
            labels("className Probe\nexport |\n", &other).unwrap(),
            ["type"]
        );
        for src in [
            "className Probe\nvar a: |\n",
            "className Probe\nfunc F(x: |)\nend\n",
            "className Probe\nfunc F(x: number): |\nend\n",
            "className Probe\ntype Pos = |\n",
            "className Probe\nexport type Pos = |\n",
            "className Probe\nfunc F()\n    local x: |\nend\n",
        ] {
            let found = labels(src, &other).unwrap();
            assert!(
                found.iter().any(|l| l == "number")
                    && found.iter().any(|l| l == "Enemy")
                    && found.iter().any(|l| l == "Vector3"),
                "missing expected types in `{src}`"
            );
        }
    }

    /// Every position of awkward texts, and positions outside them, give an
    /// answer or `None`; nothing indexes out of a line.
    #[test]
    fn any_position_of_any_text_is_answered_without_a_panic() {
        let plugins = PluginSet::load(std::path::Path::new("."), &["replication".to_owned()])
            .expect("the built-in plugin");
        let texts = [
            "",
            "\n",
            "@",
            "@bind(",
            "@remote(to = \u{1F600}",
            "has é := Ünï.new(\"\u{1F600}\") delegates Ä, ",
            "has x := .new( delegates",
            "has := \nhas x :=\nhas x := Y.new",
            "className\nclassName \u{0}\nextends extends extends\n",
            "func F(\n    local t = {{{\n)))\nend end end\n",
            "@server\n@server\n@client @bind(X) @bind(X)\nclassName P\n@ready @replicated @remote\n",
            "enum\nstruct\ninterface\n",
            "on \non\toverride func\tprivate  static\t reactive ",
            "service A,,B, \nuse ,\nimplements , ,\n",
            "service {\n    Players,\n    \n}\n",
            "package {\n    Promise,\n}\n",
            "package { Promise,\n    Signal,\n}\nclassName P\n",
            "service {|}\npackage { A }\n",
            "className P\nfunc F()\n    match\n    match x\n    case\nend\n@\n",
            "\u{FEFF}className P\r\nvar a = \"\\\"\n-- \u{2028}\n",
        ];
        let files = [File {
            stem: "é",
            text: "className é\nhas x := é.new()\nextends é\n",
        }];
        let mut answered = 0;
        for text in texts {
            let lines = text.split('\n').count();
            for line in 0..=lines + 1 {
                let width = text
                    .split('\n')
                    .nth(line.saturating_sub(1))
                    .map_or(0, |line| line.chars().count());
                for column in 0..=width + 2 {
                    let answer = complete(&Request {
                        text,
                        stem: "P",
                        line,
                        column,
                        default_side: None,
                        files: &files,
                        plugins: &plugins,
                        packages: &[],
                    });
                    answered += usize::from(answer.is_some());
                }
            }
        }
        assert!(answered > 0, "some of these positions have a known context");
    }

    #[test]
    fn packages_offer_the_aliases_of_the_mapping_file() {
        let packages = [
            shared("Promise"),
            shared("Signal"),
            server_only("ServerOnly"),
        ];
        // A shared class: the shared aliases only.
        assert_eq!(
            labels_with("className Probe\npackage |\n", &[], &packages).unwrap(),
            ["Promise", "Signal"]
        );
        // A server class: the server realm aliases too.
        assert_eq!(
            labels_with("@server\nclassName Probe\npackage |\n", &[], &packages).unwrap(),
            ["Promise", "Signal", "ServerOnly"]
        );
        // After a comma, the aliases not listed are offered.
        assert_eq!(
            labels_with("className Probe\npackage Promise, |\n", &[], &packages).unwrap(),
            ["Signal"]
        );
        // After a comma directly, without a space: the same.
        assert_eq!(
            labels_with("className Probe\npackage Promise,|\n", &[], &packages).unwrap(),
            ["Signal"]
        );
        // A name that does not fit: the line is not one this module continues.
        assert_eq!(
            labels_with("className Probe\npackage ServerOnly, |\n", &[], &packages),
            None
        );
        // Several package declarations in one class are legal; a name
        // declared on another line is not offered again.
        assert_eq!(
            labels_with(
                "className Probe\npackage Promise\npackage |\n",
                &[],
                &packages
            )
            .unwrap(),
            ["Signal"]
        );
        // A complete name with no comma: nothing may follow it.
        assert_eq!(
            labels_with("className Probe\npackage Promise |\n", &[], &packages),
            None
        );
        // No mapping file: the context is known, and nothing is offered.
        assert_eq!(
            labels_with("className Probe\npackage |\n", &[], &[]),
            Some(vec![])
        );
    }

    #[test]
    fn blocks_offer_the_names_of_their_kind() {
        let packages = [
            shared("Promise"),
            shared("Signal"),
            server_only("ServerOnly"),
        ];
        // Every line of a block is a name position: the first line, a
        // blank line, a line after a comma.
        let found = labels_with("className Probe\nservice {\n    |\n}\n", &[], &[]).unwrap();
        assert!(found.contains(&"RunService".to_owned()), "{found:?}");
        assert!(found.contains(&"Players".to_owned()), "{found:?}");
        assert!(
            !found.contains(&"ServerStorage".to_owned()),
            "a shared class: {found:?}"
        );
        let found = labels_with(
            "className Probe\nservice {\n    RunService,\n    |\n}\n",
            &[],
            &[],
        )
        .unwrap();
        assert!(!found.contains(&"RunService".to_owned()), "{found:?}");
        assert!(found.contains(&"Players".to_owned()), "{found:?}");
        // A name declared in an earlier block of the same file is not
        // offered again.
        let found = labels_with(
            "className Probe\nservice {\n    Players,\n}\nservice {\n    |\n}\n",
            &[],
            &[],
        )
        .unwrap();
        assert!(!found.contains(&"Players".to_owned()), "{found:?}");
        // A service block never offers aliases; a package block never
        // offers services; no header keyword stands in a block.
        let found = labels_with("className Probe\npackage {\n    |\n}\n", &[], &packages).unwrap();
        assert_eq!(found, ["Promise", "Signal"]);
        let found = labels_with("className Probe\nservice {\n    |\n}\n", &[], &packages).unwrap();
        assert!(
            found
                .iter()
                .all(|name| !["Promise", "Signal", "className", "package"].contains(&name.as_str())),
            "{found:?}"
        );
        // Aliases declared on another line, or in an earlier block, are
        // not offered again.
        let found = labels_with(
            "className Probe\npackage Promise\npackage {\n    |\n}\n",
            &[],
            &packages,
        )
        .unwrap();
        assert_eq!(found, ["Signal"]);
        let found = labels_with(
            "className Probe\npackage {\n    Promise,\n}\npackage {\n    |\n}\n",
            &[],
            &packages,
        )
        .unwrap();
        assert_eq!(found, ["Signal"]);
        // After a comma, directly and with a space.
        let found = labels_with(
            "className Probe\npackage {\n    Promise,|\n}\n",
            &[],
            &packages,
        )
        .unwrap();
        assert_eq!(found, ["Signal"]);
        // A complete name with no comma: nothing may follow it.
        assert_eq!(
            labels_with(
                "className Probe\npackage {\n    Promise |\n}\n",
                &[],
                &packages
            ),
            None
        );
        // A blank line is a name position even after a name that does
        // not fit: whatever the other lines say, this line takes the rest.
        assert_eq!(
            labels_with(
                "className Probe\npackage {\n    Morpork,\n    |\n}\n",
                &[],
                &packages
            )
            .unwrap(),
            ["Promise", "Signal"]
        );
        // A name that does not fit on this line: it is not continued.
        assert_eq!(
            labels_with(
                "className Probe\npackage {\n    Morpork, |\n}\n",
                &[],
                &packages
            ),
            None
        );
        // The opening line carries names too.
        let found = labels_with("className Probe\nservice { RunService, |\n}\n", &[], &[]).unwrap();
        assert!(!found.contains(&"RunService".to_owned()), "{found:?}");
        assert!(found.contains(&"Players".to_owned()), "{found:?}");
        let found =
            labels_with("className Probe\npackage { Promise, |\n}\n", &[], &packages).unwrap();
        assert_eq!(found, ["Signal"]);
        // The closer line is not a name position.
        assert_eq!(
            labels_with("className Probe\nservice {\n    Players,\n}|\n", &[], &[]),
            None
        );
        // A server class may name the server realm inside a block.
        let found = labels_with(
            "@server\nclassName Probe\npackage {\n    |\n}\n",
            &[],
            &packages,
        )
        .unwrap();
        assert_eq!(found, ["Promise", "Signal", "ServerOnly"]);
        // No mapping file: the context is known, and nothing is offered.
        assert_eq!(
            labels_with("className Probe\npackage {\n    |\n}\n", &[], &[]),
            Some(vec![])
        );
    }

    #[test]
    fn blocks_offer_only_the_sides_services() {
        let found =
            labels_with("@server\nclassName Probe\nservice {\n    |\n}\n", &[], &[]).unwrap();
        assert!(found.contains(&"ServerStorage".to_owned()), "{found:?}");
        let found = labels_with("className Probe\nservice {\n    |\n}\n", &[], &[]).unwrap();
        assert!(!found.contains(&"ServerStorage".to_owned()), "{found:?}");
    }

    #[test]
    fn targets_are_filtered_to_the_kind_that_fits() {
        let files = [
            (
                "Plain",
                "className Plain\nvar hp: number = 1\nsignal Changed(value: number)\nfunc Act()\nend\n",
            ),
            (
                "Health",
                "extends Component\nclassName Health\nfunc Heal()\nend\n",
            ),
            (
                "Contract",
                "interface Contract\nfunc Method(): boolean\nend\n",
            ),
            ("State", "enum State\n    Idle\nend\n"),
            ("Sys", "@server\nextends System\nclassName Sys\n"),
            ("Unnamed", "var q: number = 1\n"),
        ];
        assert_eq!(
            labels("extends |\nclassName Probe\n", &files).unwrap(),
            ["Plain", "System", "Component"]
        );
        assert_eq!(
            labels("use |\nclassName Probe\n", &files).unwrap(),
            ["Health"]
        );
        assert_eq!(
            labels("implements |\nclassName Probe\n", &files).unwrap(),
            ["Contract"]
        );
        assert_eq!(
            labels("className Probe\nhas inv := |\n", &files).unwrap(),
            ["Plain"]
        );
        assert_eq!(
            labels(
                "className Probe\nhas inv := Plain.new() delegates |\n",
                &files
            )
            .unwrap(),
            ["Act"]
        );
        assert_eq!(
            labels(
                "className Probe\nfunc Act()\nend\nhas inv := Plain.new() delegates |\n",
                &files
            )
            .unwrap(),
            Vec::<String>::new()
        );
        let found = labels("extends Plain\nclassName Probe\non |\n", &files).unwrap();
        assert_eq!(found[0], "Changed");
        assert!(found.contains(&"Heartbeat".to_owned()));
        assert!(
            !found.contains(&"Shutdown".to_owned()),
            "a shared class has no Shutdown"
        );
        assert_eq!(
            labels("extends Plain\nclassName Probe\noverride func |\n", &files).unwrap(),
            ["Act"]
        );
        assert_eq!(labels("className |\n", &files).unwrap(), ["Probe"]);
    }
}
