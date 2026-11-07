//! The `RemoteEvent` backend: turns the IR into validators, facade modules and
//! the per-side `MintRemotes` loader.
//!
//! Generated code comes only from [`crate::remote::RemoteManifest`], never from
//! the source, so a future buffer backend can implement [`Backend`] without
//! touching syntax (replication plan §5).

use crate::remote::{Direction, Kind, Remote, RemoteManifest, RemoteType, Target};
use std::collections::BTreeMap;

/// A generated Luau file, plus which `.mint` line produced it.
///
/// `origin` is `(file, line)` of the `@remote` declaration when the file is
/// wholly generated for one remote; `None` means the file aggregates many
/// (the per-side loader).
#[derive(Clone, Debug)]
pub struct GeneratedFile {
    pub path: String,
    pub source: String,
    /// `(source file, 1-based line)` the whole file blames, when it exists to
    /// serve one declaration. Drives the artifact's source map, so a runtime
    /// trace through generated Luau points at the `.mint` line that made it.
    pub origin: Option<(String, usize)>,
}

/// Everything one build needs from a backend.
pub trait Backend {
    /// `out/shared/<dir>/<Class>Remotes.luau` for every class with remotes.
    fn facades(&self, manifest: &RemoteManifest) -> Vec<GeneratedFile>;
    /// `out/<side>/MintRemotes.luau`, or `None` when a side has no handlers.
    fn loaders(&self, manifest: &RemoteManifest) -> Vec<GeneratedFile>;
}

/// Which transport the IR targets. Only `remoteevent` is implemented; the value
/// `buffer` is reserved in config and rejected there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackendKind {
    RemoteEvent,
}

pub struct RemoteEventBackend {
    pub kind: BackendKind,
}

impl Default for RemoteEventBackend {
    fn default() -> Self {
        Self {
            kind: BackendKind::RemoteEvent,
        }
    }
}

/// Luau spelling of a `T?` return, used by the facade's exported type.
fn optional(ty: &RemoteType) -> String {
    format!("{}?", luau_type(ty))
}

/// The Luau type for a [`RemoteType`].
///
/// This is what the facade's exported type and the validator signatures are
/// written with, so the analyzer checks every call site against it.
pub fn luau_type(ty: &RemoteType) -> String {
    match ty {
        RemoteType::Number { .. } => "number".into(),
        RemoteType::String { .. } => "string".into(),
        RemoteType::Boolean => "boolean".into(),
        RemoteType::Vector2 => "Vector2".into(),
        RemoteType::Vector3 => "Vector3".into(),
        RemoteType::CFrame => "CFrame".into(),
        RemoteType::Color3 => "Color3".into(),
        RemoteType::Enum { name, .. } => name.clone(),
        RemoteType::Struct { name, .. } => name.clone(),
        RemoteType::Optional { value } => format!("{}?", luau_type(value)),
        RemoteType::Array { value, .. } => format!("{{{}}}", luau_type(value)),
        RemoteType::LiteralUnion { strings, numbers } => {
            let mut parts: Vec<String> = strings.iter().map(|s| format!("\"{s}\"")).collect();
            parts.extend(numbers.iter().map(|n| format!("{n}")));
            parts.join(" | ")
        }
    }
}

