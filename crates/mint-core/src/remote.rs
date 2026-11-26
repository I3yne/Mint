//! `@remote`: typed network calls between a `@server` and a `@client` class.
//!
//! This module owns the transport-independent model (the IR): parsing the
//! annotation and its arguments, enforcing the rules in the replication plan,
//! and serialising the result for the code generator. Generated Luau never
//! carries the numeric id, so adding a remote does not rewrite unrelated files
//! (D056).

use crate::{
    config::{Config, Side},
    diagnostics::{Diagnostic, Diagnostics, Result, Span},
    project::ProjectIndex,
    schema::MethodKind,
};
use serde::Serialize;
use std::path::Path;

/// Direction of a remote, decided by the class side.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Direction {
    ClientToServer,
    ServerToClient,
}

impl Direction {
    pub fn as_str(self) -> &'static str {
        match self {
            Direction::ClientToServer => "clientToServer",
            Direction::ServerToClient => "serverToClient",
        }
    }
}

/// Who receives a server-to-client call.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Target {
    Player,
    All,
    Except,
}

impl Target {
    pub fn as_str(self) -> &'static str {
        match self {
            Target::Player => "player",
            Target::All => "all",
            Target::Except => "except",
        }
    }
}

/// Event (fire and forget) or request (returns a value to the caller).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Event,
    Request,
}

