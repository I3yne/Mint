//! `@replicated`: server-authoritative replication of instance fields.
//!
//! This module owns the transport-independent model: which classes replicate,
//! which fields they expose, the field indices that form the wire mask, and the
//! class key that identifies a class on the wire. Code generation reads this and
//! never re-derives it, so the compiler and the runtime cannot disagree about a
//! field's index.
//!
//! Round 2 rules live here rather than in `remote.rs` because they are a
//! different feature with a different failure mode: a misplaced remote is a
//! calling-convention bug, whereas a misplaced replicated field is a *data*
//! bug, and the diagnostics say so.

use crate::invariant::Invariant;
use crate::{
    config::Side,
    diagnostics::{Diagnostic, Diagnostics, Result, Span},
    project::ProjectIndex,
    remote::RemoteConfig,
    schema::{ClassSchema, Field},
};
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::Path;

/// Replicated fields per class, inherited included. The wire mask is 32 bits.
pub const MAX_FIELDS: usize = 32;
/// IR/spec revision introducing reserved singleton identities.
pub const IR_VERSION: u32 = 3;
/// Instance IDs occupy 1..2^32; singleton IDs use this disjoint range.
pub const SINGLETON_ID_BASE: u64 = 1u64 << 32;
pub fn singleton_id(class_key: u32) -> u64 {
    SINGLETON_ID_BASE + u64::from(class_key)
}

/// Field names that the replica API reserves for itself.
///
/// Every name here is exported by the generated `<Class>Replica` facade or by the
/// replica value itself, so a field with the same name would shadow it and a
/// caller would silently get the wrong thing. `count` was missing until the
/// facade landed and made the collision real (D077).
const RESERVED_NAMES: [&str; 8] = [
    "Id",
    "Destroyed",
    "Added",
    "Removed",
    "getAll",
    "getById",
    "onEach",
    "count",
];

/// The reserved prefix for runtime bookkeeping on a replicated object.
pub const HIDDEN_PREFIX: &str = "__r";

/// One replicated field, as the wire sees it.
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ReplicatedField {
    /// Bit position in the mask. Inherited fields come first, in parent order.
    pub index: usize,
    pub name: String,
    /// The declared type text, resolved by the same rules as a remote parameter.
    #[serde(rename = "type")]
    pub type_name: String,
    pub reactive: bool,
    pub line: usize,
    /// The class that actually declares the field, which may be a parent.
    pub owner: String,
    /// Shared enums/structs this field's type names, as `(name, output folder)`.
    /// The replica facade has to import them: a Luau type annotation is in scope
    /// only if the module that declares it is required in the same file.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub data_types: Vec<(String, String)>,
}