/// One inline validation expression per parameter.
///
/// Scalars get a single expression so the release path allocates nothing.
/// Nested shapes call a small helper instead of inlining a loop.
fn validate_expr(local: &str, ty: &RemoteType) -> String {
    match ty {
        RemoteType::Number { min, max } => {
            let mut checks = vec![
                format!("type({local}) == \"number\""),
                // NaN fails `v == v`; infinity is rejected explicitly.
                format!("{local} == {local}"),
                format!("{local} ~= math.huge and {local} ~= -math.huge"),
            ];
            if let Some(min) = min {
                checks.push(format!("{local} >= {min}"));
            }
            if let Some(max) = max {
                checks.push(format!("{local} <= {max}"));
            }
            checks.join(" and ")
        }
        RemoteType::String { max_len } => {
            format!("type({local}) == \"string\" and #({local}) <= {max_len}")
        }
        RemoteType::Boolean => format!("type({local}) == \"boolean\""),
        RemoteType::Vector2 => format!(
            "typeof({local}) == \"Vector2\" and {local}.X == {local}.X and {local}.Y == {local}.Y"
        ),
        RemoteType::Vector3 => format!(
            "typeof({local}) == \"Vector3\" and {local}.X == {local}.X and {local}.Y == {local}.Y and {local}.Z == {local}.Z"
        ),
        RemoteType::CFrame => {
            format!("typeof({local}) == \"CFrame\" and finiteComponents({local})")
        }
        RemoteType::Color3 => format!(
            "typeof({local}) == \"Color3\" and {local}.R >= 0 and {local}.R <= 1 and {local}.G >= 0 and {local}.G <= 1 and {local}.B >= 0 and {local}.B <= 1"
        ),
        RemoteType::Enum { values, .. } => {
            let set = values
                .iter()
                .map(|value| format!("\"{value}\""))
                .collect::<Vec<_>>()
                .join(", ");
            format!("isOneOf({local}, {{ {set} }})")
        }
        RemoteType::Struct { fields, .. } => {
            let checks = fields
                .iter()
                .map(|field| validate_expr(&format!("{local}.{}", field.name), &field.type_name))
                .collect::<Vec<_>>();
            format!(
                "isPlainTable({local}) and {}",
                if checks.is_empty() {
                    "true".to_string()
                } else {
                    checks.join(" and ")
                }
            )
        }
        RemoteType::Optional { value } => {
            format!("({local} == nil or {})", validate_expr(local, value))
        }
        RemoteType::Array { value, max_count } => format!(
            "isArray({local}, {max_count}) and allValid({local}, function(element) return {} end)",
            validate_expr("element", value)
        ),
        RemoteType::LiteralUnion { strings, numbers } => {
            let parts = strings
                .iter()
                .map(|s| format!("{local} == \"{s}\""))
                .chain(numbers.iter().map(|n| format!("{local} == {n}")))
                .collect::<Vec<_>>()
                .join(" or ");
            format!("type({local}) ~= \"nil\" and ({parts})")
        }
    }
}

/// The stub signature a facade exports for one remote.
fn stub_signature(remote: &Remote) -> String {
    // Server-to-client stubs carry the target player first, exactly as the plan
    // specifies, so the analyzer accepts `Hud.ShowMessage(player, text)`.
    let mut params: Vec<String> = match remote.direction {
        Direction::ServerToClient => match remote.target.unwrap_or(Target::Player) {
            Target::Player => vec!["target: Player".into()],
            Target::Except => vec!["except: Player".into()],
            Target::All => vec![],
        },
        Direction::ClientToServer => vec![],
    };
    params.extend(
        remote
            .params
            .iter()
            .map(|param| format!("{}: {}", param.name, luau_type(&param.type_name))),
    );
    let returns = match (remote.direction, &remote.returns) {
        (Direction::ClientToServer, Some(ty)) => optional(ty),
        _ => "()".into(),
    };
    format!("({}) -> {}", params.join(", "), returns)
}