/// The declared type of a parameter or return value.
///
/// Only these types cross the network; everything else is `MINT1004`. The shape
/// is deliberately close to the JSON form so the IR is the single description
/// the backend consumes.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum RemoteType {
    Number {
        #[serde(skip_serializing_if = "Option::is_none")]
        min: Option<f64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        max: Option<f64>,
    },
    String {
        #[serde(rename = "maxLen")]
        max_len: usize,
    },
    Boolean,
    Vector2,
    Vector3,
    CFrame,
    Color3,
    /// A Mint `enum`; `values` are the member names in declaration order.
    Enum {
        name: String,
        values: Vec<String>,
        /// Output folder of the data module below the shared root, e.g.
        /// `shared`. Empty when it sits at the root.
        #[serde(skip_serializing_if = "String::is_empty", default)]
        dir: String,
    },
    /// A Mint `struct`; field order is declaration order.
    Struct {
        name: String,
        fields: Vec<RemoteField>,
        #[serde(skip_serializing_if = "String::is_empty", default)]
        dir: String,
    },
    Optional {
        value: Box<RemoteType>,
    },
    Array {
        value: Box<RemoteType>,
        #[serde(rename = "maxCount")]
        max_count: usize,
    },
    /// A literal union such as `"a" | "b"` or `1 | 2`.
    LiteralUnion {
        strings: Vec<String>,
        numbers: Vec<f64>,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct RemoteField {
    pub name: String,
    #[serde(rename = "type")]
    pub type_name: RemoteType,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct RemoteParam {
    pub name: String,
    #[serde(rename = "type")]
    pub type_name: RemoteType,
    /// Index of this parameter among the *sent* parameters, used by the runtime
    /// to report which argument failed validation.
    #[serde(rename = "sentIndex")]
    pub sent_index: usize,
    /// Whether the author set an explicit bound with `@remote(param.maxLen = n)`
    /// or `param.maxCount`. The resolved type cannot say: an unset string falls
    /// back to `remoteMaxString`, which is indistinguishable from writing that
    /// number out. `MINT1101` is what makes the difference visible.
    #[serde(default)]
    pub limited: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Remote {
    /// Sorted index of `qualified_name`. Lives only in the IR file and the
    /// schema, never in generated Luau (D056).
    pub id: usize,
    pub qualified_name: String,
    pub class: String,
    pub file: String,
    /// Project-relative source directory below `src`, e.g. `shop`. Only decides
    /// where the facade lives, never how it behaves.
    #[serde(skip)]
    pub dir: String,
    pub line: usize,
    pub direction: Direction,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<Target>,
    pub kind: Kind,
    pub reliable: bool,
    /// Parameters as the *transport* sees them: never includes the
    /// client-to-server `player`, and never includes a server-to-client target.
    pub params: Vec<RemoteParam>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub returns: Option<RemoteType>,
    pub rate: f64,
    pub window: f64,
    pub timeout: f64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteManifest {
    pub ir_version: u32,
    pub remotes: Vec<Remote>,
}

impl RemoteManifest {
    pub fn empty() -> Self {
        Self {
            ir_version: 1,
            remotes: Vec::new(),
        }
    }
    pub fn is_empty(&self) -> bool {
        self.remotes.is_empty()
    }
    pub fn to_json(&self) -> String {
        let mut text = serde_json::to_string_pretty(self).unwrap_or_else(|_| "{}".into());
        text.push('\n');
        text
    }
    /// Remotes whose handler lives on `side`.
    pub fn handlers_on(&self, server: bool) -> impl Iterator<Item = &Remote> {
        self.remotes
            .iter()
            .filter(move |remote| server == (remote.direction == Direction::ClientToServer))
    }
    pub fn for_class<'a>(&'a self, class: &'a str) -> impl Iterator<Item = &'a Remote> {
        self.remotes.iter().filter(move |r| r.class == class)
    }
}

/// Defaults and limits from `mint.config`.
#[derive(Clone, Debug)]
pub struct RemoteConfig {
    pub rate: f64,
    pub window: f64,
    pub max_string: usize,
    pub max_array: usize,
    pub timeout: f64,
    /// The ReplicatedStorage folder the runtime creates and looks up. It is a
    /// runtime setting rather than a generated constant, so a game can move the
    /// remotes without a rebuild: the loader calls `Net.setFolderName`.
    pub folder: String,
}

impl RemoteConfig {
    pub fn from_config(config: &Config) -> Self {
        Self {
            rate: config.remote_rate,
            window: config.remote_window,
            max_string: config.remote_max_string,
            max_array: config.remote_max_array,
            folder: config.remote_folder.clone(),
            timeout: config.remote_timeout,
        }
    }
}

fn err(
    path: &Path,
    source: &str,
    span: Span,
    code: &'static str,
    message: impl Into<String>,
    fix: &str,
) -> Diagnostics {
    Diagnostic::error(code, path, source, span, message, fix).into()
}

// ---------------------------------------------------------------------------
// Annotation arguments
// ---------------------------------------------------------------------------

/// The parsed form of `@remote(...)`.
#[derive(Clone, Debug, Default)]
pub struct RemoteArgs {
    pub to: Option<(Target, Span)>,
    pub reliable: Option<(bool, Span)>,
    pub rate: Option<(f64, Span)>,
    pub window: Option<(f64, Span)>,
    pub timeout: Option<(f64, Span)>,
    /// `<param>.min`, `<param>.max`, `<param>.maxLen`, `<param>.maxCount`
    pub limits: Vec<ParamLimit>,
}

#[derive(Clone, Debug)]
pub struct ParamLimit {
    pub param: String,
    pub kind: LimitKind,
    pub value: f64,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LimitKind {
    Min,
    Max,
    MaxLen,
    MaxCount,
}

/// Split `@remote(...)` arguments into `key = value` pairs.
///
/// The annotation parser already proved the text is a valid Luau table
/// constructor, so this is a shallow split on top-level commas and a single
/// top-level `=`; anything else is `MINT1006`.
fn split_args(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    let mut current = String::new();
    let push = |item: &str, out: &mut Vec<(String, String)>| {
        let item = item.trim();
        if let Some((key, value)) = item.split_once('=') {
            out.push((key.trim().to_owned(), value.trim().to_owned()));
        } else if !item.is_empty() {
            out.push((item.to_owned(), String::new()));
        }
    };
    for ch in text.chars() {
        match quote {
            Some(q) => {
                current.push(ch);
                if ch == q {
                    quote = None;
                }
            }
            None => match ch {
                '"' | '\'' => {
                    quote = Some(ch);
                    current.push(ch);
                }
                '{' | '(' | '[' => {
                    depth += 1;
                    current.push(ch);
                }
                '}' | ')' | ']' => {
                    depth -= 1;
                    current.push(ch);
                }
                ',' if depth == 0 => {
                    push(&current, &mut out);
                    current.clear();
                }
                _ => current.push(ch),
            },
        }
    }
    push(&current, &mut out);
    out
}

fn limit_kind(name: &str) -> Option<LimitKind> {
    match name {
        "min" => Some(LimitKind::Min),
        "max" => Some(LimitKind::Max),
        "maxLen" => Some(LimitKind::MaxLen),
        "maxCount" => Some(LimitKind::MaxCount),
        _ => None,
    }
}

fn number(value: &str) -> Option<f64> {
    value.trim().parse::<f64>().ok()
}

/// Parse and validate the arguments of one `@remote(...)` annotation.
///
/// `span` covers the annotation's argument list and is used for every error so
/// the reported position is the annotation the author has to edit.
pub fn parse_args(
    path: &Path,
    source: &str,
    raw: &str,
    span: Span,
    direction: Direction,
) -> Result<RemoteArgs> {
    let mut args = RemoteArgs::default();
    for (key, value) in split_args(raw) {
        match key.as_str() {
            "to" => {
                if direction == Direction::ClientToServer {
                    return Err(err(
                        path,
                        source,
                        span,
                        "MINT1009",
                        "`to` applies only to a server-to-client remote",
                        "remove `to`; a client-to-server remote always targets the server",
                    ));
                }
                let target = match value.as_str() {
                    "player" => Target::Player,
                    "all" => Target::All,
                    "except" => Target::Except,
                    other => {
                        return Err(err(
                            path,
                            source,
                            span,
                            "MINT1006",
                            format!("unknown `to` value `{other}`"),
                            "use to = player, all or except",
                        ));
                    }
                };
                if args.to.is_some() {
                    return Err(err(
                        path,
                        source,
                        span,
                        "MINT1006",
                        "`to` is given more than once",
                        "keep one `to` argument",
                    ));
                }
                args.to = Some((target, span.clone()));
            }
            "reliable" => {
                let value = match value.as_str() {
                    "true" => true,
                    "false" => false,
                    other => {
                        return Err(err(
                            path,
                            source,
                            span,
                            "MINT1006",
                            format!("`reliable` must be true or false, not `{other}`"),
                            "write reliable = true or reliable = false",
                        ));
                    }
                };
                args.reliable = Some((value, span.clone()));
            }
            "rate" | "window" | "timeout" => {
                let Some(value) = number(&value) else {
                    return Err(err(
                        path,
                        source,
                        span,
                        "MINT1006",
                        format!("`{key}` needs a number"),
                        "write a positive number of seconds or calls",
                    ));
                };
                if !(value.is_finite() && value > 0.0) {
                    return Err(err(
                        path,
                        source,
                        span,
                        "MINT1006",
                        format!("`{key}` must be a positive, finite number"),
                        "write a positive number of seconds or calls",
                    ));
                }
                match key.as_str() {
                    "rate" => args.rate = Some((value, span.clone())),
                    "window" => args.window = Some((value, span.clone())),
                    _ => args.timeout = Some((value, span.clone())),
                }
            }
            // Per-parameter limits. Luau named arguments cannot contain a dot,
            // so the accepted spelling is a nested table: `itemId = { maxLen =
            // 32 }` (D058). A dotted key is reported with that spelling in the
            // fix text, because it is the natural thing to try first.
            _ => {
                if let Some(inner) = value.strip_prefix('{').and_then(|v| v.strip_suffix('}')) {
                    let mut any = false;
                    for (suffix, inner_value) in split_args(inner) {
                        let kind = limit_kind(&suffix).ok_or_else(|| {
                            err(
                                path,
                                source,
                                span.clone(),
                                "MINT1006",
                                format!("unknown parameter limit `.{suffix}` on `{key}`"),
                                "use min, max, maxLen or maxCount",
                            )
                        })?;
                        let number = number(&inner_value).ok_or_else(|| {
                            err(
                                path,
                                source,
                                span.clone(),
                                "MINT1006",
                                format!("`{key}.{suffix}` needs a number"),
                                "write a numeric limit",
                            )
                        })?;
                        args.limits.push(ParamLimit {
                            param: key.clone(),
                            kind,
                            value: number,
                            span: span.clone(),
                        });
                        any = true;
                    }
                    if !any {
                        return Err(err(
                            path,
                            source,
                            span,
                            "MINT1006",
                            format!("`{key} = {{}}` has no limits"),
                            "write limits inside the braces, for example { maxLen = 32 }",
                        ));
                    }
                    continue;
                }
                let Some((param, suffix)) = key.rsplit_once('.') else {
                    return Err(err(
                        path,
                        source,
                        span,
                        "MINT1006",
                        format!("unknown `@remote` argument `{key}`"),
                        "use to, reliable, rate, window, timeout, or a nested table per parameter: itemId = { maxLen = 32 }",
                    ));
                };
                let kind = limit_kind(suffix).ok_or_else(|| {
                    err(
                        path,
                        source,
                        span.clone(),
                        "MINT1006",
                        format!("unknown parameter limit `.{suffix}`"),
                        "use min, max, maxLen or maxCount",
                    )
                })?;
                let Some(value) = number(&value) else {
                    return Err(err(
                        path,
                        source,
                        span,
                        "MINT1006",
                        format!("`{key}` needs a number"),
                        "write a numeric limit",
                    ));
                };
                args.limits.push(ParamLimit {
                    param: param.to_owned(),
                    kind,
                    value,
                    span: span.clone(),
                });
            }
        }
    }
    Ok(args)
}

// ---------------------------------------------------------------------------
// Type resolution
// ---------------------------------------------------------------------------

/// What a Mint data module (enum or struct) provides, looked up through the
/// project index so a parameter can name a project `enum`.
#[derive(Clone, Debug, PartialEq)]
pub struct DataShape {
    pub name: String,
    pub side: Side,
    /// Enum member names, in declaration order.
    pub members: Vec<String>,
    /// Struct fields as `(name, declared type)`, in declaration order. Empty for
    /// an enum. A struct parameter is validated field by field, so the declared
    /// types have to come along.
    pub fields: Vec<(String, Option<String>)>,
    /// `true` for an enum, `false` for a struct.
    pub is_enum: bool,
    /// Output folder of the data module below the shared root.
    pub dir: String,
}

/// Parse one declared type into a [`RemoteType`].
///
/// This is deliberately a small, explicit grammar: the supported set is a
/// closed list, so anything else is `MINT1004` with a concrete suggestion.
/// `enums` maps a visible enum/struct name to its shape.
pub fn resolve_type(
    path: &Path,
    source: &str,
    span: Span,
    text: &str,
    config: &RemoteConfig,
    shapes: &[DataShape],
    depth: usize,
) -> Result<RemoteType> {
    let text = text.trim();
    let unsupported = |what: &str| -> Diagnostics {
        err(
            path,
            source,
            span.clone(),
            "MINT1004",
            format!("`{what}` cannot be sent over a remote"),
            "send a supported type: number, string, boolean, Vector2/3, CFrame, Color3, a shared enum or struct, an optional, or an array of these. To send an object, send its id and look it up on the receiver",
        )
    };
    if depth > 4 {
        return Err(err(
            path,
            source,
            span.clone(),
            "MINT1004",
            "type nests more than 4 levels deep",
            "flatten the type, or send the nested part as its own remote argument",
        ));
    }
    if let Some(inner) = text.strip_suffix('?') {
        let value = resolve_type(path, source, span.clone(), inner, config, shapes, depth + 1)?;
        return Ok(RemoteType::Optional {
            value: Box::new(value),
        });
    }
    if text.starts_with('{') && text.ends_with('}') {
        let inner = &text[1..text.len() - 1];
        let value = resolve_type(path, source, span.clone(), inner, config, shapes, depth + 1)?;
        return Ok(RemoteType::Array {
            value: Box::new(value),
            max_count: config.max_array,
        });
    }
    // A literal union: "a" | "b" or 1 | 2 | 3.
    if text.contains('|') {
        let mut strings = Vec::new();
        let mut numbers = Vec::new();
        for part in text.split('|') {
            let part = part.trim();
            if let Some(inner) = part.strip_prefix('"').and_then(|p| p.strip_suffix('"')) {
                strings.push(inner.to_owned());
            } else if let Some(inner) = part.strip_prefix('\'').and_then(|p| p.strip_suffix('\'')) {
                strings.push(inner.to_owned());
            } else if let Some(value) = number(part) {
                numbers.push(value);
            } else {
                return Err(err(
                    path,
                    source,
                    span,
                    "MINT1004",
                    format!("`{text}` is not a supported literal union"),
                    "use a union of string or number literals, or a shared enum",
                ));
            }
        }
        if strings.is_empty() && numbers.is_empty() {
            return Err(unsupported(text));
        }
        return Ok(RemoteType::LiteralUnion { strings, numbers });
    }
    let simple = match text {
        "number" => Some(RemoteType::Number {
            min: None,
            max: None,
        }),
        "string" => Some(RemoteType::String {
            max_len: config.max_string,
        }),
        "boolean" => Some(RemoteType::Boolean),
        "Vector2" => Some(RemoteType::Vector2),
        "Vector3" => Some(RemoteType::Vector3),
        "CFrame" => Some(RemoteType::CFrame),
        "Color3" => Some(RemoteType::Color3),
        _ => None,
    };
    if let Some(simple) = simple {
        return Ok(simple);
    }
    if let Some(shape) = shapes.iter().find(|shape| shape.name == text) {
        if shape.side != Side::Shared {
            return Err(err(
                path,
                source,
                span,
                "MINT1005",
                format!("`{text}` lives on the {} side", shape.side.as_str()),
                "move the enum or struct into a shared file; both sides must be able to see the values",
            ));
        }
        if shape.is_enum {
            return Ok(RemoteType::Enum {
                name: shape.name.clone(),
                values: shape.members.clone(),
                dir: shape.dir.clone(),
            });
        }
        // A struct is validated field by field, so each declared type resolves
        // through this same function: a struct of structs, or of enums, works.
        let mut fields = Vec::new();
        for (name, declared) in &shape.fields {
            let declared = declared.as_deref().ok_or_else(|| {
                err(
                    path,
                    source,
                    span.clone(),
                    "MINT1004",
                    format!("`{}` has an untyped field `{name}`", shape.name),
                    "give the field a type: number, string, boolean, Vector3, CFrame, Color3, a shared enum or struct, an optional, or an array of these",
                )
            })?;
            let ty = resolve_type(
                path,
                source,
                span.clone(),
                declared,
                config,
                shapes,
                depth + 1,
            )?;
            fields.push(RemoteField {
                name: name.clone(),
                type_name: ty,
            });
        }
        return Ok(RemoteType::Struct {
            name: shape.name.clone(),
            fields,
            dir: shape.dir.clone(),
        });
    }
    Err(unsupported(text))
}

/// Apply `<param>.min`/`max`/`maxLen`/`maxCount` overrides to a parameter type.
pub fn apply_limits(
    path: &Path,
    source: &str,
    type_name: RemoteType,
    param: &str,
    limits: &[ParamLimit],
) -> Result<RemoteType> {
    let mut result = type_name;
    for limit in limits.iter().filter(|limit| limit.param == param) {
        let span = limit.span.clone();
        let bad = |what: &str| {
            err(
                path,
                source,
                span,
                "MINT1006",
                format!("`{param}.{}` does not apply to this parameter type", what),
                "use .min/.max on numbers, .maxLen on strings and .maxCount on arrays",
            )
        };
        match (&mut result, limit.kind) {
            (RemoteType::Number { min, .. }, LimitKind::Min) => *min = Some(limit.value),
            (RemoteType::Number { max, .. }, LimitKind::Max) => *max = Some(limit.value),
            (RemoteType::String { max_len }, LimitKind::MaxLen) => {
                if limit.value < 0.0 {
                    return Err(bad("maxLen"));
                }
                *max_len = limit.value as usize;
            }
            (RemoteType::Array { max_count, .. }, LimitKind::MaxCount) => {
                if limit.value < 0.0 {
                    return Err(bad("maxCount"));
                }
                *max_count = limit.value as usize;
            }
            (_, kind) => {
                let name = match kind {
                    LimitKind::Min => "min",
                    LimitKind::Max => "max",
                    LimitKind::MaxLen => "maxLen",
                    LimitKind::MaxCount => "maxCount",
                };
                return Err(bad(name));
            }
        }
    }
    Ok(result)
}

// ---------------------------------------------------------------------------
// Project-wide collection
// ---------------------------------------------------------------------------

/// Build the manifest from every class in the project.
///
/// Rules 2.2 are enforced here because three of them are project-wide: explicit
/// side, duplicate names across the two sides, and data types living in a
/// shared module. Per-class rules (static, `player`, return types) are checked
/// as each class is visited.
pub fn collect(
    index: &ProjectIndex,
    data: &[DataShape],
    config: &RemoteConfig,
    enabled: bool,
) -> Result<RemoteManifest> {
    let shapes = data_shapes_of(data);
    let mut remotes: Vec<Remote> = Vec::new();
    for class in index.classes() {
        let schema = &class.schema;
        // `schema.name` is the filename-derived module name; the transport name
        // must be the declared `className`, which is what both sides see.
        let class_name = schema
            .class_name
            .clone()
            .unwrap_or_else(|| schema.name.clone());
        for method in &schema.methods {
            if !method.annotations.iter().any(|a| a == "remote") {
                continue;
            }
            let path = Path::new(&schema.file);
            let source = &class.source;
            // `method.line` is the `static func` line; the annotation is on the
            // line above, and every rule error points there because that is the
            // line the author has to edit.
            let line = method.line;
            let annotation_line = line.saturating_sub(1).max(1);
            let span = Span::line(source, annotation_line);
            if !enabled {
                // A disabled plugin keeps reporting the reserved-annotation code.
                return Err(err(
                    path,
                    source,
                    span,
                    "MINT0121",
                    "`@remote` needs the replication plugin enabled",
                    "add `replication` to `plugins` in mint.config",
                ));
            }
            if method.kind != MethodKind::Static {
                return Err(err(
                    path,
                    source,
                    span,
                    "MINT1001",
                    "`@remote` requires a `static func`",
                    "declare it as `@remote` + `static func`, or remove `@remote`",
                ));
            }
            if schema.explicit_side {
                // rule 2.2.1 satisfied
            } else {
                return Err(err(
                    path,
                    source,
                    span,
                    "MINT1002",
                    "`@remote` requires an explicit `@server` or `@client` class",
                    "add `@server` or `@client` to the class header, even if defaultSide is set",
                ));
            }
            let direction = match schema.side {
                Side::Server => Direction::ClientToServer,
                Side::Client => Direction::ServerToClient,
                Side::Shared => {
                    return Err(err(
                        path,
                        source,
                        span,
                        "MINT1002",
                        "`@remote` requires a class that is not shared",
                        "add `@server` or `@client` to the class header",
                    ));
                }
            };
            let raw_args = method
                .annotation_args
                .get("remote")
                .cloned()
                .unwrap_or_default();
            let args = parse_args(path, source, &raw_args, span.clone(), direction)?;
            let kind = if method.returns.is_some() {
                if direction == Direction::ServerToClient {
                    return Err(err(
                        path,
                        source,
                        span,
                        "MINT1008",
                        "a server-to-client remote cannot return a value",
                        "make it an event remote (no return type); the client cannot send a result back",
                    ));
                }
                Kind::Request
            } else {
                Kind::Event
            };
            // Rule 3: the direction decides whether `player` is declared.
            let mut declared = method.params.clone();
            if direction == Direction::ClientToServer {
                let Some(first) = declared.first() else {
                    return Err(err(
                        path,
                        source,
                        span,
                        "MINT1003",
                        "a client-to-server remote declares `player: Player` first",
                        "add `player: Player` as the first parameter",
                    ));
                };
                if first.name != "player" || first.type_name.as_deref() != Some("Player") {
                    return Err(err(
                        path,
                        source,
                        Span::line(source, annotation_line),
                        "MINT1003",
                        "the first parameter must be `player: Player`",
                        "declare `player: Player` first; the engine supplies the sender",
                    ));
                }
                declared.remove(0);
            } else if let Some(first) = declared.first()
                && first.name == "player"
            {
                return Err(err(
                    path,
                    source,
                    span,
                    "MINT1013",
                    "a server-to-client remote must not declare `player`",
                    "remove it; the facade's server-side stub takes the target player",
                ));
            }
            // The return type becomes `T?`: nil means timeout, validation
            // failure or handler error, which are not distinguished.
            let returns = match method.returns.as_deref().map(str::trim) {
                None => None,
                Some(declared_type) => {
                    if declared_type == "()" {
                        None
                    } else if declared_type.ends_with('?') {
                        return Err(err(
                            path,
                            source,
                            span,
                            "MINT1014",
                            "the declared return type must not be optional",
                            "declare `: T`; the generated stub already returns `T?` for failure",
                        ));
                    } else {
                        Some(resolve_type(
                            path,
                            source,
                            span.clone(),
                            declared_type,
                            config,
                            &shapes,
                            0,
                        )?)
                    }
                }
            };
            let mut params = Vec::new();
            for (sent_index, param) in declared.iter().enumerate() {
                let Some(declared_type) = param.type_name.as_deref() else {
                    return Err(err(
                        path,
                        source,
                        span.clone(),
                        "MINT1004",
                        format!("parameter `{}` needs a declared type", param.name),
                        "annotate every remote parameter; the validator is generated from the type",
                    ));
                };
                let resolved = resolve_type(
                    path,
                    source,
                    span.clone(),
                    declared_type,
                    config,
                    &shapes,
                    0,
                )?;
                let limited = args.limits.iter().any(|limit| limit.param == param.name);
                let resolved = apply_limits(path, source, resolved, &param.name, &args.limits)?;
                params.push(RemoteParam {
                    name: param.name.clone(),
                    type_name: resolved,
                    sent_index,
                    limited,
                });
            }
            // A limit naming a parameter that does not exist is a typo, not a
            // silent no-op.
            for limit in &args.limits {
                if !declared.iter().any(|param| param.name == limit.param) {
                    return Err(err(
                        path,
                        source,
                        limit.span.clone(),
                        "MINT1006",
                        format!("`{}` is not a parameter of `{}`", limit.param, method.name),
                        "check the parameter name in the limit",
                    ));
                }
            }
            remotes.push(Remote {
                id: 0,
                qualified_name: format!("{class_name}.{}", method.name),
                class: class_name.clone(),
                file: schema.file.clone(),
                dir: String::new(),
                line,
                direction,
                target: args.to.map(|(target, _)| target),
                kind,
                reliable: args.reliable.map(|(value, _)| value).unwrap_or(true),
                params,
                returns,
                rate: args.rate.map(|(v, _)| v).unwrap_or(config.rate),
                window: args.window.map(|(v, _)| v).unwrap_or(config.window),
                timeout: args.timeout.map(|(v, _)| v).unwrap_or(config.timeout),
            });
        }
    }
    remotes.sort_by(|a, b| a.qualified_name.cmp(&b.qualified_name));
    for (id, remote) in remotes.iter_mut().enumerate() {
        remote.id = id;
    }
    // Duplicate qualified names are impossible when class names are unique, but
    // a server and a client class may share a className; both declaring the
    // same func is the case the plan calls out.
    for pair in remotes.windows(2) {
        if pair[0].qualified_name == pair[1].qualified_name {
            let path = Path::new(&pair[1].file);
            return Err(err(
                path,
                "",
                Span {
                    line: pair[1].line,
                    column: 1,
                    ..Span::default()
                },
                "MINT1007",
                format!(
                    "`{}` is declared by both a @server and a @client class",
                    pair[1].qualified_name
                ),
                "rename one of the two remote functions",
            ));
        }
    }
    Ok(RemoteManifest {
        ir_version: 1,
        remotes,
    })
}

/// `MINT1101`: a string or array parameter with no explicit bound.
///
/// The resolved type cannot say whether a limit was written: an unset string
/// falls back to `remoteMaxString`, which reads exactly like writing that number
/// out. `RemoteParam.limited` records the difference, and this turns it into an
/// informational warning. Arrays are reported once, by their element limit,
/// because a second warning on the same declaration would only be noise.
pub fn limit_warnings(
    manifest: &RemoteManifest,
    config: &RemoteConfig,
    inputs: &[(std::path::PathBuf, String)],
) -> Vec<crate::diagnostics::Diagnostic> {
    let mut out = Vec::new();
    for remote in &manifest.remotes {
        // The text the build read (an editor buffer during a check), not the
        // file on disk: the two differ while a buffer is unsaved.
        let source = inputs
            .iter()
            .find(|(path, _)| crate::paths::display_path(path) == remote.file.as_str())
            .map(|(_, text)| text.as_str())
            .unwrap_or_default();
        for param in &remote.params {
            if param.limited {
                continue;
            }
            let (default, kind, what) = match &param.type_name {
                RemoteType::String { max_len } if *max_len == config.max_string => {
                    (config.max_string, "maxLen", "string")
                }
                RemoteType::Array { max_count, .. } if *max_count == config.max_array => {
                    (config.max_array, "maxCount", "array")
                }
                _ => continue,
            };
            out.push(
                crate::diagnostics::Diagnostic::error(
                    "MINT1101",
                    &remote.file,
                    source,
                    Span {
                        line: remote.line,
                        column: 1,
                        ..Span::default()
                    },
                    format!(
                        "`{}` sends a {} with no explicit limit; the default of {} is applied",
                        param.name, what, default
                    ),
                    format!(
                        "set `@remote({} = {{ {} = {} }})` to document the limit",
                        param.name, kind, default
                    ),
                )
                .warning(),
            );
        }
    }
    out
}

/// Attach the IR description to each class schema so `mint schema` and the
/// editor can complete remote names without re-deriving the rules.
/// Fills `Method.remote` for one schema from a manifest.
///
/// Shared with the `mint schema` command, which parses a single file and so has
/// no project to collect from but still knows every annotation on it.
pub fn annotate_schema(schema: &mut crate::schema::ClassSchema, manifest: &RemoteManifest) {
    let class_name = schema
        .class_name
        .clone()
        .unwrap_or_else(|| schema.name.clone());
    for method in schema.methods.iter_mut() {
        let qualified = format!("{class_name}.{}", method.name);
        if let Some(remote) = manifest
            .remotes
            .iter()
            .find(|remote| remote.qualified_name == qualified)
        {
            method.remote = Some(crate::schema::RemoteInfo {
                qualified_name: qualified,
                direction: remote.direction.as_str().to_owned(),
                kind: Some(match remote.kind {
                    Kind::Event => "event".into(),
                    Kind::Request => "request".into(),
                }),
                target: remote.target.map(|target| target.as_str().to_owned()),
            });
        }
    }
}

pub fn annotate_schemas(index: &mut ProjectIndex, manifest: &RemoteManifest) {
    for class in index.classes_mut() {
        annotate_schema(&mut class.schema, manifest);
    }
}

/// Every `enum` and `struct` in the project, by name, so a parameter can name one.
fn data_shapes_of(shapes: &[DataShape]) -> Vec<DataShape> {
    shapes.to_vec()
}

/// Write the IR next to the build cache so it is never confused with generated
/// Luau and never synced by Rojo.
///
/// Paths are written relative to the project root. `Remote.file` is absolute in
/// memory because the build opens it, but an absolute path in the artifact would
/// make the IR machine-specific: a second checkout, a CI run and a user's
/// machine would all disagree about an otherwise identical project, and any
/// consumer that keys on the file would see a spurious change. The relative
/// form is also what a reader of the file expects, since every other path in
/// `.mint/` is project-relative.
pub fn write_ir(root: &Path, cache: &Path, manifest: &RemoteManifest) -> std::io::Result<()> {
    let mut portable = RemoteManifest {
        ir_version: manifest.ir_version,
        remotes: manifest.remotes.clone(),
    };
    for remote in &mut portable.remotes {
        let path = Path::new(&remote.file);
        if let Ok(relative) = path.strip_prefix(root) {
            remote.file = relative.to_string_lossy().replace('\\', "/");
        }
    }
    let dir = root.join(cache);
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join("remotes.ir.json"), portable.to_json())
}