/// A class whose instance fields replicate.
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ReplicatedClass {
    /// Stable FNV-1a hash of `qualified_name`, used as the wire class key.
    /// Never an index into a sorted list: that would rewrite unrelated classes
    /// when a class is added (D056's rule, applied here for the same reason).
    pub id: u32,
    pub qualified_name: String,
    /// True only for `extends System` with replicated fields.
    pub singleton: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub singleton_id: Option<u64>,
    pub file: String,
    pub line: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    pub visibility: Visibility,
    pub rate: f64,
    pub chunk: usize,
    pub fields: Vec<ReplicatedField>,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Visibility {
    All,
}

/// The replication half of the project IR.
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ReplicationManifest {
    pub ir_version: u32,
    pub replicated_classes: Vec<ReplicatedClass>,
}

impl ReplicationManifest {
    pub fn empty() -> Self {
        Self {
            ir_version: IR_VERSION,
            replicated_classes: Vec::new(),
        }
    }
    pub fn is_empty(&self) -> bool {
        self.replicated_classes.is_empty()
    }
    pub fn for_class(&self, qualified_name: &str) -> Option<&ReplicatedClass> {
        self.replicated_classes
            .iter()
            .find(|c| c.qualified_name == qualified_name)
    }
    pub fn to_json(&self) -> String {
        let mut text = serde_json::to_string_pretty(self).unwrap_or_else(|_| "{}".into());
        text.push('\n');
        text
    }
}

/// Stable 32-bit FNV-1a of a class's qualified name.
pub fn class_key(qualified_name: &str) -> u32 {
    let mut hash: u32 = 2_166_136_261;
    for byte in qualified_name.as_bytes() {
        hash ^= u32::from(*byte);
        hash = hash.wrapping_mul(16_777_619);
    }
    hash
}

fn err(
    path: &Path,
    source: &str,
    span: Span,
    code: &'static str,
    message: impl Into<String>,
    fix: impl Into<String>,
) -> Diagnostics {
    Diagnostic::error(code, path, source, span, message, fix).into()
}

/// `@replicated(rate = 10, chunk = 40)` → (rate, chunk), if present.
///
/// Arguments are optional and independent, so a class can set only the rate.
fn class_options(
    path: &Path,
    source: &str,
    span: Span,
    text: &str,
    defaults: (f64, usize),
) -> Result<(f64, usize)> {
    let mut rate = defaults.0;
    let mut chunk = defaults.1;
    let text = text.trim();
    if text.is_empty() {
        return Ok((rate, chunk));
    }
    for part in text.split(',') {
        let Some((name, value)) = part.split_once('=') else {
            return Err(err(
                path,
                source,
                span.clone(),
                "MINT1211",
                format!("`@replicated({text})` is not a key = value list"),
                "write `@replicated(rate = 20)` or `@replicated(rate = 20, chunk = 50)`",
            ));
        };
        let name = name.trim();
        let value = value.trim();
        let number = value.parse::<f64>().map_err(|_| {
            err(
                path,
                source,
                span.clone(),
                "MINT1211",
                format!("`{value}` is not a number"),
                "pass a positive number, for example `rate = 20`",
            )
        })?;
        match name {
            "rate" if number > 0.0 && number <= 120.0 => rate = number,
            "chunk" if number >= 1.0 && number.fract() == 0.0 => chunk = number as usize,
            "rate" | "chunk" => {
                return Err(err(
                    path,
                    source,
                    span,
                    "MINT1211",
                    format!("`{name} = {value}` is out of range"),
                    if name == "rate" {
                        "use a rate between 1 and 120 Hz"
                    } else {
                        "use a whole number of objects, at least 1"
                    },
                ));
            }
            other => {
                return Err(err(
                    path,
                    source,
                    span,
                    "MINT1211",
                    format!("unknown `@replicated` option `{other}`"),
                    "the options are `rate` (Hz) and `chunk` (objects per snapshot message)",
                ));
            }
        }
    }
    Ok((rate, chunk))
}

/// True when the class declares `@replicated` on the header or any field.
pub fn is_replicated(schema: &ClassSchema) -> bool {
    schema.annotations.iter().any(|a| a == "replicated")
        || schema
            .fields
            .iter()
            .any(|f| f.annotations.iter().any(|a| a == "replicated"))
}

fn replicated(field: &Field) -> bool {
    field.annotations.iter().any(|a| a == "replicated")
}

/// The class name clients and the wire use.
fn qualified(schema: &ClassSchema) -> String {
    schema
        .class_name
        .clone()
        .unwrap_or_else(|| schema.name.clone())
}

/// Rules that do not need the whole project: the field itself, its modifiers,
/// its name, and its type.
fn field_rules(
    path: &Path,
    source: &str,
    schema: &ClassSchema,
    field: &Field,
    config: &RemoteConfig,
    shapes: &[crate::remote::DataShape],
) -> Result<ReplicatedField> {
    let span = Span::line(source, field.line);
    if field.private {
        return Err(err(
            path,
            source,
            span,
            "MINT1201",
            "`@replicated` cannot be used on a `private var`",
            "a replicated field is part of the public replica; drop `private` or drop `@replicated`",
        ));
    }
    if field.is_static && !schema.is_system() {
        return Err(err(
            path,
            source,
            span,
            "MINT1201",
            "`@replicated` cannot be used on a `static var`",
            "replication is per instance; move the value to an instance field or replicate a class singleton",
        ));
    }
    if field.ready {
        return Err(err(
            path,
            source,
            span,
            "MINT1205",
            "`@replicated` cannot be combined with `@ready`",
            "`@ready var` waits for a server call before it exists; replication needs a value at construction. Use a plain `@replicated var`",
        ));
    }
    if schema.is_system() && matches!(field.name.as_str(), "onReady" | "isReady") {
        return Err(err(
            path,
            source,
            span,
            "MINT1210",
            format!(
                "`{}` is reserved by the singleton readiness API",
                field.name
            ),
            "rename the replicated field",
        ));
    }
    if RESERVED_NAMES.contains(&field.name.as_str()) {
        return Err(err(
            path,
            source,
            span,
            "MINT1210",
            format!("`{}` is reserved by the replica API", field.name),
            "rename the field; the replica API owns `Id`, `Destroyed`, `Added`, `Removed`, `getAll`, `getById`, `onEach` and `count`",
        ));
    }
    if field.name.ends_with("Changed") {
        return Err(err(
            path,
            source,
            span,
            "MINT1210",
            format!(
                "`{}` would collide with the `<Field>Changed` signal naming",
                field.name
            ),
            "a replicated field named `...Changed` cannot also have a change signal; rename it",
        ));
    }
    if field.name.starts_with(HIDDEN_PREFIX) {
        return Err(err(
            path,
            source,
            span,
            "MINT1212",
            format!(
                "`{}` uses the reserved `{HIDDEN_PREFIX}` prefix",
                field.name
            ),
            "the runtime keeps replication bookkeeping in `__r` fields; rename your field",
        ));
    }
    // A `:=` field has no written type, but the initializer usually implies
    // one (`Vector3.zero`, a literal), and the plan's example relies on that.
    // Only when inference fails is the field untyped for the wire.
    let Some(type_text) = field
        .type_name
        .clone()
        .or_else(|| field.inferred_type.clone())
    else {
        return Err(err(
            path,
            source,
            span,
            "MINT1203",
            format!("`{}` needs an explicit type to be replicated", field.name),
            "write `@replicated var hp: number = 100` so the client knows what it receives",
        ));
    };
    // The same type set as a remote parameter, so a project has one answer to
    // "what can cross the wire".
    crate::remote::resolve_type(path, source, span.clone(), &type_text, config, shapes, 0)
        .map_err(|mut diagnostics| {
            // Reuse the resolver's message, but name the replication code so a
            // reader searching for MINT1203 finds this case.
            for diagnostic in diagnostics.0.iter_mut() {
                if diagnostic.code == "MINT1004" {
                    diagnostic.code = "MINT1203";
                }
            }
            diagnostics
        })?;
    // Which shared enums/structs the annotation names. Walked through optionals
    // and arrays, because `{Loot}` and `State?` are both valid field types and
    // both put the name in a type position in the facade.
    fn shared_types(
        ty: &crate::remote::RemoteType,
        shapes: &[crate::remote::DataShape],
        out: &mut Vec<(String, String)>,
    ) {
        match ty {
            crate::remote::RemoteType::Enum { name, dir, .. }
            | crate::remote::RemoteType::Struct { name, dir, .. } => {
                if !out.iter().any(|(seen, _)| seen == name) {
                    out.push((name.clone(), dir.clone()));
                }
            }
            crate::remote::RemoteType::Optional { value } => shared_types(value, shapes, out),
            crate::remote::RemoteType::Array { value, .. } => shared_types(value, shapes, out),
            _ => {
                let _ = shapes;
            }
        }
    }
    let mut data_types = Vec::new();
    if let Ok(resolved) =
        crate::remote::resolve_type(path, source, span.clone(), &type_text, config, shapes, 0)
    {
        shared_types(&resolved, shapes, &mut data_types);
    }
    Ok(ReplicatedField {
        index: 0,
        name: field.name.clone(),
        type_name: type_text,
        reactive: field.reactive,
        line: field.line,
        owner: qualified(schema),
        data_types,
    })
}

/// Collect every replicated class, enforcing the project-wide rules.
///
/// `enabled` is false when the `replication` plugin is not in `plugins`; the
/// annotation is then reported as reserved-and-unavailable, which is what
/// Round 1 did for `@remote` and what the docs promise.
pub fn collect(
    index: &ProjectIndex,
    config: &RemoteConfig,
    shapes: &[crate::remote::DataShape],
    enabled: bool,
    defaults: (f64, usize),
) -> Result<ReplicationManifest> {
    let mut classes: Vec<ReplicatedClass> = Vec::new();

    for class in index.classes() {
        let schema = &class.schema;
        if !is_replicated(schema) {
            continue;
        }
        let path = Path::new(&schema.file);
        let source = &class.source;
        let name = qualified(schema);
        let header_line = schema
            .fields
            .iter()
            .filter(|f| replicated(f))
            .map(|f| f.line)
            .min()
            .unwrap_or(1);
        let annotation_span = Span::line(source, header_line.saturating_sub(1).max(1));

        if !enabled {
            return Err(err(
                path,
                source,
                annotation_span,
                "MINT0121",
                "`@replicated` needs the replication plugin enabled",
                "add `replication` to `plugins` in mint.config",
            ));
        }
        if schema.side != Side::Server || !schema.explicit_side {
            return Err(err(
                path,
                source,
                annotation_span,
                "MINT1202",
                format!("`{name}` has replicated fields but is not a `@server` class"),
                "replication flows from the server to clients; mark the class `@server`",
            ));
        }

        let (rate, chunk) = match schema.annotation_args.get("replicated") {
            Some(text) => class_options(path, source, annotation_span.clone(), text, defaults)?,
            None => defaults,
        };

        // Inherited fields first, in parent order, then this class's own, in
        // declaration order (3.2.3). The index is the bit position, so it is
        // assigned after the merge, never per class.
        let mut fields: Vec<ReplicatedField> = Vec::new();
        let mut ancestors: Vec<String> = Vec::new();
        let mut cursor = Some(schema.parent.clone());
        while let Some(parent_name) = cursor {
            if ancestors.contains(&parent_name) {
                break;
            }
            let Some(parent) = index
                .classes()
                .iter()
                .find(|c| qualified(&c.schema) == parent_name || c.schema.name == parent_name)
            else {
                break;
            };
            ancestors.push(parent_name.clone());
            for field in parent.schema.fields.iter().filter(|f| replicated(f)) {
                fields.push(field_rules(
                    path,
                    source,
                    &parent.schema,
                    field,
                    config,
                    shapes,
                )?);
            }
            cursor = Some(parent.schema.parent.clone());
        }
        // The ancestor walk collects nearest-parent first; field order must be
        // root-first, so reverse the groups while keeping order inside a group.
        if !ancestors.is_empty() {
            let mut ordered: Vec<ReplicatedField> = Vec::new();
            let mut groups: BTreeMap<String, Vec<ReplicatedField>> = BTreeMap::new();
            let mut group_order: Vec<String> = Vec::new();
            for field in fields {
                if !groups.contains_key(&field.owner) {
                    group_order.push(field.owner.clone());
                }
                groups.entry(field.owner.clone()).or_default().push(field);
            }
            for owner in group_order.iter().rev() {
                ordered.extend(groups.remove(owner).unwrap_or_default());
            }
            fields = ordered;
        }
        for field in schema.fields.iter().filter(|f| replicated(f)) {
            fields.push(field_rules(path, source, schema, field, config, shapes)?);
        }

        if fields.len() > MAX_FIELDS {
            let last = fields[MAX_FIELDS].line;
            return Err(err(
                path,
                source,
                Span::line(source, last),
                "MINT1204",
                format!(
                    "`{name}` replicates {} fields, the limit is {MAX_FIELDS}",
                    fields.len()
                ),
                "the wire mask is 32 bits; group rarely-changing fields into a struct or drop some",
            ));
        }
        for (index, field) in fields.iter_mut().enumerate() {
            field.index = index;
        }

        let id = class_key(&name);
        if let Some(other) = classes.iter().find(|c| c.id == id) {
            return Err(err(
                path,
                source,
                annotation_span,
                "MINT1213",
                format!(
                    "`{name}` and `{}` have the same replication class key ({id})",
                    other.qualified_name
                ),
                "the key is a hash of the class name; rename one of the classes",
            ));
        }

        classes.push(ReplicatedClass {
            id,
            qualified_name: name,
            singleton: schema.is_system(),
            singleton_id: schema.is_system().then(|| singleton_id(id)),
            file: schema.file.clone(),
            line: schema
                .fields
                .iter()
                .find(|f| replicated(f))
                .map_or(1, |f| f.line),
            parent: Some(schema.parent.clone()).filter(|p| p != "Instance" && !p.is_empty()),
            visibility: Visibility::All,
            rate,
            chunk,
            fields,
        });
    }

    classes.sort_by(|a, b| a.qualified_name.cmp(&b.qualified_name));
    Ok(ReplicationManifest {
        ir_version: IR_VERSION,
        replicated_classes: classes,
    })
}

/// Record the class key and field indices on the schema so `mint schema` and the
/// editor can show them without reading the IR.
pub fn annotate_schemas(index: &mut ProjectIndex, manifest: &ReplicationManifest) {
    for class in index.classes_mut() {
        let name = qualified(&class.schema);
        let Some(replicated) = manifest.for_class(&name) else {
            continue;
        };
        class.schema.replication_id = Some(replicated.id);
        for field in class.schema.fields.iter_mut() {
            if let Some(known) = replicated.fields.iter().find(|f| f.name == field.name) {
                field.replication_index = Some(known.index);
            }
        }
    }
}

/// Write `remotes.ir.json`'s sibling, `replication.ir.json`, under the cache.
pub fn write_ir(root: &Path, cache: &Path, manifest: &ReplicationManifest) -> std::io::Result<()> {
    // Under the project root, like `remotes.ir.json`. `cache` is the configured
    // (relative) cache directory; joining it alone wrote the file relative to
    // the process's working directory, so `mint build some/project` from
    // anywhere else left `.mint/replication.ir.json` in the wrong place.
    let dir = root.join(cache);
    let path = dir.join("replication.ir.json");
    if manifest.is_empty() {
        // A project without replicated classes must not keep a stale IR that a
        // later incremental build could read.
        if path.exists() {
            std::fs::remove_file(&path)?;
        }
        return Ok(());
    }
    std::fs::create_dir_all(&dir)?;
    std::fs::write(&path, manifest.to_json())?;
    Ok(())
}

/// The client-facing module for a replicated class: the replica API, and nothing
/// else. Mirrors `<Class>Remotes.luau`, and for the same reason — a `@server`
/// class compiles into `out/server`, which a client cannot require, so the
/// client's view has to be a separate shared module (D077).
///
/// `shared` is the ReplicatedStorage folder that holds the generated tree.
pub fn render_replica_facade(class: &str, replicated: &ReplicatedClass, shared: &str) -> String {
    let mut out = String::new();
    out.push_str("--!strict\n");
    out.push_str("-- Generated by Mint from @replicated fields. Do not edit.\n");
    out.push_str(&format!(
        "-- A client's view of {class}: read-only replicas, no constructor and no server methods.\n"
    ));
    out.push_str(&format!(
        "local Replication = require(game:GetService(\"ReplicatedStorage\").{shared}.Mint.Replication)\n"
    ));
    // A Luau type annotation is in scope only if the module declaring it is
    // required in this file, so every shared enum/struct a field names is
    // imported here. Without these the replica type does not resolve and the
    // whole facade fails to type-check.
    let mut imported: Vec<&str> = Vec::new();
    for field in &replicated.fields {
        for (name, dir) in &field.data_types {
            if imported.contains(&name.as_str()) {
                continue;
            }
            imported.push(name);
            let path = if dir.is_empty() {
                format!("{shared}.{name}")
            } else {
                format!("{shared}.{}.{name}", dir.replace('/', "."))
            };
            out.push_str(&format!(
                "local {name} = require(game:GetService(\"ReplicatedStorage\").{path})\n"
            ));
        }
    }
    out.push('\n');
    out.push_str(&format!(
        "export type {class}Replica = {{\n\
         \x20   Id: number,\n\
         \x20   Destroyed: {{ Connect: (self: any, fn: (any) -> ()) -> any }},\n"
    ));
    for field in &replicated.fields {
        let mut ty = field.type_name.clone();
        for (name, _) in &field.data_types {
            // `CombatState` (the module) exports `type CombatState`, so the
            // annotation has to name it through the module.
            ty = replace_word(&ty, name, &format!("{name}.{name}"));
        }
        let signal = format!(
            "{}{}Changed",
            field
                .name
                .chars()
                .next()
                .unwrap_or_default()
                .to_ascii_uppercase(),
            field.name.chars().skip(1).collect::<String>()
        );
        out.push_str(&format!("    {}: {},\n    {signal}: {{ Connect: (self: any, fn: ({ty}, {ty}) -> ()) -> any }},\n", field.name, ty));
    }
    out.push_str("}\n\n");
    // Every entry point takes the class key from the descriptor the server
    // publishes, so the client never has to hard-code a hash.
    out.push_str(&format!("local CLASS = {}\n\n", replicated.id));
    // The spec has to be registered here, at *require* time, and nowhere else.
    // `describe` is the only thing that fills the runtime's `specs` table, so a
    // client that never called it resolved no class at all: the first Create of
    // any class was "unknown replication class key" and the rest of the batch was
    // dropped, which left `snapshot=false` forever and `Ready` never firing. The
    // server side has always described its classes in the compiled class body;
    // the client had no equivalent, so this line is that equivalent (D088).
    //
    // Field order is `index` order, i.e. mask bit order, and inherited fields come
    // first -- the same order `flush` builds values in.
    let mut fields: Vec<&ReplicatedField> = replicated.fields.iter().collect();
    fields.sort_by_key(|field| field.index);
    let field_names: Vec<String> = fields
        .iter()
        .map(|field| format!("\"{}\"", field.name))
        .collect();
    out.push_str(&format!(
        "Replication.describe(CLASS, \"{class}\", {{ {} }}, {})\n",
        field_names.join(", "),
        replicated.rate
    ));
    // The class signals, created when the facade is required rather than when the
    // runtime starts. A `[startup]` handler runs before `Replication.start`, and
    // `Enemy.Added:Connect(...)` there used to index nil at 0.000s of the phase
    // (the session-A `EnemyView:37` error). Signals are inert until they fire, so
    // creating them early costs a table each and nothing else.
    out.push_str(&format!(
        r#"
local __signals = Replication.signals(CLASS)

local {class}: any = {{}}
-- Arrival only: a handler connected after the snapshot does not see the objects
-- that already exist. `onEach` is the recommended API for that reason.
{class}.Added = __signals.added
-- Class-granularity removal, the mirror of `Destroyed` on a replica.
{class}.Removed = __signals.removed
"#
    ));
    for field in &fields {
        let mut signal_name = field.name.clone();
        if let Some(first) = signal_name.get_mut(0..1) {
            first.make_ascii_uppercase();
        }
        out.push_str(&format!(
            "-- Fires `(new, old, replica)` for every replica of this class.\n\
             {class}.{signal_name}Changed = Replication.changed(CLASS, \"{field}\")\n",
            class = class,
            signal_name = signal_name,
            field = field.name,
        ));
    }
    out.push_str(&format!(
        r#"
function {class}.onEach(fn: ({class}Replica) -> ()): any
    return Replication.onEach(CLASS, fn)
end

function {class}.getAll(): {{ {class}Replica }}
    return Replication.getAll(CLASS)
end

-- Keyed by replica id alone: the runtime keeps one counter for every class, so
-- an id is unique across all of them.
function {class}.getById(id: number): {class}Replica?
    return Replication.getById(id)
end

function {class}.count(): number
    return Replication.count(CLASS)
end

"#
    ));
    // The table above is built as `any`; returned as it is, every member of it
    // was `any` on a client, and `{class}.getById(id)` lost the `?` of its
    // result (Round 9 M0.4, row 4a). The type states what the functions above
    // declare; the signals stay `any`, as they were.
    out.push_str(&format!(
        "type {class}ReplicaClass = {{\n    Added: any,\n    Removed: any,\n"
    ));
    for field in &fields {
        let mut signal_name = field.name.clone();
        if let Some(first) = signal_name.get_mut(0..1) {
            first.make_ascii_uppercase();
        }
        out.push_str(&format!("    {signal_name}Changed: any,\n"));
    }
    out.push_str(&format!(
        "    onEach: (fn: ({class}Replica) -> ()) -> any,\n    getAll: () -> {{ {class}Replica }},\n    getById: (id: number) -> {class}Replica?,\n    count: () -> number,\n}}\n\nreturn {class} :: {class}ReplicaClass\n"
    ));
    out
}

/// The eagerly-created direct client view of a replicated System.
pub fn render_singleton_facade(
    class: &str,
    replicated: &ReplicatedClass,
    shared: &str,
    defaults: &[(String, String)],
    debug: bool,
) -> String {
    let mut out = format!(
        "--!strict\n-- Generated replicated System facade.\nlocal Replication = require(game:GetService(\"ReplicatedStorage\").{shared}.Mint.Replication)\n"
    );
    let mut imported = Vec::<&str>::new();
    for field in &replicated.fields {
        for (name, dir) in &field.data_types {
            if imported.contains(&name.as_str()) {
                continue;
            }
            imported.push(name);
            let folder = if dir.is_empty() {
                shared.to_owned()
            } else {
                format!("{shared}.{}", dir.replace('/', "."))
            };
            out.push_str(&format!(
                "local {name} = require(game:GetService(\"ReplicatedStorage\").{folder}.{name})\n"
            ));
        }
    }
    out.push_str(&format!("export type {class}Replica = {{\n"));
    for field in &replicated.fields {
        let mut ty = field.type_name.clone();
        for (name, _) in &field.data_types {
            ty = replace_word(&ty, name, &format!("{name}.{name}"));
        }
        let signal = format!(
            "{}{}Changed",
            field
                .name
                .chars()
                .next()
                .unwrap_or_default()
                .to_ascii_uppercase(),
            field.name.chars().skip(1).collect::<String>()
        );
        out.push_str(&format!("    {}: {ty},\n    {signal}: {{ Connect: (self: any, fn: ({ty}, {ty}) -> ()) -> any }},\n", field.name));
    }
    out.push_str("    onReady: (fn: () -> ()) -> any,\n    isReady: () -> boolean,\n}\n");
    let fields = replicated
        .fields
        .iter()
        .map(|field| format!("{:?}", field.name))
        .collect::<Vec<_>>()
        .join(", ");
    let values = defaults
        .iter()
        .map(|(name, value)| format!("[{name:?}] = {value}"))
        .collect::<Vec<_>>()
        .join(", ");
    out.push_str(&format!("local CLASS = {}\nReplication.describe(CLASS, {class:?}, {{ {fields} }}, {})\nlocal {class} = Replication.singleton(CLASS, {{ {values} }}, {debug})\nreturn {class} :: {class}Replica\n", replicated.id, replicated.rate));
    out
}

/// Replace whole-word occurrences of `word` in `text`. Used to qualify a shared
/// data type in an annotation without touching a longer identifier that happens
/// to contain it (`CombatState` inside `CombatStates`, say).
fn replace_word(text: &str, word: &str, replacement: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let bytes = text.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        let starts_here = text[index..].starts_with(word);
        let boundary_before =
            index == 0 || !bytes[index - 1].is_ascii_alphanumeric() && bytes[index - 1] != b'_';
        if starts_here && boundary_before {
            let after = index + word.len();
            let boundary_after = after == bytes.len()
                || !bytes[after].is_ascii_alphanumeric() && bytes[after] != b'_';
            if boundary_after {
                out.push_str(replacement);
                index = after;
                continue;
            }
        }
        let ch = text[index..].chars().next().invariant("valid utf-8");
        out.push(ch);
        index += ch.len_utf8();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Round 9 M0.4, row 4a: the facade is returned with a type, so a client
    /// sees `getById` as returning an optional replica (luau-lsp then reports
    /// an unchecked use; `type_strict_real` runs that against the real tool).
    #[test]
    fn the_replica_facade_is_returned_with_a_type() {
        let replicated = ReplicatedClass {
            id: 7,
            qualified_name: "Mob".into(),
            singleton: false,
            singleton_id: None,
            file: "src/Mob.mint".into(),
            line: 1,
            parent: None,
            visibility: Visibility::All,
            rate: 20.0,
            chunk: 50,
            fields: vec![ReplicatedField {
                index: 1,
                name: "hp".into(),
                type_name: "number".into(),
                reactive: false,
                line: 4,
                owner: "Mob".into(),
                data_types: Vec::new(),
            }],
        };
        let text = render_replica_facade("Mob", &replicated, "Shared");
        assert!(text.ends_with("return Mob :: MobReplicaClass\n"), "{text}");
        let declared = text
            .split("type MobReplicaClass = {")
            .nth(1)
            .expect("the type is declared");
        for member in [
            "Added: any,",
            "Removed: any,",
            "HpChanged: any,",
            "onEach: (fn: (MobReplica) -> ()) -> any,",
            "getAll: () -> { MobReplica },",
            "getById: (id: number) -> MobReplica?,",
            "count: () -> number,",
        ] {
            assert!(declared.contains(member), "{member} is missing: {declared}");
        }
        // Every function the module defines on the table is in the type.
        let defined = text.matches("\nfunction Mob.").count();
        assert_eq!(
            defined, 4,
            "a new function needs a line in the type: {text}"
        );
    }

    #[test]
    fn class_keys_are_stable_and_distinct() {
        assert_eq!(class_key("Enemy"), class_key("Enemy"));
        assert_ne!(class_key("Enemy"), class_key("EnemyView"));
        // Pinned to the published FNV-1a 32-bit result for "Enemy", so an
        // accidental algorithm change is a test failure rather than a silent
        // wire break in which every client rejects every batch.
        assert_eq!(class_key("Enemy"), 0x3be6_834b);
    }

    #[test]
    fn replicated_system_ir_v3_uses_stable_disjoint_singleton_ids() {
        let plugins = crate::plugins::PluginSet::load(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../..")
                .as_path(),
            &["replication".into()],
        )
        .unwrap();
        let sources = vec![
            (
                "GameState.mint".into(),
                "@server\nextends System\nclassName GameState\n@replicated var score: number = 0\n"
                    .into(),
            ),
            (
                "Enemy.mint".into(),
                "@server\nclassName Enemy\n@replicated var hp: number = 10\n".into(),
            ),
        ];
        let (index, _) = crate::project_loader::index_sources_with_plugins(
            &sources,
            Some(Side::Shared),
            &plugins,
        )
        .unwrap();
        let config = RemoteConfig::from_config(&crate::config::Config::default());
        let manifest = collect(&index, &config, &[], true, (20.0, 50)).unwrap();
        assert_eq!(manifest.ir_version, 3);
        let game = manifest.for_class("GameState").unwrap();
        let enemy = manifest.for_class("Enemy").unwrap();
        assert!(game.singleton);
        assert_eq!(game.singleton_id, Some((1u64 << 32) + u64::from(game.id)));
        assert!(!enemy.singleton && enemy.singleton_id.is_none());
        assert_eq!(singleton_id(0), 1u64 << 32);
        assert_eq!(singleton_id(u32::MAX), (1u64 << 33) - 1);
        assert_ne!(singleton_id(game.id), singleton_id(enemy.id));
        let json = serde_json::to_value(&manifest).unwrap();
        let entry = json["replicatedClasses"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["qualifiedName"] == "GameState")
            .unwrap();
        assert_eq!(entry["singleton"], true);
        assert_eq!(entry["singletonId"], game.singleton_id.unwrap());
        assert_eq!(ReplicationManifest::empty().ir_version, 3);
        assert!(
            include_str!("../../../runtime/Replication.luau")
                .contains("local Replication = { IR_VERSION = 3 }"),
            "runtime and compiler spec versions must agree"
        );
    }
    #[test]
    fn singleton_class_key_collisions_are_diagnosed() {
        let plugins =
            crate::plugins::PluginSet::load(Path::new("."), &["replication".into()]).unwrap();
        let a = "CbwdZ1SwoZ";
        let b = "C6CASoW4A3";
        assert_eq!(class_key(a), class_key(b));
        let sources = [a, b].into_iter().map(|name| (format!("{name}.mint").into(), format!("@server\nextends System\nclassName {name}\n@replicated var value: number = 0\n"))).collect::<Vec<_>>();
        let (index, _) = crate::project_loader::index_sources_with_plugins(
            &sources,
            Some(Side::Shared),
            &plugins,
        )
        .unwrap();
        let config = RemoteConfig::from_config(&crate::config::Config::default());
        let errors = collect(&index, &config, &[], true, (20.0, 50)).unwrap_err();
        assert_eq!(errors.0[0].code, "MINT1213");
        assert!(errors.0[0].message.contains(a) && errors.0[0].message.contains(b));
    }
    #[test]
    fn options_accept_each_key_and_reject_unknown_ones() {
        let path = Path::new("a.mint");
        let source = "@replicated(rate = 10)\nclassName A\n";
        let span = Span::line(source, 1);
        assert_eq!(
            class_options(path, source, span.clone(), "rate = 10", (20.0, 50)).unwrap(),
            (10.0, 50)
        );
        assert_eq!(
            class_options(path, source, span.clone(), "chunk = 5", (20.0, 50)).unwrap(),
            (20.0, 5)
        );
        let unknown =
            class_options(path, source, span.clone(), "bogus = 1", (20.0, 50)).unwrap_err();
        assert_eq!(unknown.0[0].code, "MINT1211");
        let range = class_options(path, source, span, "rate = 0", (20.0, 50)).unwrap_err();
        assert_eq!(range.0[0].code, "MINT1211");
    }
}