fn validator_args(remote: &Remote) -> String {
    remote
        .params
        .iter()
        .map(|param| param.name.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

/// The body of a facade stub. `SPEC_<name>` is the spec defined just above it.
fn stub_body(remote: &Remote) -> String {
    let spec = format!("SPEC_{}", remote_name(remote));
    match remote.direction {
        Direction::ClientToServer => {
            let args = remote
                .params
                .iter()
                .map(|param| param.name.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            let call = if remote.kind == Kind::Request {
                // `invokeServer` is `any` at the runtime boundary (it can return
                // anything the handler produced), so the facade asserts the
                // declared type. The validator already ran on the way in and the
                // timeout/misuse paths return nil, which `T?` admits.
                let ty = remote
                    .returns
                    .as_ref()
                    .map(|ty| luau_type(ty).to_string())
                    .unwrap_or_else(|| "nil".into());
                format!("(Net.invokeServer({spec}, {args}) :: {ty}?)")
            } else {
                format!("Net.fireServer({spec}, {args})")
            };
            let call = call.replace(", )", ")");
            format!("    return {call}")
        }
        Direction::ServerToClient => {
            let args = remote
                .params
                .iter()
                .map(|param| param.name.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            let (call, target) = match remote.target.unwrap_or(Target::Player) {
                Target::Player => ("fireClient", "target"),
                Target::All => ("fireAllClients", ""),
                Target::Except => ("fireAllExcept", "except"),
            };
            let mut pieces: Vec<&str> = Vec::new();
            if !target.is_empty() {
                pieces.push(target);
            }
            if !args.is_empty() {
                pieces.push(&args);
            }
            let suffix = if pieces.is_empty() {
                String::new()
            } else {
                format!(", {}", pieces.join(", "))
            };
            format!("    Net.{call}({spec}{suffix})")
        }
    }
}

/// A helper a validator may call. Only the ones a facade uses are emitted, so
/// the generated module has no unreachable code and no unused-function lint.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Helper {
    OneOf,
    PlainTable,
    Array,
    CFrame,
}

impl Helper {
    fn source(self) -> &'static str {
        match self {
            Helper::OneOf => {
                r#"local function isOneOf(value: any, allowed: { string }): boolean
    for _, candidate in allowed do
        if value == candidate then return true end
    end
    return false
end"#
            }
            Helper::PlainTable => {
                r#"local function isPlainTable(value: any): boolean
    if type(value) ~= "table" then return false end
    if getmetatable(value) ~= nil then return false end
    return true
end"#
            }
            Helper::Array => {
                r#"local function isArray(value: any, maxCount: number): boolean
    if type(value) ~= "table" then return false end
    if getmetatable(value) ~= nil then return false end
    local count = 0
    for key in value do
        if type(key) ~= "number" then return false end
        count += 1
    end
    if count > maxCount then return false end
    for index = 1, count do
        if value[index] == nil then return false end
    end
    return true
end

local function allValid(value: any, check: (any) -> boolean): boolean
    for index = 1, #value do
        if not check(value[index]) then return false end
    end
    return true
end"#
            }
            Helper::CFrame => {
                r#"local function finiteComponents(cf: CFrame): boolean
    for _, component in { cf.X, cf.Y, cf.Z } do
        if component ~= component then return false end
        if component == math.huge or component == -math.huge then return false end
    end
    return true
end"#
            }
        }
    }
}

/// Walks a type and records which helpers its validator calls.
fn collect_helpers(ty: &RemoteType, out: &mut std::collections::BTreeSet<Helper>) {
    match ty {
        RemoteType::Enum { .. } => {
            out.insert(Helper::OneOf);
        }
        RemoteType::Struct { fields, .. } => {
            out.insert(Helper::PlainTable);
            for field in fields {
                collect_helpers(&field.type_name, out);
            }
        }
        RemoteType::Array { value, .. } => {
            out.insert(Helper::Array);
            collect_helpers(value, out);
        }
        RemoteType::CFrame => {
            out.insert(Helper::CFrame);
        }
        RemoteType::Optional { value } => collect_helpers(value, out),
        _ => {}
    }
}

/// The helper block for `remotes`, in a stable order.
fn facade_helpers(remotes: &[&Remote]) -> String {
    let mut needed = std::collections::BTreeSet::new();
    for remote in remotes {
        for param in &remote.params {
            collect_helpers(&param.type_name, &mut needed);
        }
    }
    if needed.is_empty() {
        return String::new();
    }
    needed
        .iter()
        .map(|helper| helper.source())
        .collect::<Vec<_>>()
        .join("\n\n")
        + "\n\n"
}

fn spec_table(remote: &Remote) -> String {
    format!(
        "    kind = \"{}\",\n    rate = {},\n    window = {},\n    timeout = {},\n    reliable = {},",
        if remote.kind == Kind::Request {
            "request"
        } else {
            "event"
        },
        remote.rate,
        remote.window,
        remote.timeout,
        remote.reliable
    )
}

/// Render one facade module for `class`.
///
/// The require path matches Mint's own convention: generated modules reach the
/// runtime through `<out>/Mint`, and a facade in `out/shared` is one level below
/// that, so `script.Parent.Mint.Net`.
pub fn render_facade(class: &str, remotes: &[&Remote]) -> String {
    let mut out = String::new();
    out.push_str("--!strict\n");
    out.push_str("-- Generated by Mint from @remote declarations. Do not edit.\n");
    out.push_str(&format!(
        "-- Both sides may require this module: it exports only the remotes of {class}.\n"
    ));
    out.push_str(SHARED_REQUIRE);
    out.push_str(NET_REQUIRE);
    out.push('\n');
    out.push_str(&facade_helpers(remotes));
    // Export type: only the stubs, so anything else is an analyzer error. The
    // spike proved this is what makes non-remote access a hard error on both
    // luau-lsp solvers (docs/REPLICATION.md §10).
    out.push_str(&format!("export type {class}Remotes = {{\n"));
    for remote in remotes {
        out.push_str(&format!(
            "    {}: {},\n",
            remote_name(remote),
            stub_signature(remote)
        ));
    }
    out.push_str("    register: (class: any) -> (),\n}\n\n");
    for remote in remotes {
        let name = remote_name(remote);
        out.push_str(&format!(
            "local function validate_{name}({args}): boolean\n    return {checks}\nend\n\n",
            name = name,
            args = validator_args(remote),
            checks = if remote.params.is_empty() {
                "true".to_string()
            } else {
                remote
                    .params
                    .iter()
                    .map(|param| validate_expr(&param.name, &param.type_name))
                    .collect::<Vec<_>>()
                    .join("\n        and ")
            }
        ));
        out.push_str(&format!(
            "local SPEC_{name}: Net.Spec = {{\n    name = \"{qualified}\",\n{spec}\n    validate = function(args: {{ any }}): boolean\n        return validate_{name}({unpacked})\n    end,\n}}\n\n",
            name = name,
            qualified = remote.qualified_name,
            spec = spec_table(remote),
            unpacked = remote
                .params
                .iter()
                .enumerate()
                .map(|(index, _)| format!("args[{}]", index + 1))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    out.push_str(&format!("local Remotes = {{}} :: {class}Remotes\n\n"));
    for remote in remotes {
        out.push_str(&format!(
            "function Remotes.{name}({params})\n{body}\nend\n\n",
            name = remote_name(remote),
            params = stub_parameters(remote),
            body = stub_body(remote)
        ));
    }
    // Registration is a function the loader calls with the class table, so the
    // facade never guesses where the class module lives and the class module
    // gains no networking code.
    out.push_str(
        "-- Registers this class's handlers with Net. The loader passes the class\n\
         -- table; the arity is explicit because the runtime must reject extra\n\
         -- arguments without reflecting on the handler.\n\
         local function register(class: any): ()  -- registers, returns nothing\n",
    );
    for remote in remotes {
        out.push_str(&format!(
            "    Net.handle(SPEC_{name}, class.{name}, {arity})\n",
            name = remote_name(remote),
            arity = remote.params.len()
        ));
    }
    out.push_str("end\n\nRemotes.register = register\n\nreturn Remotes\n");
    out
}

fn stub_parameters(remote: &Remote) -> String {
    let mut params: Vec<String> = match remote.direction {
        Direction::ServerToClient => match remote.target.unwrap_or(Target::Player) {
            Target::Player => vec!["target: Player".into()],
            Target::Except => vec!["except: Player".into()],
            Target::All => vec![],
        },
        Direction::ClientToServer => vec![],
    };
    params.extend(
        remote
            .params
            .iter()
            .map(|param| format!("{}: {}", param.name, luau_type(&param.type_name))),
    );
    params.join(", ")
}

/// A source map for a wholly generated file.
///
/// Every line blames the same `.mint` line, because the file exists to serve one
/// declaration (a facade) or one side (a loader). That is the same information a
/// compiler-generated file can honestly provide: no generated byte came from a
/// different place.
pub fn generated_map(
    source_path: &str,
    source: &str,
    output: &str,
    line: usize,
) -> crate::sourcemap::SourceMap {
    let line_count = source.lines().count().max(1);
    let line = line.clamp(1, line_count);
    let output_lines = output.lines().count().max(1);
    crate::sourcemap::SourceMap {
        source: source_path.to_owned(),
        version: 1,
        line_count,
        edits: vec![],
        generated: vec![crate::sourcemap::GeneratedRange {
            start: 1,
            end: output_lines,
            reference: "generated".into(),
            map_to: line,
        }],
    }
}

/// How generated Luau reaches the shared output tree.
///
/// Generated modules are emitted into three Rojo trees (`out/shared` under
/// ReplicatedStorage, the sides under their own services), so a relative
/// `script.Parent` chain cannot reach `shared` from a side. The absolute
/// service lookup is what the class modules already use for the same reason.
const SHARED_REQUIRE: &str = "local __shared = game:GetService(\"ReplicatedStorage\").Shared\n";

/// The statically-typed require of the runtime module.
///
/// `Net.Spec` and the stub signatures only type-check when the require is a
/// literal the analyzer can follow, so the facade requires `Mint/Net` by path
/// and keeps `__shared` only for locating sibling facades at runtime.
const NET_REQUIRE: &str =
    "local Net = require(game:GetService(\"ReplicatedStorage\").Shared.Mint.Net)\n";

/// A facade's path below the `shared` output root.
fn facade_path(remote: &Remote) -> String {
    if remote.dir.is_empty() {
        format!("{}Remotes.luau", remote.class)
    } else {
        format!("{}/{}Remotes.luau", remote.dir, remote.class)
    }
}

/// The key a remote is exported under. A remote is always a valid identifier
/// (it is a Mint func name), so no escaping is needed.
fn remote_name(remote: &Remote) -> &str {
    remote
        .qualified_name
        .rsplit_once('.')
        .map(|(_, name)| name)
        .unwrap_or(remote.qualified_name.as_str())
}

/// One class a side must load, with the facade that carries its transport specs.
pub struct Handler {
    pub class: String,
    /// Path of the facade, relative to the `shared` output root.
    pub facade: String,
}

/// `out/<side>/MintRemotes.luau`: requires each handler class and registers it.
///
/// Registration lives here rather than in the class module for two reasons: the
/// class module then contains no generated networking code beyond the handlers
/// it already had, and a class can be loaded for its non-member remote without
/// claiming remote names. `load()` is idempotent, so calling it twice (from a
/// bootstrap and a test, say) does not assert.
///
/// Facades are required by literal path rather than resolved at runtime: the
/// analyzer can only follow a literal, and following it is what makes `Net.Spec`
/// and every stub signature type-check on both solvers.
pub fn render_loader(side: &str, handlers: &[Handler]) -> String {
    let mut out = String::new();
    out.push_str("--!strict\n");
    out.push_str("-- Generated by Mint: registers every @remote handler of this side.\n");
    out.push('\n');
    out.push_str(&format!(
        "type Loader = {{ loaded: boolean, side: string, load: () -> Loader }}\n\
         local MintRemotes: Loader = {{ loaded = false, side = \"{side}\", load = nil :: any }}\n\n"
    ));
    // A closure, not a method: the plan's bootstrap calls `MintRemotes.load()`
    // with no receiver, and a `self` parameter would make that a type error.
    out.push_str("function MintRemotes.load(): Loader\n");
    out.push_str("    if MintRemotes.loaded then\n        return MintRemotes\n    end\n");
    out.push_str("    MintRemotes.loaded = true\n");
    for handler in handlers {
        out.push_str(&format!(
            "    -- {class}\n    local {binding} = require(script.Parent.{class})\n    local {facade} = require({require}) :: any\n    {facade}({binding})\n",
            class = handler.class,
            binding = binding_name(&handler.class),
            facade = format!("__{}Facade", handler.class),
            require = instance_path(&handler.facade)
        ));
    }
    out.push_str("    return MintRemotes\nend\n\nreturn MintRemotes\n");
    out
}

/// The `game:GetService(...)` expression for a path below the shared root.
fn instance_path(path: &str) -> String {
    let mut expression = String::from("game:GetService(\"ReplicatedStorage\").Shared");
    for segment in path.split('/') {
        let stem = segment.strip_suffix(".luau").unwrap_or(segment);
        expression.push('.');
        expression.push_str(stem);
    }
    expression
}

/// A Luau-safe local name for a class. Class names are identifiers, but the
/// `facade` prefix keeps them from shadowing the required module.
fn binding_name(class: &str) -> String {
    format!("__{class}")
}

impl Backend for RemoteEventBackend {
    fn facades(&self, manifest: &RemoteManifest) -> Vec<GeneratedFile> {
        let mut by_class: BTreeMap<&str, Vec<&Remote>> = BTreeMap::new();
        for remote in &manifest.remotes {
            by_class.entry(&remote.class).or_default().push(remote);
        }
        by_class
            .into_iter()
            .map(|(class, remotes)| {
                // `dir` is the class's folder below `src`; a facade mirrors it so
                // the require path is the same from either side.
                let dir = remotes.first().map(|r| r.dir.as_str()).unwrap_or("");
                let path = if dir.is_empty() {
                    format!("shared/{class}Remotes.luau")
                } else {
                    format!("shared/{dir}/{class}Remotes.luau")
                };
                GeneratedFile {
                    path,
                    source: render_facade(class, &remotes),
                    origin: remotes.first().map(|r| (r.file.clone(), r.line)),
                }
            })
            .collect()
    }

    fn loaders(&self, manifest: &RemoteManifest) -> Vec<GeneratedFile> {
        let mut out = Vec::new();
        for (side, server) in [("server", true), ("client", false)] {
            let mut handlers: Vec<Handler> = manifest
                .handlers_on(server)
                .map(|remote| Handler {
                    class: remote.class.clone(),
                    facade: facade_path(remote),
                })
                .collect();
            if handlers.is_empty() {
                continue;
            }
            handlers.sort_by(|a, b| a.class.cmp(&b.class));
            handlers.dedup_by(|a, b| a.class == b.class);
            out.push(GeneratedFile {
                path: format!("{side}/MintRemotes.luau"),
                source: render_loader(side, &handlers),
                origin: None,
            });
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn remote_type() -> RemoteType {
        RemoteType::String { max_len: 32 }
    }

    #[test]
    fn scalar_validators_allocate_nothing() {
        let number = RemoteType::Number {
            min: Some(1.0),
            max: Some(10.0),
        };
        let expr = validate_expr("v", &number);
        assert!(expr.contains("type(v) == \"number\""));
        assert!(expr.contains("v == v"));
        assert!(expr.contains("v >= 1"));
        assert!(expr.contains("v <= 10"));
        // One expression, no helper call, no table.
        assert!(!expr.contains('{'));
    }

    #[test]
    fn strings_use_maxlen_and_arrays_use_maxcount() {
        assert_eq!(
            validate_expr("s", &remote_type()),
            "type(s) == \"string\" and #(s) <= 32"
        );
        let array = RemoteType::Array {
            value: Box::new(remote_type()),
            max_count: 8,
        };
        let expr = validate_expr("a", &array);
        assert!(expr.contains("isArray(a, 8)"));
        assert!(expr.contains("allValid(a, function(element)"));
    }

    #[test]
    fn optional_wraps_in_a_nil_check() {
        let optional = RemoteType::Optional {
            value: Box::new(RemoteType::Boolean),
        };
        assert_eq!(
            validate_expr("b", &optional),
            "(b == nil or type(b) == \"boolean\")"
        );
    }

    #[test]
    fn luau_types_match_the_declared_shape() {
        assert_eq!(luau_type(&remote_type()), "string");
        assert_eq!(
            luau_type(&RemoteType::Optional {
                value: Box::new(RemoteType::Number {
                    min: None,
                    max: None
                })
            }),
            "number?"
        );
        assert_eq!(
            luau_type(&RemoteType::Array {
                value: Box::new(RemoteType::Boolean),
                max_count: 4
            }),
            "{boolean}"
        );
    }
}
