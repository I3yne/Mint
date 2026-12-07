//! Assemble a side-aware project index from parsed sources before code generation.
use crate::invariant::Invariant;
use crate::{
    body::{
        ParamSpec, direct_service_references, event_references, free_references, prepass,
        type_references, typeof_value_references,
    },
    config::Side,
    diagnostics::{Diagnostic, Diagnostics, Result, Span},
    project::{ProjectClass, ProjectIndex},
    schema::MethodKind,
    skeleton::{self, ParsedClass},
};
use std::path::{Path, PathBuf};

/// Find a literal instance operation on an already-resolved System reference.
fn system_instance_member<'a>(
    words: &[&'a crate::lexer::Token<'a>],
    root: usize,
) -> Option<&'a crate::lexer::Token<'a>> {
    let position = words.iter().position(|token| token.span.start == root)?;
    let separator = *words.get(position + 1)?;
    let member = *words.get(position + 2)?;
    let dot = matches!(separator.text, "." | ":");
    let literal_index = separator.text == "["
        && member.kind == full_moon::tokenizer::TokenKind::StringLiteral
        && words
            .get(position + 3)
            .is_some_and(|token| token.text == "]");
    let name = member.text.trim_matches(['\"', '\'']);
    ((dot || literal_index) && matches!(name, "new" | "Destroy")).then_some(member)
}

/// A composed member is resolved through self, never as a same-named class.
fn composed_member(index: &ProjectIndex, parsed: &[ParsedClass], host: usize, name: &str) -> bool {
    index.components_from(host).any(|id| {
        let schema = &parsed[id].header.schema;
        schema
            .fields
            .iter()
            .any(|field| !field.private && field.name == name)
            || schema.signals.iter().any(|signal| signal.name == name)
            || schema
                .methods
                .iter()
                .any(|method| method.kind != MethodKind::Private && method.name == name)
            || composed_member(index, parsed, id, name)
    })
}

/// Parse every class, then resolve inheritance edges only after the complete
/// name table exists. Callers can use this without touching the filesystem.
pub fn index_sources(
    inputs: &[(PathBuf, String)],
    default_side: Option<Side>,
) -> Result<(ProjectIndex, Vec<ParsedClass>)> {
    index_sources_with_plugins(inputs, default_side, &crate::plugins::PluginSet::default())
}

pub fn index_sources_with_plugins(
    inputs: &[(PathBuf, String)],
    default_side: Option<Side>,
    plugins: &crate::plugins::PluginSet,
) -> Result<(ProjectIndex, Vec<ParsedClass>)> {
    index_project(inputs, default_side, plugins, &[])
}

/// Names a file declares, found without parsing it: the file stem plus any
/// `className`/`name`/`enum`/`struct`/`interface` line. Used only for files
/// that failed to load, to recognise errors elsewhere that follow from them.
pub(crate) fn declared_names(path: &Path, source: &str) -> Vec<String> {
    let mut names: Vec<String> = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .into_iter()
        .collect();
    for line in source.lines() {
        let mut words = line.split_whitespace();
        if matches!(
            words.next(),
            Some("className" | "name" | "enum" | "struct" | "interface")
        ) && let Some(name) = words.next()
            && crate::config::valid_identifier(name)
        {
            names.push(name.to_owned());
        }
    }
    names
}

/// True when `diagnostic` names a class whose file failed to load. Such a
/// class is absent from the index, so the only thing another file can report
/// about it is that it is missing, which the file's own error already says.
fn follows_from_missing(
    diagnostic: &Diagnostic,
    missing: &std::collections::BTreeSet<String>,
) -> bool {
    diagnostic
        .message
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .any(|word| missing.contains(word))
}

/// Mark every class that extends or composes a failed class as failed too.
fn spread_failures(parsed: &[ParsedClass], failed: &mut [bool]) {
    loop {
        let names: Vec<&str> = parsed
            .iter()
            .zip(failed.iter())
            .filter(|(_, failed)| **failed)
            .filter_map(|(class, _)| class.header.schema.class_name.as_deref())
            .collect();
        let mut changed = false;
        for (id, class) in parsed.iter().enumerate() {
            let schema = &class.header.schema;
            if !failed[id]
                && (names.contains(&schema.parent.as_str())
                    || schema
                        .components
                        .iter()
                        .any(|component| names.contains(&component.target.as_str())))
            {
                failed[id] = true;
                changed = true;
            }
        }
        if !changed {
            return;
        }
    }
}

/// Keep the errors of a whole-project pass, except those in a file whose class
/// already failed (or depends on one that did): those follow from the earlier
/// error.
fn absorb_barrier(
    found: Diagnostics,
    inputs: &[(PathBuf, String)],
    failed: &[bool],
    errors: &mut Diagnostics,
) {
    let skipped: Vec<String> = inputs
        .iter()
        .zip(failed)
        .filter(|(_, failed)| **failed)
        .map(|((path, _), _)| crate::paths::display_path(path))
        .collect();
    errors.0.extend(
        found
            .0
            .into_iter()
            .filter(|diagnostic| !skipped.contains(&diagnostic.file)),
    );
}

/// Luau syntax errors (`MINT0301`) in the bodies of one class, exactly as code
/// generation reports them. Indexing ignores them because code generation
/// reports them later; when indexing itself fails, code generation never runs,
/// so this is how they still reach the user in the same build.
pub(crate) fn body_syntax_errors(
    path: &Path,
    source: &str,
    class: &ParsedClass,
) -> Vec<Diagnostic> {
    let mut errors = Vec::new();
    for function in &class.functions {
        let body = &source[function.body.clone()];
        let Ok(lowered) = prepass::transform(path, body, source, function.body.start) else {
            continue;
        };
        let params = function
            .params
            .iter()
            .map(|parameter| ParamSpec {
                name: parameter.name.clone(),
                source_location: None,
            })
            .collect::<Vec<_>>();
        let wrapped = format!("\n{}", lowered.text);
        let Err(found) = free_references(&wrapped, &params, function.line) else {
            continue;
        };
        for diagnostic in found {
            if diagnostic.code != "MINT0301" {
                continue;
            }
            let span = if diagnostic.location.line <= function.line {
                Span::at_line_column(source, diagnostic.location.line, diagnostic.location.column)
            } else {
                lowered.original_span(
                    source,
                    function.body.start,
                    diagnostic.location.line - function.line,
                    diagnostic.location.column,
                )
            };
            errors.push(Diagnostic::error(
                "MINT0301",
                path,
                source,
                span,
                diagnostic.message,
                "Mint's parser (full-moon 3.0.0) does not support this syntax. Move this code into a plain .luau module and call it.",
            ));
        }
    }
    errors
}

fn is_reserved_class_member_name(name: &str) -> bool {
    matches!(
        name,
        "new"
            | "is"
            | "cast"
            | "Destroy"
            | "HasTag"
            | "AddTag"
            | "RemoveTag"
            | "maid"
            | "__fields"
            | "__ownedFields"
            | "__implements"
            | "__methods"
            | "__parent"
            | "__index"
            | "__pool"
            | "__mintGeneration"
            | "__mintReadyThread"
            | "__mintPluginDestroying"
            | "__plugin_init"
            | "__plugin_ready"
            | "__plugin_destroy"
    )
}

fn local_class_semantic_errors(
    path: &Path,
    source: &str,
    class: &ParsedClass,
    all_class_names: &[&str],
    enum_names: &[String],
    partial: bool,
) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    let schema = &class.header.schema;
    if schema.is_component() {
        for field in schema.fields.iter().filter(|f| f.reactive) {
            let ty = field
                .type_name
                .as_deref()
                .or(field.inferred_type.as_deref())
                .unwrap_or("");
            if !matches!(
                ty.trim(),
                "number" | "string" | "boolean" | "Vector2" | "Vector3"
            ) && !enum_names.iter().any(|name| name == ty.trim())
            {
                out.push(Diagnostic::error(
                    "MINT0721",
                    path,
                    source,
                    Span::line(source, field.line),
                    format!("reactive field '{}' has an unsupported type", field.name),
                    "use a supported reactive type",
                ));
            }
        }
        return out;
    }
    let aliases = crate::codegen::file_type_aliases(class, source);
    for field in schema.fields.iter().filter(|field| field.reactive) {
        let signal_name = format!(
            "{}{}Changed",
            field
                .name
                .chars()
                .next()
                .map(|c| c.to_ascii_uppercase())
                .unwrap_or_default(),
            &field.name[field.name.chars().next().map_or(0, char::len_utf8)..]
        );
        let ty = schema
            .signals
            .iter()
            .find(|signal| signal.name == signal_name)
            .and_then(|signal| signal.params.first())
            .and_then(|param| param.type_name.as_deref());
        if !ty.is_some_and(|ty| {
            matches!(
                ty.trim(),
                "number" | "string" | "boolean" | "Vector2" | "Vector3"
            ) || enum_names.iter().any(|name| name == ty.trim())
        }) && !(partial && ty.is_none())
        {
            out.push(Diagnostic::error(
                "MINT0721",
                path,
                source,
                Span::line(source, field.line),
                format!("reactive field '{}' has an unsupported type", field.name),
                "use number, string, boolean, Vector2, Vector3, or a supported enum",
            ));
        }
    }
    if schema.is_system() {
        for (field, decl) in schema
            .fields
            .iter()
            .zip(&class.fields)
            .filter(|(field, _)| !field.private)
        {
            if partial && decl.initializer.is_some() {
                continue;
            }
            let ty = field
                .type_name
                .clone()
                .or_else(|| field.inferred_type.clone())
                .or_else(|| {
                    decl.initializer.as_deref().and_then(|value| {
                        crate::codegen::infer_type(value, all_class_names, &aliases)
                    })
                });
            if ty.is_none() {
                out.push(Diagnostic::error(
                    "MINT0401",
                    path,
                    source,
                    Span::new(source, decl.range.start, decl.range.end),
                    format!("cannot infer type of '{}'", field.name),
                    "write an explicit type annotation",
                ));
            }
        }
        return out;
    }
    for (decl, metadata) in class
        .fields
        .iter()
        .zip(&schema.fields)
        .filter(|(_, f)| f.ready)
    {
        if metadata.is_static || decl.initializer.is_none() {
            out.push(Diagnostic::error(
                "MINT0101",
                path,
                source,
                Span::new(source, decl.range.start, decl.range.end),
                "@ready requires an instance field with an initializer",
                "remove static and provide an initial value",
            ));
        }
        if class.header.pooled {
            out.push(Diagnostic::error(
                "MINT0501",
                path,
                source,
                Span::new(source, decl.range.start, decl.range.end),
                "pooled classes cannot declare @ready fields",
                "remove pooled or @ready",
            ));
        }
    }
    for (field, decl) in schema.fields.iter().zip(&class.fields) {
        if !decl.synthetic && is_reserved_class_member_name(&field.name) {
            out.push(Diagnostic::error(
                "MINT0101",
                path,
                source,
                Span::new(source, decl.range.start, decl.range.end),
                format!("'{}' is reserved for generated class machinery", field.name),
                "rename this field",
            ));
        }
        if partial && decl.initializer.is_some() {
            continue;
        }
        let ty = field
            .type_name
            .clone()
            .or_else(|| field.inferred_type.clone())
            .or_else(|| {
                decl.initializer
                    .as_deref()
                    .and_then(|value| crate::codegen::infer_type(value, all_class_names, &aliases))
            })
            .or_else(|| {
                schema
                    .owned_fields
                    .iter()
                    .any(|owned| owned.name == field.name && owned.delegates.is_empty())
                    .then(|| "any".to_owned())
            });
        if ty.is_none() {
            out.push(Diagnostic::error(
                "MINT0401",
                path,
                source,
                Span::new(source, decl.range.start, decl.range.end),
                format!("cannot infer type of '{}'", field.name),
                "write an explicit type annotation",
            ));
        }
    }
    for f in &class.functions {
        if !f.handler && is_reserved_class_member_name(&f.name) {
            out.push(Diagnostic::error(
                "MINT0101",
                path,
                source,
                Span::new(source, f.header.start, f.header.end),
                format!("'{}' is reserved for generated class machinery", f.name),
                "rename this method",
            ));
        }
    }
    out
}

/// Index a project, collecting every independent error instead of stopping at
/// the first (Round 5 M3).
///
/// * Each file is parsed and checked on its own; a file that fails is left out
///   and the others continue.
/// * Each cross-file pass checks every class; a class that fails is skipped by
///   the later passes, together with the classes that extend or compose it.
/// * A whole-project pass (ownership order, component composition, interface
///   implementations, import cycles) that fails ends indexing: the passes
///   after it need its result.
///
/// `missing` names classes whose files could not even be read.
pub fn index_project(
    inputs: &[(PathBuf, String)],
    default_side: Option<Side>,
    plugins: &crate::plugins::PluginSet,
    missing: &[String],
) -> Result<(ProjectIndex, Vec<ParsedClass>)> {
    let mut index = ProjectIndex::default();
    let mut parsed = Vec::new();
    let mut errors = Diagnostics::default();
    let pre_enums: Vec<(Side, String, Vec<String>)> = inputs
        .iter()
        .filter_map(|(path, source)| {
            let (header, _) =
                crate::parser::parse_header_recovering(path, source, default_side, plugins).ok()?;
            if header.kind != crate::parser::FileKind::Enum {
                return None;
            }
            let (data, _) = crate::data_file::parse_recovering(path, source).ok()?;
            if data.kind != crate::data_file::DataKind::Enum || data.name.is_empty() {
                return None;
            }
            Some((
                header.schema.side,
                data.name,
                data.members.into_iter().map(|m| m.name).collect(),
            ))
        })
        .collect();
    // Positions in `inputs` of the files that parsed and were indexed.
    let mut loaded = Vec::new();
    // Names declared by files that did not load.
    let mut poisoned = std::collections::BTreeSet::new();
    for (position, (path, source)) in inputs.iter().enumerate() {
        let outcome: Result<ParsedClass> = (|| {
            let (header, mut file_errors) =
                crate::parser::parse_header_recovering(path, source, default_side, plugins)?;
            let mut class = if header.kind == crate::parser::FileKind::Class {
                let (mut parsed_class, class_errors) =
                    skeleton::parse_class_recovering(path, source, default_side, plugins)?;
                file_errors = class_errors;
                if !pre_enums.is_empty() {
                    let visible_enums: Vec<(String, Vec<String>)> = pre_enums
                        .iter()
                        .filter(|(eside, _, _)| parsed_class.header.schema.side.sees(eside))
                        .map(|(_, ename, members)| (ename.clone(), members.clone()))
                        .collect();
                    if !visible_enums.is_empty() {
                        let aliases = crate::codegen::file_type_aliases(&parsed_class, source);
                        let mut reactive_updates: Vec<(String, String)> = Vec::new();
                        for (field, decl) in parsed_class
                            .header
                            .schema
                            .fields
                            .iter_mut()
                            .zip(&parsed_class.fields)
                        {
                            if field.type_name.is_none()
                                && field.inferred_type.is_none()
                                && let Some(init) = decl.initializer.as_deref()
                                && let Some(ty) = crate::codegen::infer_type_with_enums(
                                    init,
                                    &[],
                                    &aliases,
                                    &visible_enums,
                                )
                            {
                                if field.reactive {
                                    let sig_name = format!(
                                        "{}{}Changed",
                                        field
                                            .name
                                            .chars()
                                            .next()
                                            .map(|c| c.to_ascii_uppercase())
                                            .unwrap_or_default(),
                                        &field.name
                                            [field.name.chars().next().map_or(0, char::len_utf8)..]
                                    );
                                    reactive_updates.push((sig_name, ty.clone()));
                                }
                                field.inferred_type = Some(ty);
                            }
                        }
                        for (sig_name, ty) in reactive_updates {
                            if let Some(sig) = parsed_class
                                .header
                                .schema
                                .signals
                                .iter_mut()
                                .find(|s| s.name == sig_name)
                            {
                                for param in &mut sig.params {
                                    if param.type_name.is_none() {
                                        param.type_name = Some(ty.clone());
                                    }
                                }
                            }
                        }
                    }
                }
                parsed_class
            } else if header.kind == crate::parser::FileKind::Interface {
                let (interface, iface_errors) =
                    crate::interface_file::parse_recovering(path, source)?;
                file_errors.extend(iface_errors);
                if !file_errors.0.is_empty() {
                    return Err(file_errors);
                }
                let mut header = header;
                header.schema.name = interface.name.clone();
                header.schema.class_name = Some(interface.name);
                for member in interface.members {
                    if member.signal {
                        header.schema.signals.push(crate::schema::Signal {
                            name: member.name,
                            params: member.params,
                            line: member.span.line,
                        });
                    } else {
                        header.schema.methods.push(crate::schema::Method {
                            name: member.name,
                            kind: MethodKind::Public,
                            params: member.params,
                            returns: member.returns,
                            annotations: vec![],
                            annotation_args: Default::default(),
                            line: member.span.line,
                            remote: None,
                        });
                    }
                }
                skeleton::ParsedClass {
                    header,
                    fields: vec![],
                    functions: vec![],
                    signal_ranges: vec![],
                    signal_param_spans: vec![],
                    passthrough: vec![],
                    annotation_ranges: vec![],
                    requirement_ranges: vec![],
                }
            } else {
                let (data, data_errors) = crate::data_file::parse_recovering(path, source)?;
                file_errors.extend(data_errors);
                if !file_errors.0.is_empty() {
                    return Err(file_errors);
                }
                let mut header = header;
                header.schema.name = data.name.clone();
                header.schema.class_name = Some(data.name);
                skeleton::ParsedClass {
                    header,
                    fields: vec![],
                    functions: vec![],
                    signal_ranges: vec![],
                    signal_param_spans: vec![],
                    passthrough: vec![],
                    annotation_ranges: vec![],
                    requirement_ranges: vec![],
                }
            };
            // Reject instance-only System headers before resolving the builtin base.
            // Full System lowering is still separate; these checks prevent invalid
            // programs from being mistaken for a missing parent in the meantime.
            if class.header.schema.parent == "System" {
                if class.header.pooled
                    || !class.header.schema.tags.is_empty()
                    || class.header.schema.dynamic_tags
                    || !class.header.schema.tracked_tags.is_empty()
                {
                    let tokens = crate::lexer::tokenize(path, source)?;
                    let (word, code, message) = if class.header.pooled {
                        (
                            "pooled",
                            "MINT1401",
                            "a System is a singleton and cannot be pooled",
                        )
                    } else {
                        (
                            "tags",
                            "MINT1402",
                            "a System is a singleton and cannot have instance tags",
                        )
                    };
                    let span = tokens
                        .iter()
                        .find(|token| {
                            !token.trivia
                                && token.text == word
                                && token.span.start < class.header.member_offset
                        })
                        .map(|token| token.span.clone())
                        .unwrap_or_default();
                    file_errors.push(Diagnostic::error(
                        code,
                        path,
                        source,
                        span,
                        message,
                        "remove this instance-only header from the System",
                    ));
                }
                if class.header.schema.side != Side::Server
                    && let Some(handler) = class
                        .functions
                        .iter()
                        .find(|f| f.handler && f.name == "Shutdown")
                {
                    file_errors.push(Diagnostic::error(
                        "MINT1403",
                        path,
                        source,
                        Span::new(source, handler.header.start, handler.header.end),
                        "System Shutdown runs on the server, not the client",
                        "move the shutdown handler to a server System or remove it",
                    ));
                }
            }
            if class.header.schema.parent == "System" {
                for (name, range) in class
                    .fields
                    .iter()
                    .map(|field| (&field.name, &field.range))
                    .chain(
                        class
                            .functions
                            .iter()
                            .filter(|function| !function.handler)
                            .map(|function| (&function.name, &function.header)),
                    )
                {
                    if matches!(name.as_str(), "new" | "Destroy") {
                        let tokens = crate::lexer::tokenize(path, &source[range.clone()])?;
                        let start = tokens
                            .iter()
                            .find(|token| !token.trivia && token.text == name)
                            .map_or(range.start, |token| range.start + token.span.start);
                        file_errors.push(Diagnostic::error(
                            "MINT1409",
                            path,
                            source,
                            Span::new(source, start, start + name.len()),
                            format!("a System has no '{name}' instance operation"),
                            "rename the member; Systems are module-level singletons",
                        ));
                    }
                }
                for function in &class.functions {
                    let body = &source[function.body.clone()];
                    if let Ok(lowered) = prepass::transform(path, body, source, function.body.start)
                    {
                        let params = function
                            .params
                            .iter()
                            .map(|parameter| ParamSpec {
                                name: parameter.name.clone(),
                                source_location: None,
                            })
                            .collect::<Vec<_>>();
                        let wrapped = format!("\n{}", lowered.text);
                        if let Ok(references) = free_references(&wrapped, &params, function.line)
                            && let Some(reference) = references.iter().find(|r| r.name == "self")
                        {
                            file_errors.push(Diagnostic::error(
                                "MINT1404",
                                path,
                                source,
                                lowered.original_span(
                                    source,
                                    function.body.start,
                                    reference.location.line.saturating_sub(function.line).max(1),
                                    reference.location.column,
                                ),
                                "a System has no implicit self",
                                "use bare member names in a System",
                            ));
                        }
                    }
                }
            }
            // The annotation is parsed now, but remains guarded until the binding
            // constructor and lifecycle integration are implemented.
            if class.header.schema.annotations.iter().any(|a| a == "bind") {
                let span = class
                    .header
                    .annotation_ranges
                    .iter()
                    .find(|range| source[(*range).clone()].starts_with("@bind"))
                    .map(|range| Span::new(source, range.start, range.end))
                    .unwrap_or_default();
                let schema = &class.header.schema;
                let argument = schema.annotation_args["bind"].trim();
                let problem = if !crate::config::valid_identifier(argument) {
                    Some("@bind requires exactly one replicated class name")
                } else if schema.side != Side::Client || !schema.explicit_side {
                    Some("a binding view must explicitly declare @client")
                } else if schema.is_system() || schema.is_component() {
                    Some("a binding view must be an Object class")
                } else if schema.parent != "Object" || !schema.components.is_empty() {
                    Some("binding views currently require a root Object without components")
                } else if class.header.pooled {
                    Some("a binding view cannot be pooled")
                } else if class
                    .functions
                    .iter()
                    .any(|f| f.name == "_init" && !f.params.is_empty())
                {
                    Some("a binding view _init cannot take parameters")
                } else if schema.fields.iter().any(|f| f.name == "target")
                    || schema.methods.iter().any(|m| m.name == "target")
                    || schema.signals.iter().any(|signal| signal.name == "target")
                {
                    Some("target is reserved for the binding replica")
                } else {
                    None
                };
                if let Some(problem) = problem {
                    file_errors.push(Diagnostic::error("MINT1501", path, source, span, problem, "use @client @bind(ReplicatedClass) on an unpooled Object with parameterless _init and no target member"));
                }
            }
            // Validate composition-specific prohibitions before parent resolution:
            // the mixin base is compiler-owned and must not be mistaken for the
            // unrelated tagged-instance plugin, nor own host-indexed wire fields.
            if class.header.schema.parent == "Component" {
                if class
                    .header
                    .schema
                    .annotations
                    .iter()
                    .any(|a| a == "component")
                {
                    let tokens = crate::lexer::tokenize(path, source)?;
                    let tokens: Vec<_> = tokens.iter().filter(|token| !token.trivia).collect();
                    let span = tokens
                        .windows(2)
                        .find(|pair| pair[0].text == "@" && pair[1].text == "component")
                        .map(|pair| Span::new(source, pair[0].span.start, pair[1].span.end))
                        .unwrap_or_default();
                    file_errors.push(Diagnostic::error(
                        "MINT1302",
                        path,
                        source,
                        span,
                        "a Component mixin cannot use @component tagged instance binding",
                        "remove @component from the mixin and apply it to a normal host class instead",
                    ));
                }
                for field in class
                    .header
                    .schema
                    .fields
                    .iter()
                    .filter(|field| field.annotations.iter().any(|a| a == "replicated"))
                {
                    file_errors.push(Diagnostic::error(
                        "MINT1303", path, source, Span::line(source, field.line),
                        format!("Component field '{}' cannot be @replicated", field.name),
                        "put the replicated field on the host and mutate it through a requires func implemented by the host",
                    ));
                }
            }
            if let Err(plugin_errs) = plugins.apply_fields(path, source, &mut class) {
                file_errors.extend(plugin_errs);
            }
            if !file_errors.0.is_empty() {
                if class.header.kind == crate::parser::FileKind::Class {
                    file_errors.0.extend(local_class_semantic_errors(
                        path,
                        source,
                        &class,
                        &[],
                        &[],
                        true,
                    ));
                    file_errors
                        .0
                        .extend(body_syntax_errors(path, source, &class));
                }
                return Err(file_errors);
            }
            let tokens = crate::lexer::tokenize(path, source)?;
            let tokens: Vec<_> = tokens.iter().filter(|token| !token.trivia).collect();
            let declaration = class
                .header
                .schema
                .class_name
                .as_ref()
                .and_then(|name| {
                    tokens
                        .windows(2)
                        .find(|pair| {
                            matches!(
                                pair[0].text,
                                "className" | "name" | "enum" | "struct" | "interface"
                            ) && pair[1].text == name
                                && !source[pair[0].span.end..pair[1].span.start].contains('\n')
                        })
                        .map(|pair| pair[1].span.clone())
                })
                .unwrap_or_else(|| Span::new(source, 0, 0));
            let declares_remote = class
                .header
                .schema
                .methods
                .iter()
                .any(|method| method.annotations.iter().any(|name| name == "remote"));
            let index_of = index.insert(ProjectClass {
                schema: class.header.schema.clone(),
                source: source.clone(),
                declaration,
            })?;
            if declares_remote {
                // Recorded here, not after the IR is built: side resolution runs
                // during indexing, and it is this flag that decides whether an
                // opposite-side reference is a facade import or a side error.
                index.mark_remote(index_of);
            }
            // Same rule for `@replicated`: the class generates `<Class>Replica.luau`
            // for every side, so a client naming it must resolve through the facade
            // rather than fail as an invisible class. Recorded at index time for the
            // same reason as above.
            let declares_replicated = class
                .header
                .schema
                .fields
                .iter()
                .any(|field| field.annotations.iter().any(|name| name == "replicated"));
            if declares_replicated {
                index.mark_replica(index_of);
            }
            Ok(class)
        })();
        match outcome {
            Ok(class) => {
                parsed.push(class);
                loaded.push(position);
            }
            Err(found) => {
                errors.extend(found);
                poisoned.extend(declared_names(path, source));
            }
        }
    }
    // A file that failed above is not in the index. The cross-file passes run
    // on the files that did load; anything they report that only follows from
    // a missing file is dropped at the end (`follows_from_missing`).
    poisoned.extend(missing.iter().cloned());
    poisoned.retain(|name| {
        !index
            .classes()
            .iter()
            .any(|class| class.schema.class_name.as_deref() == Some(name.as_str()))
    });
    let all_inputs = inputs;
    let subset: Vec<(PathBuf, String)>;
    let inputs: &[(PathBuf, String)] = if loaded.len() == inputs.len() {
        inputs
    } else {
        subset = loaded.iter().map(|&at| all_inputs[at].clone()).collect();
        &subset
    };
    let per_file_errors = errors.0.len();
    // A class that reported an error in one pass is skipped by the later ones,
    // and so is every class that extends or composes it: the later passes rely
    // on what the earlier ones established for that class.
    let mut failed = vec![false; parsed.len()];
    'cross: {
        // All classes are indexed now, so a binding may refer forward to its
        // replicated server target. Keep valid views guarded until lowering exists.
        for (id, class) in parsed.iter().enumerate() {
            if failed[id] {
                continue;
            }
            let outcome: Result<()> = (|| {
                let schema = &class.header.schema;
                if !schema.annotations.iter().any(|a| a == "bind") {
                    return Ok(());
                }
                let (path, source) = &inputs[id];
                let span = class
                    .header
                    .annotation_ranges
                    .iter()
                    .find(|range| source[(*range).clone()].starts_with("@bind"))
                    .map(|range| Span::new(source, range.start, range.end))
                    .unwrap_or_default();
                let target = schema.annotation_args["bind"].trim();
                let target_id = index
                    .classes()
                    .iter()
                    .enumerate()
                    .find_map(|(target_id, item)| {
                        (item.schema.class_name.as_deref() == Some(target)
                            && item.schema.side == Side::Server
                            && !item.schema.is_system()
                            && index.has_replicas(target_id))
                        .then_some(target_id)
                    });
                if target_id.is_none() {
                    return Err(Diagnostic::error(
                        "MINT1501",
                        path,
                        source,
                        span,
                        format!(
                            "binding target '{}' is not a replicated server class",
                            target
                        ),
                        "bind to a server Object class with replicated fields",
                    )
                    .into());
                }
                index
                    .add_value_import(id, target_id.invariant("validated target"))
                    .invariant("replica facade visible to client");
                Ok(())
            })();
            if let Err(found) = outcome {
                errors.extend(found);
                failed[id] = true;
            }
        }
        spread_failures(&parsed, &mut failed);
        if let Err(found) = crate::owned::resolve(inputs, &mut parsed, &mut index) {
            absorb_barrier(found, inputs, &failed, &mut errors);
            break 'cross;
        }
        if let Err(found) = crate::component::resolve_uses(inputs, &parsed, &mut index) {
            absorb_barrier(found, inputs, &failed, &mut errors);
            break 'cross;
        }
        for (id, class) in parsed.iter().enumerate() {
            if failed[id] {
                continue;
            }
            let outcome: Result<()> = (|| {
                let parent = &class.header.schema.parent;
                if parent == "Object" || parent == "System" || parent == "Component" {
                    // System is a compiler-owned base, not an importable class file.
                    return Ok(());
                }
                let side = &class.header.schema.side;
                let relative = inputs[id]
                    .0
                    .parent()
                    .unwrap_or(Path::new(""))
                    .join(parent)
                    .with_extension("mint");
                let target = index
                    .resolve(parent, side)
                    .or_else(|| inputs.iter().position(|(p, _)| *p == relative));
                let Some(target) = target else {
                    let present = index
                        .classes()
                        .iter()
                        .any(|entry| entry.schema.class_name.as_ref() == Some(parent));
                    let code = if present {
                        match side {
                            Side::Shared => "MINT0903",
                            Side::Server => "MINT0902",
                            Side::Client => "MINT0901",
                        }
                    } else {
                        "MINT0202"
                    };
                    return Err(Diagnostic::error(
                        code,
                        &inputs[id].0,
                        &inputs[id].1,
                        Span::new(&inputs[id].1, 0, 0),
                        format!(
                            "parent '{parent}' is not visible on the {} side",
                            side.as_str()
                        ),
                        "choose a visible parent or correct the side annotation",
                    )
                    .into());
                };
                if parsed[target].header.schema.is_component() {
                    let tokens = crate::lexer::tokenize(&inputs[id].0, &inputs[id].1)?;
                    let span = tokens
                        .iter()
                        .find(|token| {
                            !token.trivia
                                && token.text == parent
                                && token.span.start < class.header.member_offset
                        })
                        .map(|token| token.span.clone())
                        .unwrap_or_default();
                    return Err(Diagnostic::error(
                        "MINT1312",
                        &inputs[id].0,
                        &inputs[id].1,
                        span,
                        format!("Component '{}' cannot be subclassed", parent),
                        "use it with a use header instead of extends",
                    )
                    .into());
                }
                if parsed[target].header.schema.parent == "System" {
                    let tokens = crate::lexer::tokenize(&inputs[id].0, &inputs[id].1)?;
                    let span = tokens
                        .iter()
                        .find(|token| {
                            !token.trivia
                                && token.text == parent
                                && token.span.start < class.header.member_offset
                        })
                        .map(|token| token.span.clone())
                        .unwrap_or_default();
                    return Err(Diagnostic::error(
                        "MINT1405",
                        &inputs[id].0,
                        &inputs[id].1,
                        span,
                        format!("System '{parent}' cannot be subclassed"),
                        "declare an independent System or share state through a separate System or signal",
                    )
                    .into());
                }
                if parsed[target].header.kind != crate::parser::FileKind::Class {
                    return Err(Diagnostic::error(
                        "MINT0202",
                        &inputs[id].0,
                        &inputs[id].1,
                        Span::new(&inputs[id].1, 0, 0),
                        format!("'{}' is a data module, not a class", parent),
                        "extend a class instead of an enum or struct",
                    )
                    .into());
                }
                if !side.sees(&index.classes()[target].schema.side) {
                    return Err(Diagnostic::error(
                        "MINT0903",
                        &inputs[id].0,
                        &inputs[id].1,
                        Span::new(&inputs[id].1, 0, 0),
                        format!(
                            "parent '{parent}' is not visible on the {} side",
                            side.as_str()
                        ),
                        "use a parent visible to this side",
                    )
                    .into());
                }
                index
                    .add_import(id, target)
                    .invariant("validated class indices and sides");
                Ok(())
            })();
            if let Err(found) = outcome {
                errors.extend(found);
                failed[id] = true;
            }
        }
        spread_failures(&parsed, &mut failed);
        if let Err(found) =
            crate::interface_file::validate_implementations(inputs, &parsed, &mut index)
        {
            absorb_barrier(found, inputs, &failed, &mut errors);
            break 'cross;
        }
        // Discover value-level class references using lexical scope information.
        // Bodies that need the Mint prepass are deferred to the M2 parser gate.
        for (id, class) in parsed.iter().enumerate() {
            if failed[id] {
                continue;
            }
            let outcome: Result<()> = (|| {
                let schema = &class.header.schema;
                let inherited =
                    if matches!(schema.parent.as_str(), "Object" | "System" | "Component") {
                        None
                    } else {
                        let relative = inputs[id]
                            .0
                            .parent()
                            .unwrap_or(Path::new(""))
                            .join(&schema.parent)
                            .with_extension("mint");
                        index
                            .resolve(&schema.parent, &schema.side)
                            .or_else(|| inputs.iter().position(|(path, _)| *path == relative))
                            .map(|parent| &parsed[parent].header.schema)
                    };
                for function in &class.functions {
                    let file_locals = crate::codegen::file_locals_before(
                        class,
                        &inputs[id].1,
                        function.header.start,
                    );
                    let params = function
                        .params
                        .iter()
                        .map(|p| ParamSpec {
                            name: p.name.clone(),
                            source_location: None,
                        })
                        .collect::<Vec<_>>();
                    let original_body = &inputs[id].1[function.body.clone()];
                    let lowered = prepass::transform(
                        &inputs[id].0,
                        original_body,
                        &inputs[id].1,
                        function.body.start,
                    )?;
                    let body = format!("\n{}", lowered.text);
                    let lowered_tokens = crate::lexer::tokenize(&inputs[id].0, &lowered.text)?;
                    let words = lowered_tokens
                        .iter()
                        .filter(|token| !token.trivia && !token.text.is_empty())
                        .collect::<Vec<_>>();
                    if let Ok(references) = free_references(&body, &params, function.line) {
                        for reference in references {
                            if schema.fields.iter().any(|f| f.name == reference.name)
                                || schema
                                    .signals
                                    .iter()
                                    .any(|signal| signal.name == reference.name)
                                || schema.methods.iter().any(|m| m.name == reference.name)
                                || schema.requirements.iter().any(|r| r.name == reference.name)
                                || composed_member(&index, &parsed, id, &reference.name)
                                || inherited.is_some_and(|parent| {
                                    parent
                                        .signals
                                        .iter()
                                        .any(|signal| signal.name == reference.name)
                                        || parent.fields.iter().any(|field| {
                                            !field.private && field.name == reference.name
                                        })
                                        || parent.methods.iter().any(|method| {
                                            !matches!(method.kind, MethodKind::Private)
                                                && method.name == reference.name
                                        })
                                })
                                || file_locals.contains(&reference.name)
                                || crate::sides::is_service(&reference.name)
                            {
                                continue;
                            }
                            let target = if schema.is_system() && reference.name == schema.name {
                                Some(id)
                            } else {
                                index.resolve(&reference.name, &schema.side)
                            };
                            if let Some(target) = target {
                                if parsed[target].header.schema.is_component() {
                                    let root = Span::at_line_column(
                                        &lowered.text,
                                        reference
                                            .location
                                            .line
                                            .saturating_sub(function.line)
                                            .max(1),
                                        reference.location.column,
                                    )
                                    .start;
                                    if let Some(member) = system_instance_member(&words, root) {
                                        let start = function.body.start
                                            + lowered.original_offset(member.span.start);
                                        return Err(Diagnostic::error(
                                            "MINT1312",
                                            &inputs[id].0,
                                            &inputs[id].1,
                                            Span::new(&inputs[id].1, start, start + member.text.len()),
                                            "a Component cannot be constructed or destroyed directly",
                                            "compose it with use and construct or destroy its host",
                                        )
                                        .into());
                                    }
                                }
                                if parsed[target].header.schema.is_system() {
                                    let root = Span::at_line_column(
                                        &lowered.text,
                                        reference
                                            .location
                                            .line
                                            .saturating_sub(function.line)
                                            .max(1),
                                        reference.location.column,
                                    )
                                    .start;
                                    if let Some(member) = system_instance_member(&words, root) {
                                        let member_name = member.text.trim_matches(['\"', '\'']);
                                        let start = function.body.start
                                            + lowered.original_offset(member.span.start);
                                        return Err(Diagnostic::error("MINT1409", &inputs[id].0, &inputs[id].1, Span::new(&inputs[id].1, start, start + member.text.len()), format!("a System has no '{member_name}' instance operation"), "use the System module directly; it is not constructed or destroyed").into());
                                    }
                                }
                                if id != target
                                    && schema.parent == "System"
                                    && function.name == "_init"
                                    && !function.handler
                                    && parsed[target].header.schema.parent == "System"
                                {
                                    return Err(Diagnostic::error(
                                        "MINT1407",
                                        &inputs[id].0,
                                        &inputs[id].1,
                                        lowered.original_span(
                                            &inputs[id].1,
                                            function.body.start,
                                            reference.location.line.saturating_sub(function.line).max(1),
                                            reference.location.column,
                                        ),
                                        format!(
                                            "System _init cannot reference System '{}'",
                                            reference.name
                                        ),
                                        "move cross-System work to _ready, which runs in dependency order",
                                    )
                                    .into());
                                }
                                if id != target {
                                    index
                                        .add_value_import(id, target)
                                        .invariant("resolved visible class");
                                }
                            } else if index
                                .classes()
                                .iter()
                                .any(|c| c.schema.class_name.as_ref() == Some(&reference.name))
                            {
                                let code = match schema.side {
                                    Side::Shared => "MINT0903",
                                    Side::Server => "MINT0902",
                                    Side::Client => "MINT0901",
                                };
                                return Err(Diagnostic::error(
                                    code,
                                    &inputs[id].0,
                                    &inputs[id].1,
                                    lowered.original_span(
                                        &inputs[id].1,
                                        function.body.start,
                                        reference.location.line.saturating_sub(function.line).max(1),
                                        reference.location.column,
                                    ),
                                    format!(
                                        "class '{}' is not visible on the {} side",
                                        reference.name,
                                        schema.side.as_str()
                                    ),
                                    "move the reference to a compatible side or make the dependency shared",
                                )
                                .into());
                            }
                        }
                    }
                }
                Ok(())
            })();
            if let Err(found) = outcome {
                errors.extend(found);
                failed[id] = true;
            }
        }
        spread_failures(&parsed, &mut failed);
        // Initializers and parameter defaults also execute in class modules and
        // must contribute real dependency edges (including cycle detection).
        for (id, class) in parsed.iter().enumerate() {
            if failed[id] {
                continue;
            }
            let outcome: Result<()> = (|| {
                let schema = &class.header.schema;
                let mut expressions: Vec<(&str, usize, usize)> = Vec::new();
                for (field, metadata) in class.fields.iter().zip(&schema.fields) {
                    if let Some(ir) = &field.init_range {
                        let start_line = Span::new(&inputs[id].1, ir.start, ir.start).line;
                        expressions.push((&inputs[id].1[ir.clone()], ir.start, start_line));
                    } else if let Some(value) = field.initializer.as_deref() {
                        let at = field.range.start
                            + inputs[id].1[field.range.clone()].rfind(value).unwrap_or(0);
                        expressions.push((value, at, metadata.line));
                    }
                }
                for function in &class.functions {
                    let header = &inputs[id].1[function.header.clone()];
                    let mut offset = 0;
                    for (idx, parameter) in function.params.iter().enumerate() {
                        if let Some(dr) = function
                            .param_spans
                            .get(idx)
                            .and_then(|ps| ps.default_range.as_ref())
                        {
                            let start_line = Span::new(&inputs[id].1, dr.start, dr.start).line;
                            expressions.push((&inputs[id].1[dr.clone()], dr.start, start_line));
                        } else if let Some(value) = parameter.default.as_deref() {
                            let at = header[offset..]
                                .find(value)
                                .map(|n| n + offset)
                                .unwrap_or(0);
                            offset = at + value.len();
                            expressions.push((value, function.header.start + at, function.line));
                        }
                    }
                }
                for handler in class
                    .functions
                    .iter()
                    .filter(|function| function.handler && function.name.contains('.'))
                {
                    let at = handler.header.start
                        + inputs[id].1[handler.header.clone()]
                            .find(&handler.name)
                            .unwrap_or(0);
                    let at_line = Span::new(&inputs[id].1, at, at).line;
                    expressions.push((&handler.name, at, at_line));
                }
                for (expression, base, line) in expressions {
                    let file_locals =
                        crate::codegen::file_locals_before(class, &inputs[id].1, base);
                    let lowered =
                        prepass::transform(&inputs[id].0, expression, &inputs[id].1, base)?;
                    let body = format!("\nreturn {}", lowered.text);
                    let tokens = crate::lexer::tokenize(&inputs[id].0, &lowered.text)?;
                    let words = tokens
                        .iter()
                        .filter(|token| !token.trivia && !token.text.is_empty())
                        .collect::<Vec<_>>();
                    if let Ok(references) = free_references(&body, &[], line) {
                        for reference in references {
                            if crate::sides::is_service(&reference.name)
                                || file_locals.contains(&reference.name)
                                || schema.fields.iter().any(|f| f.name == reference.name)
                                || schema.methods.iter().any(|m| m.name == reference.name)
                                || schema.requirements.iter().any(|r| r.name == reference.name)
                                || composed_member(&index, &parsed, id, &reference.name)
                            {
                                continue;
                            }
                            let rel_line = reference.location.line.saturating_sub(line).max(1);
                            let column = if rel_line == 1 {
                                reference
                                    .location
                                    .column
                                    .saturating_sub("return ".len())
                                    .max(1)
                            } else {
                                reference.location.column.max(1)
                            };
                            let target = if schema.is_system() && reference.name == schema.name {
                                Some(id)
                            } else {
                                index.resolve(&reference.name, &schema.side)
                            };
                            if let Some(target) = target {
                                if parsed[target].header.schema.is_component() {
                                    let root =
                                        Span::at_line_column(&lowered.text, rel_line, column).start;
                                    if let Some(member) = system_instance_member(&words, root) {
                                        let start =
                                            base + lowered.original_offset(member.span.start);
                                        return Err(Diagnostic::error(
                                            "MINT1312",
                                            &inputs[id].0,
                                            &inputs[id].1,
                                            Span::new(&inputs[id].1, start, start + member.text.len()),
                                            "a Component cannot be constructed or destroyed directly",
                                            "compose it with use and construct or destroy its host",
                                        )
                                        .into());
                                    }
                                }
                                if parsed[target].header.schema.is_system() {
                                    let root =
                                        Span::at_line_column(&lowered.text, rel_line, column).start;
                                    if let Some(member) = system_instance_member(&words, root) {
                                        let start =
                                            base + lowered.original_offset(member.span.start);
                                        return Err(Diagnostic::error(
                                            "MINT1409",
                                            &inputs[id].0,
                                            &inputs[id].1,
                                            Span::new(
                                                &inputs[id].1,
                                                start,
                                                start + member.text.len(),
                                            ),
                                            "a System has no new or Destroy instance operation",
                                            "use the System module directly",
                                        )
                                        .into());
                                    }
                                }
                                if id != target {
                                    index
                                        .add_value_import(id, target)
                                        .invariant("resolved visible class");
                                }
                            } else if index
                                .classes()
                                .iter()
                                .any(|c| c.schema.class_name.as_ref() == Some(&reference.name))
                            {
                                let code = match schema.side {
                                    Side::Shared => "MINT0903",
                                    Side::Server => "MINT0902",
                                    Side::Client => "MINT0901",
                                };
                                return Err(Diagnostic::error(
                                    code,
                                    &inputs[id].0,
                                    &inputs[id].1,
                                    lowered.original_span(&inputs[id].1, base, rel_line, column),
                                    format!(
                                        "class '{}' is not visible on the {} side",
                                        reference.name,
                                        schema.side.as_str()
                                    ),
                                    "move the reference to a compatible side or make the dependency shared",
                                )
                                .into());
                            }
                        }
                    }
                }
                Ok(())
            })();
            if let Err(found) = outcome {
                errors.extend(found);
                failed[id] = true;
            }
        }
        spread_failures(&parsed, &mut failed);
        // Top-level Luau locals and plain local functions may use project classes
        // too; resolve their free names without scanning comments or table keys.
        for (id, class) in parsed.iter().enumerate() {
            if failed[id] {
                continue;
            }
            let outcome: Result<()> = (|| {
                let schema = &class.header.schema;
                let source = &inputs[id].1;
                for range in &class.passthrough {
                    let locals = crate::codegen::file_locals_before(class, source, range.start);
                    let declaration = &source[range.clone()];
                    let tokens = crate::lexer::tokenize(&inputs[id].0, declaration)?;
                    let words = tokens
                        .iter()
                        .filter(|token| !token.trivia && !token.text.is_empty())
                        .collect::<Vec<_>>();
                    if let Ok(references) = free_references(&format!("\n{declaration}"), &[], 1) {
                        for reference in references {
                            if locals.contains(&reference.name)
                                || crate::sides::is_service(&reference.name)
                                || schema.fields.iter().any(|f| f.name == reference.name)
                                || schema.methods.iter().any(|m| m.name == reference.name)
                                || schema.requirements.iter().any(|r| r.name == reference.name)
                                || composed_member(&index, &parsed, id, &reference.name)
                            {
                                continue;
                            }
                            let target = if schema.is_system() && reference.name == schema.name {
                                Some(id)
                            } else {
                                index.resolve(&reference.name, &schema.side)
                            };
                            if let Some(target) = target {
                                if parsed[target].header.schema.is_component() {
                                    let root = Span::at_line_column(
                                        declaration,
                                        reference.location.line.saturating_sub(1),
                                        reference.location.column,
                                    )
                                    .start;
                                    if let Some(member) = system_instance_member(&words, root) {
                                        let start = range.start + member.span.start;
                                        return Err(Diagnostic::error(
                                            "MINT1312",
                                            &inputs[id].0,
                                            source,
                                            Span::new(source, start, start + member.text.len()),
                                            "a Component cannot be constructed or destroyed directly",
                                            "compose it with use and construct or destroy its host",
                                        )
                                        .into());
                                    }
                                }
                                if parsed[target].header.schema.is_system() {
                                    let root = Span::at_line_column(
                                        declaration,
                                        reference.location.line.saturating_sub(1),
                                        reference.location.column,
                                    )
                                    .start;
                                    if let Some(member) = system_instance_member(&words, root) {
                                        let start = range.start + member.span.start;
                                        return Err(Diagnostic::error(
                                            "MINT1409",
                                            &inputs[id].0,
                                            source,
                                            Span::new(source, start, start + member.text.len()),
                                            "a System has no new or Destroy instance operation",
                                            "use the System module directly",
                                        )
                                        .into());
                                    }
                                }
                                if id != target {
                                    index
                                        .add_value_import(id, target)
                                        .invariant("resolved visible class");
                                }
                            } else if index.classes().iter().any(|entry| {
                                entry.schema.class_name.as_ref() == Some(&reference.name)
                            }) {
                                let code = match schema.side {
                                    Side::Shared => "MINT0903",
                                    Side::Server => "MINT0902",
                                    Side::Client => "MINT0901",
                                };
                                let local_span = Span::at_line_column(
                                    declaration,
                                    reference.location.line.saturating_sub(1),
                                    reference.location.column,
                                );
                                let span = Span::new(
                                    source,
                                    range.start + local_span.start,
                                    range.start + local_span.end,
                                );
                                return Err(Diagnostic::error(
                                    code,
                                    &inputs[id].0,
                                    source,
                                    span,
                                    format!(
                                        "class '{}' is not visible on the {} side",
                                        reference.name,
                                        schema.side.as_str()
                                    ),
                                    "move the reference to a compatible side or make the dependency shared",
                                )
                                .into());
                            }
                        }
                    }
                }
                Ok(())
            })();
            if let Err(found) = outcome {
                errors.extend(found);
                failed[id] = true;
            }
        }
        spread_failures(&parsed, &mut failed);
        // typeof contains value expressions. Resolve their free names using the
        // same lexical collector as ordinary code, without rewriting the type.
        for (id, class) in parsed.iter().enumerate() {
            if failed[id] {
                continue;
            }
            let outcome: Result<()> = (|| {
                let schema = &class.header.schema;
                let source = &inputs[id].1;
                let mut references: Vec<(String, usize)> = Vec::new();
                let mut type_expression = |ty: &str, base: usize| {
                    const PREFIX: &str = "type __MintType = ";
                    let chunk = format!("{PREFIX}{ty}");
                    if let Ok(found) = typeof_value_references(&chunk, &[]) {
                        references.extend(found.into_iter().filter_map(|(name, offset)| {
                            offset
                                .checked_sub(PREFIX.len())
                                .map(|offset| (name, base + offset))
                        }));
                    }
                };
                for (decl, field) in class.fields.iter().zip(&schema.fields) {
                    if let Some(ty) = field.type_name.as_deref() {
                        let at = source[decl.range.clone()]
                            .find(ty)
                            .map(|offset| decl.range.start + offset)
                            .unwrap_or(decl.range.start);
                        type_expression(ty, at);
                    }
                }
                if !matches!(schema.parent.as_str(), "Object" | "System") {
                    let relative = inputs[id]
                        .0
                        .parent()
                        .unwrap_or(Path::new(""))
                        .join(&schema.parent)
                        .with_extension("mint");
                    if let Some(parent) = index
                        .resolve(&schema.parent, &schema.side)
                        .or_else(|| inputs.iter().position(|(path, _)| *path == relative))
                    {
                        for handler in class.functions.iter().filter(|function| function.handler) {
                            if let Some(signal) = parsed[parent]
                                .header
                                .schema
                                .signals
                                .iter()
                                .find(|signal| signal.name == handler.name)
                            {
                                for (param, original) in handler.params.iter().zip(&signal.params) {
                                    if param.type_name.is_none()
                                        && let Some(ty) = original.type_name.as_deref()
                                    {
                                        type_expression(ty, handler.header.start);
                                    }
                                }
                            }
                        }
                    }
                }
                for (signal, range) in schema.signals.iter().zip(&class.signal_ranges) {
                    let Some(range) = range else { continue };
                    let header = &source[range.clone()];
                    let mut position = 0;
                    for ty in signal.params.iter().filter_map(|p| p.type_name.as_deref()) {
                        let at = header[position..]
                            .find(ty)
                            .map(|offset| position + offset)
                            .unwrap_or(0);
                        position = at + ty.len();
                        type_expression(ty, range.start + at);
                    }
                }
                for function in &class.functions {
                    let header = &source[function.header.clone()];
                    let mut position = 0;
                    for ty in function
                        .params
                        .iter()
                        .filter_map(|p| p.type_name.as_deref())
                        .chain(function.returns.as_deref())
                    {
                        let at = header[position..]
                            .find(ty)
                            .map(|offset| position + offset)
                            .unwrap_or(0);
                        position = at + ty.len();
                        type_expression(ty, function.header.start + at);
                    }
                }
                for range in &class.passthrough {
                    if let Ok(found) = typeof_value_references(&source[range.clone()], &[]) {
                        references.extend(
                            found
                                .into_iter()
                                .map(|(name, offset)| (name, range.start + offset)),
                        );
                    }
                }
                for function in &class.functions {
                    let lowered = prepass::transform(
                        &inputs[id].0,
                        &source[function.body.clone()],
                        source,
                        function.body.start,
                    )?;
                    let params = function
                        .params
                        .iter()
                        .map(|p| ParamSpec {
                            name: p.name.clone(),
                            source_location: None,
                        })
                        .collect::<Vec<_>>();
                    if let Ok(found) = typeof_value_references(&lowered.text, &params) {
                        references.extend(found.into_iter().map(|(name, offset)| {
                            (name, function.body.start + lowered.original_offset(offset))
                        }));
                    }
                }
                for (name, offset) in references {
                    let locals = crate::codegen::file_locals_before(class, source, offset);
                    if locals.contains(&name)
                        || schema.fields.iter().any(|f| f.name == name)
                        || schema.methods.iter().any(|m| m.name == name)
                    {
                        continue;
                    }
                    if let Some(target) = index.resolve(&name, &schema.side) {
                        if id != target {
                            index
                                .add_value_import(id, target)
                                .invariant("resolved visible class");
                        }
                    } else if index
                        .classes()
                        .iter()
                        .any(|entry| entry.schema.class_name.as_ref() == Some(&name))
                    {
                        let code = match schema.side {
                            Side::Shared => "MINT0903",
                            Side::Server => "MINT0902",
                            Side::Client => "MINT0901",
                        };
                        return Err(Diagnostic::error(
                            code,
                            &inputs[id].0,
                            source,
                            Span::new(source, offset, offset + name.len()),
                            format!(
                                "class '{name}' is not visible on the {} side",
                                schema.side.as_str()
                            ),
                            "move the reference to a compatible side or make the dependency shared",
                        )
                        .into());
                    }
                }
                Ok(())
            })();
            if let Err(found) = outcome {
                errors.extend(found);
                failed[id] = true;
            }
        }
        spread_failures(&parsed, &mut failed);
        // Type positions are a separate namespace from values. Traverse parsed
        // Luau type nodes rather than scanning text (which mistakes table keys,
        // generic binders and member names for classes).
        for (id, class) in parsed.iter().enumerate() {
            if failed[id] {
                continue;
            }
            let outcome: Result<()> = (|| {
                let schema = &class.header.schema;
                let source = &inputs[id].1;
                let locals = crate::codegen::file_locals(class, source);
                let aliases = crate::codegen::file_type_aliases(class, source);
                let mut refs: Vec<(crate::body::TypeReference, usize)> = Vec::new();
                let mut type_expression = |ty: &str, base: usize| {
                    const PREFIX: &str = "type __MintType = ";
                    let chunk = format!("{PREFIX}{ty}");
                    if let Some(found) = type_references(&chunk) {
                        refs.extend(found.into_iter().filter_map(|mut reference| {
                            reference.offset = reference.offset.checked_sub(PREFIX.len())?;
                            Some((reference, base))
                        }));
                    }
                };
                if class.header.kind == crate::parser::FileKind::Interface {
                    for ty in schema
                        .methods
                        .iter()
                        .flat_map(|method| {
                            method
                                .params
                                .iter()
                                .filter_map(|param| param.type_name.as_deref())
                                .chain(method.returns.as_deref())
                        })
                        .chain(schema.signals.iter().flat_map(|signal| {
                            signal
                                .params
                                .iter()
                                .filter_map(|param| param.type_name.as_deref())
                        }))
                    {
                        type_expression(ty, source.find(ty).unwrap_or(0));
                    }
                }
                for (decl, field) in class.fields.iter().zip(&schema.fields) {
                    if let Some(ty) = field.type_name.as_deref() {
                        let at = source[decl.range.clone()]
                            .find(ty)
                            .map(|offset| decl.range.start + offset)
                            .unwrap_or(decl.range.start);
                        type_expression(ty, at);
                    }
                }
                if !matches!(schema.parent.as_str(), "Object" | "System") {
                    let relative = inputs[id]
                        .0
                        .parent()
                        .unwrap_or(Path::new(""))
                        .join(&schema.parent)
                        .with_extension("mint");
                    if let Some(parent) = index
                        .resolve(&schema.parent, &schema.side)
                        .or_else(|| inputs.iter().position(|(path, _)| *path == relative))
                    {
                        for handler in class.functions.iter().filter(|function| function.handler) {
                            if let Some(signal) = parsed[parent]
                                .header
                                .schema
                                .signals
                                .iter()
                                .find(|signal| signal.name == handler.name)
                            {
                                for (param, original) in handler.params.iter().zip(&signal.params) {
                                    if param.type_name.is_none()
                                        && let Some(ty) = original.type_name.as_deref()
                                    {
                                        type_expression(ty, handler.header.start);
                                    }
                                }
                            }
                        }
                    }
                }
                for (signal, range) in schema.signals.iter().zip(&class.signal_ranges) {
                    let Some(range) = range else { continue };
                    let header = &source[range.clone()];
                    let mut position = 0;
                    for ty in signal.params.iter().filter_map(|p| p.type_name.as_deref()) {
                        let at = header[position..]
                            .find(ty)
                            .map(|offset| position + offset)
                            .unwrap_or(0);
                        position = at + ty.len();
                        type_expression(ty, range.start + at);
                    }
                }
                for function in &class.functions {
                    let header = &source[function.header.clone()];
                    let mut position = 0;
                    for ty in function
                        .params
                        .iter()
                        .filter_map(|p| p.type_name.as_deref())
                        .chain(function.returns.as_deref())
                    {
                        let at = header[position..]
                            .find(ty)
                            .map(|offset| position + offset)
                            .unwrap_or(0);
                        position = at + ty.len();
                        type_expression(ty, function.header.start + at);
                    }
                }
                for passthrough in &class.passthrough {
                    if let Some(found) = type_references(&source[passthrough.clone()]) {
                        refs.extend(
                            found
                                .into_iter()
                                .map(|reference| (reference, passthrough.start)),
                        );
                    }
                }
                for function in &class.functions {
                    let lowered = prepass::transform(
                        &inputs[id].0,
                        &source[function.body.clone()],
                        source,
                        function.body.start,
                    )?;
                    const PREFIX: &str = "local function __mint_type_body()\n";
                    let chunk = format!("{PREFIX}{}\nend", lowered.text);
                    if let Some(found) = type_references(&chunk) {
                        refs.extend(found.into_iter().filter_map(|mut reference| {
                            let offset = reference.offset.checked_sub(PREFIX.len())?;
                            reference.offset = lowered.original_offset(offset);
                            Some((reference, function.body.start))
                        }));
                    }
                }
                for (reference, base) in refs {
                    if aliases.contains(&reference.name) {
                        continue;
                    }
                    if locals.contains(&reference.name) && reference.module_qualified {
                        continue;
                    }
                    let span = Span::new(
                        source,
                        (base + reference.offset).min(source.len()),
                        (base + reference.offset + reference.name.len()).min(source.len()),
                    );
                    if let Some(target) = index.resolve(&reference.name, &schema.side) {
                        if id == target {
                            continue;
                        }
                        if locals.contains(&reference.name) {
                            return Err(Diagnostic::error("MINT0311", &inputs[id].0, source, span, format!("type '{}' conflicts with a file-local value needed for its class import", reference.name), "rename the file-local value or declare your own type alias").into());
                        }
                        // A class reachable only through its facade has no type here:
                        // the facade exports stubs, not the class. Using it as a type is
                        // a mistake even though a *value* reference to it would resolve.
                        if index.has_remotes(target)
                            && !schema.side.sees(&parsed[target].header.schema.side)
                        {
                            return Err(Diagnostic::error(
                                "MINT1011",
                                &inputs[id].0,
                                source,
                                span,
                                format!(
                                    "class '{}' is not visible on this side; only its @remote functions are callable",
                                    reference.name
                                ),
                                "call a remote instead, or move the shared type into a shared module",
                            )
                            .into());
                        }
                        index
                            .add_value_import(id, target)
                            .invariant("resolved visible class");
                    } else if index
                        .classes()
                        .iter()
                        .any(|entry| entry.schema.class_name.as_ref() == Some(&reference.name))
                    {
                        let code = match schema.side {
                            Side::Shared => "MINT0903",
                            Side::Server => "MINT0902",
                            Side::Client => "MINT0901",
                        };
                        return Err(Diagnostic::error(
                            code,
                            &inputs[id].0,
                            source,
                            span,
                            format!(
                                "class '{}' is not visible on the {} side",
                                reference.name,
                                schema.side.as_str()
                            ),
                            "move the reference to a compatible side or make the dependency shared",
                        )
                        .into());
                    }
                }
                Ok(())
            })();
            if let Err(found) = outcome {
                errors.extend(found);
                failed[id] = true;
            }
        }
        spread_failures(&parsed, &mut failed);
        // Infer service dependencies from unbound value references, plus explicit
        // service declarations. Data is provisional and must be Studio-verified.
        for (id, class) in parsed.iter().enumerate() {
            if failed[id] {
                continue;
            }
            let outcome: Result<()> = (|| {
                let schema = &class.header.schema;
                let source = &inputs[id].1;
                let locals = crate::codegen::file_locals(class, source);
                let mut candidates: Vec<(String, Span)> = Vec::new();
                let mut event_candidates: Vec<(String, Span)> = Vec::new();
                let mut direct_candidates: Vec<(String, Span)> = Vec::new();
                for name in &class.header.services {
                    let at = source.find(name).unwrap_or(0);
                    let span = Span::new(source, at, at + name.len());
                    if !crate::sides::is_service(name) {
                        return Err(Diagnostic::error(
                            "MINT0320",
                            &inputs[id].0,
                            source,
                            span,
                            format!("unknown Roblox service '{name}'"),
                            "use a service listed in data/services.json",
                        )
                        .into());
                    }
                    if locals.contains(name) {
                        return Err(Diagnostic::error(
                            "MINT0311",
                            &inputs[id].0,
                            source,
                            span,
                            format!("service '{name}' conflicts with a file-local binding"),
                            "rename the local or remove the explicit service declaration",
                        )
                        .into());
                    }
                    candidates.push((name.clone(), span));
                }
                for function in &class.functions {
                    let locals =
                        crate::codegen::file_locals_before(class, source, function.header.start);
                    let game_is_file_local = locals.iter().any(|name| name == "game")
                        || schema.fields.iter().any(|field| field.name == "game")
                        || schema.methods.iter().any(|method| method.name == "game");
                    let original = &source[function.body.clone()];
                    let lowered =
                        prepass::transform(&inputs[id].0, original, source, function.body.start)?;
                    let params = function
                        .params
                        .iter()
                        .map(|p| ParamSpec {
                            name: p.name.clone(),
                            source_location: None,
                        })
                        .collect::<Vec<_>>();
                    let body = format!("\n{}", lowered.text);
                    if let Ok(refs) = event_references(&body, &params, function.line) {
                        for reference in refs {
                            if locals.contains(&reference.receiver)
                                || schema.fields.iter().any(|f| f.name == reference.receiver)
                                || schema.methods.iter().any(|m| m.name == reference.receiver)
                            {
                                continue;
                            }
                            let span = lowered.original_span(
                                source,
                                function.body.start,
                                reference.location.line.saturating_sub(function.line).max(1),
                                reference.location.column,
                            );
                            event_candidates.push((reference.name, span));
                        }
                    }
                    if !game_is_file_local
                        && let Ok(refs) = direct_service_references(&body, &params, function.line)
                    {
                        for reference in refs {
                            let span = lowered.original_span(
                                source,
                                function.body.start,
                                reference.location.line.saturating_sub(function.line).max(1),
                                reference.location.column,
                            );
                            direct_candidates.push((reference.name, span));
                        }
                    }
                    if let Ok(refs) = free_references(&body, &params, function.line) {
                        for reference in refs {
                            if crate::sides::is_service(&reference.name)
                                && !locals.contains(&reference.name)
                                && !schema.fields.iter().any(|f| f.name == reference.name)
                                && !schema
                                    .signals
                                    .iter()
                                    .any(|signal| signal.name == reference.name)
                                && !schema.methods.iter().any(|m| m.name == reference.name)
                            {
                                let span = lowered.original_span(
                                    source,
                                    function.body.start,
                                    reference.location.line.saturating_sub(function.line).max(1),
                                    reference.location.column,
                                );
                                candidates.push((reference.name, span));
                            }
                        }
                    }
                }
                let mut expressions = Vec::new();
                for (field, metadata) in class.fields.iter().zip(&schema.fields) {
                    if let Some(ir) = &field.init_range {
                        let start_line = Span::new(source, ir.start, ir.start).line;
                        expressions.push((&source[ir.clone()], ir.start, start_line));
                    } else if let Some(value) = field.initializer.as_deref() {
                        expressions.push((
                            value,
                            field.range.start
                                + source[field.range.clone()].rfind(value).unwrap_or(0),
                            metadata.line,
                        ));
                    }
                }
                for function in &class.functions {
                    for (idx, param) in function.params.iter().enumerate() {
                        if let Some(dr) = function
                            .param_spans
                            .get(idx)
                            .and_then(|ps| ps.default_range.as_ref())
                        {
                            let start_line = Span::new(source, dr.start, dr.start).line;
                            expressions.push((&source[dr.clone()], dr.start, start_line));
                        } else if let Some(value) = param.default.as_deref() {
                            expressions.push((
                                value,
                                function.header.start
                                    + source[function.header.clone()].find(value).unwrap_or(0),
                                function.line,
                            ));
                        }
                    }
                }
                for handler in class
                    .functions
                    .iter()
                    .filter(|function| function.handler && function.name.contains('.'))
                {
                    let at = handler.header.start
                        + source[handler.header.clone()]
                            .find(&handler.name)
                            .unwrap_or(0);
                    let at_line = Span::new(source, at, at).line;
                    expressions.push((&handler.name, at, at_line));
                }
                for (value, base, line) in expressions {
                    let locals = crate::codegen::file_locals_before(class, source, base);
                    let game_is_file_local = locals.iter().any(|name| name == "game")
                        || schema.fields.iter().any(|field| field.name == "game")
                        || schema.methods.iter().any(|method| method.name == "game");
                    let lowered = prepass::transform(&inputs[id].0, value, source, base)?;
                    let body = format!("\nreturn {}", lowered.text);
                    if let Ok(refs) = event_references(&body, &[], line) {
                        for reference in refs {
                            if locals.contains(&reference.receiver)
                                || schema.fields.iter().any(|f| f.name == reference.receiver)
                                || schema.methods.iter().any(|m| m.name == reference.receiver)
                            {
                                continue;
                            }
                            let rel_line = reference.location.line.saturating_sub(line).max(1);
                            let column = if rel_line == 1 {
                                reference
                                    .location
                                    .column
                                    .saturating_sub("return ".len())
                                    .max(1)
                            } else {
                                reference.location.column.max(1)
                            };
                            event_candidates.push((
                                reference.name,
                                lowered.original_span(source, base, rel_line, column),
                            ));
                        }
                    }
                    if !game_is_file_local
                        && let Ok(refs) = direct_service_references(&body, &[], line)
                    {
                        for reference in refs {
                            let rel_line = reference.location.line.saturating_sub(line).max(1);
                            let column = if rel_line == 1 {
                                reference
                                    .location
                                    .column
                                    .saturating_sub("return ".len())
                                    .max(1)
                            } else {
                                reference.location.column.max(1)
                            };
                            direct_candidates.push((
                                reference.name,
                                lowered.original_span(source, base, rel_line, column),
                            ));
                        }
                    }
                    if let Ok(refs) = free_references(&body, &[], line) {
                        for reference in refs {
                            if crate::sides::is_service(&reference.name)
                                && !locals.contains(&reference.name)
                                && !schema.fields.iter().any(|f| f.name == reference.name)
                                && !schema.methods.iter().any(|m| m.name == reference.name)
                            {
                                let rel_line = reference.location.line.saturating_sub(line).max(1);
                                let column = if rel_line == 1 {
                                    reference
                                        .location
                                        .column
                                        .saturating_sub("return ".len())
                                        .max(1)
                                } else {
                                    reference.location.column.max(1)
                                };
                                candidates.push((
                                    reference.name,
                                    lowered.original_span(source, base, rel_line, column),
                                ));
                            }
                        }
                    }
                }
                for range in &class.passthrough {
                    let locals = crate::codegen::file_locals_before(class, source, range.start);
                    let game_is_file_local = locals.iter().any(|name| name == "game")
                        || schema.fields.iter().any(|field| field.name == "game")
                        || schema.methods.iter().any(|method| method.name == "game");
                    let declaration = &source[range.clone()];
                    if let Ok(refs) = event_references(&format!("\n{declaration}"), &[], 1) {
                        for reference in refs {
                            if locals.contains(&reference.receiver)
                                || schema.fields.iter().any(|f| f.name == reference.receiver)
                                || schema.methods.iter().any(|m| m.name == reference.receiver)
                            {
                                continue;
                            }
                            let local_span = Span::at_line_column(
                                declaration,
                                reference.location.line.saturating_sub(1),
                                reference.location.column,
                            );
                            event_candidates.push((
                                reference.name,
                                Span::new(
                                    source,
                                    range.start + local_span.start,
                                    range.start + local_span.end,
                                ),
                            ));
                        }
                    }
                    if !game_is_file_local
                        && let Ok(refs) =
                            direct_service_references(&format!("\n{declaration}"), &[], 1)
                    {
                        for reference in refs {
                            let local_span = Span::at_line_column(
                                declaration,
                                reference.location.line.saturating_sub(1),
                                reference.location.column,
                            );
                            direct_candidates.push((
                                reference.name,
                                Span::new(
                                    source,
                                    range.start + local_span.start,
                                    range.start + local_span.end,
                                ),
                            ));
                        }
                    }
                    if let Ok(references) = free_references(&format!("\n{declaration}"), &[], 1) {
                        for reference in references {
                            if crate::sides::is_service(&reference.name)
                                && !locals.contains(&reference.name)
                                && !schema.fields.iter().any(|f| f.name == reference.name)
                                && !schema.methods.iter().any(|m| m.name == reference.name)
                            {
                                let local_span = Span::at_line_column(
                                    declaration,
                                    reference.location.line.saturating_sub(1),
                                    reference.location.column,
                                );
                                candidates.push((
                                    reference.name,
                                    Span::new(
                                        source,
                                        range.start + local_span.start,
                                        range.start + local_span.end,
                                    ),
                                ));
                            }
                        }
                    }
                }
                for (name, span) in event_candidates {
                    if let Some(required) = crate::sides::event_required_side(&name)
                        && schema.side != required
                    {
                        let code = if required == Side::Server {
                            "MINT0901"
                        } else {
                            "MINT0902"
                        };
                        return Err(Diagnostic::error(
                            code,
                            &inputs[id].0,
                            source,
                            span,
                            format!("event '{name}' requires the {} side", required.as_str()),
                            "move this class to the required side",
                        )
                        .into());
                    }
                }
                for (name, span) in direct_candidates {
                    if let Some(required) = crate::sides::required_side(&name)
                        && schema.side != required
                    {
                        let code = if required == Side::Server {
                            "MINT0901"
                        } else {
                            "MINT0902"
                        };
                        return Err(Diagnostic::error(
                            code,
                            &inputs[id].0,
                            source,
                            span,
                            format!("service '{name}' requires the {} side", required.as_str()),
                            "move this class to the required side",
                        )
                        .into());
                    }
                }
                for (name, span) in candidates {
                    if let Some(required) = crate::sides::required_side(&name)
                        && schema.side != required
                    {
                        let code = if required == Side::Server {
                            "MINT0901"
                        } else {
                            "MINT0902"
                        };
                        return Err(Diagnostic::error(
                            code,
                            &inputs[id].0,
                            source,
                            span,
                            format!("service '{name}' requires the {} side", required.as_str()),
                            "move this class to the required side",
                        )
                        .into());
                    }
                    index.add_service(id, &name);
                }
                for handler in &schema.ons {
                    let event = handler
                        .target
                        .strip_prefix("RunService.")
                        .unwrap_or(&handler.target);
                    if let Some(required) = crate::sides::event_required_side(event)
                        && schema.side != required
                    {
                        return Err(Diagnostic::error(
                            "MINT0710",
                            &inputs[id].0,
                            source,
                            Span::line(source, handler.line),
                            format!("event '{event}' requires the {} side", required.as_str()),
                            "move this class to the required side",
                        )
                        .into());
                    }
                }
                Ok(())
            })();
            if let Err(found) = outcome {
                errors.extend(found);
                failed[id] = true;
            }
        }
        spread_failures(&parsed, &mut failed);
        // Data field types and defaults can reference other project modules too.
        for (id, class) in parsed
            .iter()
            .enumerate()
            .filter(|(_, class)| class.header.kind == crate::parser::FileKind::Struct)
        {
            if failed[id] {
                continue;
            }
            let outcome: Result<()> = (|| {
                let (path, source) = &inputs[id];
                let data = crate::data_file::parse(path, source)?;
                for member in &data.members {
                    let mut names = Vec::new();
                    if let Some(ty) = member.type_name.as_deref() {
                        let chunk = format!("type __MintField = {ty}");
                        if let Some(found) = type_references(&chunk) {
                            names.extend(found.into_iter().map(|reference| reference.name));
                        }
                    }
                    if let Some(default) = member.default.as_deref()
                        && let Ok(found) = free_references(&format!("\nreturn {default}"), &[], 1)
                    {
                        names.extend(found.into_iter().map(|reference| reference.name));
                    }
                    for name in names {
                        if data.members.iter().any(|field| field.name == name) || name == data.name
                        {
                            continue;
                        }
                        if let Some(target) = index.resolve(&name, &class.header.schema.side) {
                            if target != id {
                                index
                                    .add_value_import(id, target)
                                    .invariant("visible data dependency");
                            }
                        } else if index
                            .classes()
                            .iter()
                            .any(|entry| entry.schema.class_name.as_deref() == Some(&name))
                        {
                            return Err(Diagnostic::error(
                                "MINT0903",
                                path,
                                source,
                                member.span.clone(),
                                format!(
                                    "data dependency '{name}' is not visible on the shared side"
                                ),
                                "use a shared dependency",
                            )
                            .into());
                        } else if crate::sides::is_service(&name) {
                            if let Some(side) = crate::sides::required_side(&name) {
                                return Err(Diagnostic::error(
                                    "MINT0903",
                                    path,
                                    source,
                                    member.span.clone(),
                                    format!("service '{name}' requires the {} side", side.as_str()),
                                    "use a shared service in data modules",
                                )
                                .into());
                            }
                            index.add_service(id, &name);
                        }
                    }
                }
                Ok(())
            })();
            if let Err(found) = outcome {
                errors.extend(found);
                failed[id] = true;
            }
        }
        spread_failures(&parsed, &mut failed);
        if let Err(found) = index.check_cycles().finish() {
            absorb_barrier(found, inputs, &failed, &mut errors);
            break 'cross;
        }
        for (id, class) in parsed.iter().enumerate() {
            if failed[id] {
                continue;
            }
            let outcome: Result<()> = (|| {
                let parent = &class.header.schema.parent;
                if parent == "Object" || parent == "System" {
                    // System is a compiler-owned base, not an importable class file.
                    return Ok(());
                }
                let side = &class.header.schema.side;
                let relative = inputs[id]
                    .0
                    .parent()
                    .unwrap_or(Path::new(""))
                    .join(parent)
                    .with_extension("mint");
                if let Some(target) = index
                    .resolve(parent, side)
                    .or_else(|| inputs.iter().position(|(p, _)| *p == relative))
                    && parsed[target].header.schema.parent != "Object"
                {
                    return Err(Diagnostic::error(
                        "MINT0201",
                        &inputs[id].0,
                        &inputs[id].1,
                        Span::new(&inputs[id].1, 0, 0),
                        "inheritance exceeds one user-class level",
                        "extend Object or a direct child of Object",
                    )
                    .into());
                }
                Ok(())
            })();
            if let Err(found) = outcome {
                errors.extend(found);
                failed[id] = true;
            }
        }
        spread_failures(&parsed, &mut failed);
        // Check inherited visibility and override declarations against the indexed
        // parent before any output is emitted.
        for (id, class) in parsed.iter().enumerate() {
            if failed[id] {
                continue;
            }
            let outcome: Result<()> = (|| {
                let schema = &class.header.schema;
                let parent_id = if matches!(schema.parent.as_str(), "Object" | "System") {
                    None
                } else {
                    let relative = inputs[id]
                        .0
                        .parent()
                        .unwrap_or(Path::new(""))
                        .join(&schema.parent)
                        .with_extension("mint");
                    index
                        .resolve(&schema.parent, &schema.side)
                        .or_else(|| inputs.iter().position(|(p, _)| *p == relative))
                };
                let parent = parent_id.map(|n| &parsed[n].header.schema);
                let visible_methods: Vec<_> = parent
                    .into_iter()
                    .flat_map(|p| p.methods.iter())
                    .filter(|m| !matches!(m.kind, MethodKind::Private))
                    .collect();
                for owned in &schema.owned_fields {
                    for name in &owned.delegates {
                        if visible_methods.iter().any(|method| method.name == *name)
                            || parent.is_some_and(|parent| {
                                parent.fields.iter().any(|field| field.name == *name)
                                    || parent.signals.iter().any(|signal| signal.name == *name)
                            })
                        {
                            return Err(Diagnostic::error(
                                "MINT1315",
                                &inputs[id].0,
                                &inputs[id].1,
                                Span::at_line_column(&inputs[id].1, owned.line, owned.column),
                                format!("delegate '{}' conflicts with an inherited member", name),
                                "choose a different delegated method",
                            )
                            .into());
                        }
                    }
                }
                for function in class.functions.iter().filter(|function| !function.handler) {
                    let inherited = visible_methods.iter().find(|m| m.name == function.name);
                    let span = Span::new(&inputs[id].1, function.header.start, function.header.end);
                    if inherited.is_some() && !matches!(function.kind, MethodKind::Override) {
                        return Err(Diagnostic::error(
                            "MINT0210",
                            &inputs[id].0,
                            &inputs[id].1,
                            span,
                            format!(
                                "'{}' overrides a parent method without 'override'",
                                function.name
                            ),
                            "add override before func",
                        )
                        .into());
                    }
                    if inherited.is_none() && matches!(function.kind, MethodKind::Override) {
                        let hint = crate::diagnostics::did_you_mean(
                            &function.name,
                            visible_methods.iter().map(|m| m.name.as_str()),
                        )
                        .map(|s| format!("; did you mean '{s}'?"))
                        .unwrap_or_default();
                        return Err(Diagnostic::error(
                            "MINT0211",
                            &inputs[id].0,
                            &inputs[id].1,
                            span,
                            format!("'{}' has no matching parent method{hint}", function.name),
                            "remove override or choose an existing parent method",
                        )
                        .into());
                    }
                    if inherited.is_some_and(|m| matches!(m.kind, MethodKind::Static))
                        && matches!(function.kind, MethodKind::Override)
                    {
                        return Err(Diagnostic::error(
                            "MINT0211",
                            &inputs[id].0,
                            &inputs[id].1,
                            span,
                            "overriding a static function with an instance function is unsupported",
                            "choose a different name",
                        )
                        .into());
                    }
                }
                if let Some(parent) = parent {
                    for field in &class.fields {
                        if parent.fields.iter().any(|f| f.name == field.name) {
                            return Err(Diagnostic::error(
                                "MINT0210",
                                &inputs[id].0,
                                &inputs[id].1,
                                Span::new(&inputs[id].1, field.range.start, field.range.end),
                                format!("field '{}' conflicts with an inherited field", field.name),
                                "rename the child field",
                            )
                            .into());
                        }
                    }
                    let inaccessible: Vec<_> = parent
                        .fields
                        .iter()
                        .filter(|f| f.private)
                        .map(|f| f.name.as_str())
                        .chain(
                            parent
                                .methods
                                .iter()
                                .filter(|m| matches!(m.kind, MethodKind::Private))
                                .map(|m| m.name.as_str()),
                        )
                        .collect();
                    for function in &class.functions {
                        let original = &inputs[id].1[function.body.clone()];
                        let lowered = prepass::transform(
                            &inputs[id].0,
                            original,
                            &inputs[id].1,
                            function.body.start,
                        )?;
                        let params: Vec<_> = function
                            .params
                            .iter()
                            .map(|p| ParamSpec {
                                name: p.name.clone(),
                                source_location: None,
                            })
                            .collect();
                        let body = format!("\n{}", lowered.text);
                        if let Ok(references) = free_references(&body, &params, function.line) {
                            for reference in references {
                                if inaccessible.contains(&reference.name.as_str())
                                    && !schema.fields.iter().any(|f| f.name == reference.name)
                                    && !schema.methods.iter().any(|m| m.name == reference.name)
                                {
                                    return Err(Diagnostic::error(
                                        "MINT0212",
                                        &inputs[id].0,
                                        &inputs[id].1,
                                        lowered.original_span(
                                            &inputs[id].1,
                                            function.body.start,
                                            reference
                                                .location
                                                .line
                                                .saturating_sub(function.line)
                                                .max(1),
                                            reference.location.column,
                                        ),
                                        format!("parent member '{}' is private", reference.name),
                                        "use a public parent method instead",
                                    )
                                    .into());
                                }
                            }
                        }
                        let tokens = crate::lexer::tokenize(&inputs[id].0, original)?;
                        let tokens: Vec<_> = tokens
                            .iter()
                            .filter(|t| !t.trivia && !t.text.is_empty())
                            .collect();
                        for window in tokens.windows(3) {
                            if matches!(window[0].text, "self" | "super")
                                && matches!(window[1].text, "." | ":")
                                && inaccessible.contains(&window[2].text)
                            {
                                return Err(Diagnostic::error(
                                    "MINT0212",
                                    &inputs[id].0,
                                    &inputs[id].1,
                                    Span::new(
                                        &inputs[id].1,
                                        function.body.start + window[2].span.start,
                                        function.body.start + window[2].span.end,
                                    ),
                                    format!("parent member '{}' is private", window[2].text),
                                    "use a public parent method instead",
                                )
                                .into());
                            }
                        }
                    }
                }
                Ok(())
            })();
            if let Err(found) = outcome {
                errors.extend(found);
                failed[id] = true;
            }
        }
        spread_failures(&parsed, &mut failed);
        // MINT1010: a facade exposes only the stubs, so a member used through it must
        // be a remote. This runs as one pass at the end rather than three times
        // inside the reference loops, because those loops see three different span
        // sources and the member name is only in the written text.
        for (id, class) in parsed.iter().enumerate() {
            if failed[id] {
                continue;
            }
            let outcome: Result<()> = (|| {
                let schema = &class.header.schema;
                if schema.side == Side::Shared {
                    return Ok(());
                }
                for target in index.value_imports_from(id) {
                    if !index.has_remotes(target)
                        || schema.side.sees(&parsed[target].header.schema.side)
                    {
                        continue;
                    }
                    check_facade_members(
                        &inputs[id].0,
                        &inputs[id].1,
                        class,
                        schema,
                        &parsed[target].header.schema,
                    )?;
                }
                // MINT1209: a replica's fields are read-only. The runtime raises in debug
                // and ignores the write in release, so this is the only place the caller
                // learns before shipping. Separate from MINT1010 because the target is a
                // replica facade rather than a remotes facade, and the fix is different:
                // ask the server to change it, do not move the field.
                for target in index.value_imports_from(id) {
                    if !index.has_replicas(target)
                        || schema.side.sees(&parsed[target].header.schema.side)
                    {
                        continue;
                    }
                    check_replica_writes(
                        &inputs[id].0,
                        &inputs[id].1,
                        class,
                        schema,
                        &parsed[target].header.schema,
                    )?;
                }
                Ok(())
            })();
            if let Err(found) = outcome {
                errors.extend(found);
                failed[id] = true;
            }
        }
        spread_failures(&parsed, &mut failed);
    }
    if errors.0.is_empty() {
        return Ok((index, parsed));
    }
    // Something failed, so code generation will not run. It is the stage that
    // reports Luau syntax errors inside bodies and per-class field/member
    // errors, and those are independent of everything above, so report them
    // now rather than one build later.
    let cascades: Vec<Diagnostic> = errors.0.split_off(per_file_errors);
    errors.0.extend(
        cascades
            .into_iter()
            .filter(|diagnostic| !follows_from_missing(diagnostic, &poisoned)),
    );
    let mut all_class_names: Vec<&str> = index
        .classes()
        .iter()
        .filter_map(|c| c.schema.class_name.as_deref())
        .collect();
    for p in &poisoned {
        if !all_class_names.contains(&p.as_str()) {
            all_class_names.push(p.as_str());
        }
    }
    let enum_names: Vec<String> = parsed
        .iter()
        .filter(|c| c.header.kind == crate::parser::FileKind::Enum)
        .filter_map(|c| c.header.schema.class_name.clone())
        .collect();
    for (id, ((path, source), class)) in inputs.iter().zip(&parsed).enumerate() {
        if !failed[id] && class.header.kind == crate::parser::FileKind::Class {
            errors.0.extend(
                local_class_semantic_errors(
                    path,
                    source,
                    class,
                    &all_class_names,
                    &enum_names,
                    false,
                )
                .into_iter()
                .filter(|d| !follows_from_missing(d, &poisoned)),
            );
        }
        errors.0.extend(body_syntax_errors(path, source, class));
    }
    Err(errors)
}

/// Reports `MINT1010` for `<class>.<member>` where `member` is not a remote.
///
/// The analyzer rejects the access anyway, but only this knows the fix, and it
/// can point at the member instead of the whole call.
fn check_facade_members(
    path: &Path,
    source: &str,
    class: &crate::skeleton::ParsedClass,
    schema: &crate::schema::ClassSchema,
    target: &crate::schema::ClassSchema,
) -> Result<()> {
    let name = match target.class_name.as_deref() {
        Some(name) => name,
        None => return Ok(()),
    };
    let remotes: std::collections::BTreeSet<&str> = target
        .methods
        .iter()
        .filter(|method| method.annotations.iter().any(|a| a == "remote"))
        .map(|method| method.name.as_str())
        .collect();
    // Every region the class pastes through verbatim, which is where calls live.
    // Comments and strings are excluded by only reading passthrough ranges and
    // function bodies, never the whole file.
    let mut regions: Vec<std::ops::Range<usize>> = class.passthrough.clone();
    regions.extend(schema.methods.iter().filter_map(|method| {
        class
            .functions
            .iter()
            .find(|function| function.name == method.name)
            .map(|function| function.body.clone())
    }));
    let mut blocked: Vec<(usize, String)> = Vec::new();
    for range in regions {
        let body = &source[range.clone()];
        let mut from = 0;
        while let Some(offset) = body[from..].find(name) {
            let at = from + offset;
            from = at + name.len();
            // A member reference, not a prefix of a longer identifier.
            if at > 0 {
                let before = body.as_bytes()[at - 1];
                if before.is_ascii_alphanumeric() || before == b'_' {
                    continue;
                }
            }
            let Some(after) = body[from..].strip_prefix('.') else {
                continue;
            };
            let member: String = after
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            if member.is_empty() || remotes.contains(member.as_str()) {
                continue;
            }
            blocked.push((range.start + at, member));
        }
    }
    let Some((at, member)) = blocked.into_iter().next() else {
        return Ok(());
    };
    Err(Diagnostic::error(
        "MINT1010",
        path,
        source,
        Span::new(source, at, at + name.len() + 1 + member.len()),
        format!("class '{name}' is server-side; only its @remote functions are callable here"),
        format!(
            "'{member}' is not @remote: call a remote, or move '{member}' into a shared module"
        ),
    )
    .into())
}
/// Reports `MINT1209` for a client writing a replicated field through the facade.
///
/// Only the *assignment* forms are caught: `<Class>.field = x`, `+=`, and the
/// indexed form. A call like `<Class>.count()` is a read and must stay legal.
/// Debug builds also raise at the call site (the runtime guard), so this is the
/// compile-time half of the same rule -- and the only half that exists in release.
fn check_replica_writes(
    path: &Path,
    source: &str,
    class: &crate::skeleton::ParsedClass,
    schema: &crate::schema::ClassSchema,
    target: &crate::schema::ClassSchema,
) -> Result<()> {
    let name = match target.class_name.as_deref() {
        Some(name) => name,
        None => return Ok(()),
    };
    // Replicated field names are what a write could target.
    let replicated: std::collections::BTreeSet<&str> = target
        .fields
        .iter()
        .filter(|field| field.annotations.iter().any(|a| a == "replicated"))
        .map(|field| field.name.as_str())
        .collect();
    if replicated.is_empty() {
        return Ok(());
    }
    if target.is_system() {
        let fields = replicated
            .iter()
            .map(|name| (*name).to_owned())
            .collect::<Vec<_>>();
        for function in &class.functions {
            if function.params.iter().any(|param| param.name == name) {
                continue;
            }
            let range = &function.body;
            let lowered = prepass::transform(path, &source[range.clone()], source, range.start)?;
            // A body that is not Luau is skipped here; its syntax error is
            // reported when the body is compiled.
            let Some(writes) =
                crate::body::replication::try_collect_for_root(&lowered.text, &fields, name)
            else {
                continue;
            };
            if let Some(write) = writes.first() {
                let at = range.start + lowered.original_offset(write.start);
                return Err(Diagnostic::error(
                    "MINT1209",
                    path,
                    source,
                    Span::new(source, at, at + name.len()),
                    format!(
                        "'{name}.{}' is replicated, so a client cannot assign to it",
                        write.field
                    ),
                    "the server owns the field; send a request to the server instead",
                )
                .into());
            }
        }
        return Ok(());
    }
    let mut regions: Vec<std::ops::Range<usize>> = class.passthrough.clone();
    regions.extend(schema.methods.iter().filter_map(|method| {
        class
            .functions
            .iter()
            .find(|function| function.name == method.name)
            .map(|function| function.body.clone())
    }));
    let mut found: Option<(usize, String)> = None;
    for range in regions {
        let body = &source[range.clone()];
        let mut from = 0;
        while let Some(offset) = body[from..].find(name) {
            let at = from + offset;
            from = at + name.len();
            if at > 0 {
                let before = body.as_bytes()[at - 1];
                if before.is_ascii_alphanumeric() || before == b'_' {
                    continue;
                }
            }
            let Some(after) = body[from..].strip_prefix('.') else {
                continue;
            };
            let member: String = after
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            if !replicated.contains(member.as_str()) {
                continue;
            }
            // An assignment, not a read: after the member, optional spaces, then
            // one of the assignment operators. `==` and `~=` are comparisons.
            let rest = after[member.len()..].trim_start();
            let assigns = ["=", "+=", "-=", "*=", "/=", "%=", "^=", "..="]
                .iter()
                .any(|op| {
                    rest.starts_with(op)
                        && !rest.starts_with(&format!("{op}="))
                        && (op != &"=" || !rest.starts_with("=="))
                });
            if assigns {
                found = Some((range.start + at, member));
                break;
            }
        }
        if found.is_some() {
            break;
        }
    }
    let Some((at, member)) = found else {
        return Ok(());
    };
    Err(Diagnostic::error(
        "MINT1209",
        path,
        source,
        Span::new(source, at, at + name.len() + 1 + member.len()),
        format!("'{name}.{member}' is replicated, so a client cannot assign to it"),
        format!(
            "the server owns '{member}'; send a request the server handles instead of writing the replica"
        ),
    )
    .into())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn input(name: &str, s: &str) -> (PathBuf, String) {
        (PathBuf::from(name), s.into())
    }
    #[test]
    fn resolves_forward_parent_and_detects_cycles() {
        let sources = vec![
            input("C.mint", "extends Base\nclassName Child\n"),
            input("B.mint", "className Base\n"),
        ];
        let (idx, _) = index_sources(&sources, Some(Side::Shared)).unwrap();
        assert_eq!(idx.classes().len(), 2);
        let sources = vec![
            input("A.mint", "className Alpha\nextends Beta\n"),
            input("B.mint", "className Beta\nextends Alpha\n"),
        ];
        let e = index_sources(&sources, Some(Side::Shared)).unwrap_err();
        assert_eq!(e.0[0].code, "MINT0601");
    }
    #[test]
    fn binding_header_rejects_invalid_view_declarations() {
        let plugins =
            crate::plugins::PluginSet::load(std::path::Path::new("."), &["replication".into()])
                .unwrap();
        for text in [
            "@client\n@bind()\nclassName View\n",
            "@client\n@bind(Enemy, Other)\nclassName View\n",
            "@server\n@bind(Enemy)\nclassName View\n",
            "@client\n@bind(Enemy)\nextends Component\n",
            "@client\n@bind(Enemy)\nextends Base\n",
            "@client\n@bind(Enemy)\nuse Trait\n",
            "@client\n@bind(Enemy)\npooled 2\n",
            "@client\n@bind(Enemy)\nfunc _init(value: number)\nend\n",
            "@client\n@bind(Enemy)\nvar target: number = 1\n",
        ] {
            let error = index_sources_with_plugins(
                &[input("View.mint", text)],
                Some(Side::Shared),
                &plugins,
            )
            .unwrap_err();
            assert_eq!(error.0[0].code, "MINT1501", "{text}");
        }
    }

    #[test]
    fn binding_target_must_be_a_replicated_server_class() {
        let plugins =
            crate::plugins::PluginSet::load(std::path::Path::new("."), &["replication".into()])
                .unwrap();
        let view = input("View.mint", "@client\n@bind(Enemy)\nclassName View\n");
        for target in [
            None,
            Some("@server\nclassName Enemy\n"),
            Some("@client\nclassName Enemy\n@replicated var hp: number = 1\n"),
            Some("@server\nextends System\nclassName Enemy\n@replicated var hp: number = 1\n"),
        ] {
            let mut inputs = vec![view.clone()];
            if let Some(source) = target {
                inputs.push(input("Enemy.mint", source));
            }
            assert_eq!(
                index_sources_with_plugins(&inputs, Some(Side::Shared), &plugins)
                    .unwrap_err()
                    .0[0]
                    .code,
                "MINT1501"
            );
        }
        let target = input(
            "Enemy.mint",
            "@server\nclassName Enemy\n@replicated var hp: number = 1\n",
        );
        let (index, parsed) =
            index_sources_with_plugins(&[view, target], Some(Side::Shared), &plugins).unwrap();
        assert!(index.value_imports_from(0).any(|id| id == 1));
        assert!(
            parsed[0]
                .header
                .schema
                .fields
                .iter()
                .any(|field| field.name == "target" && field.type_name.as_deref() == Some("Enemy"))
        );
    }

    #[test]
    fn system_instance_headers_and_client_shutdown_are_rejected_at_source() {
        for (source, code, line, col) in [
            ("extends System\npooled 5\n", "MINT1401", 2, 1),
            ("extends System\ntags Enemy\n", "MINT1402", 2, 1),
            (
                "@client\nextends System\non Shutdown()\nend\n",
                "MINT1403",
                3,
                1,
            ),
            ("extends System\non Shutdown()\nend\n", "MINT1403", 2, 1),
        ] {
            let errors =
                index_sources(&[input("SystemTest.mint", source)], Some(Side::Shared)).unwrap_err();
            assert_eq!(errors.0[0].code, code);
            assert_eq!(errors.0[0].span.line, line);
            assert_eq!(errors.0[0].span.column, col);
        }
        // The checks do not apply to ordinary tagged or pooled classes.
        assert!(
            index_sources(
                &[input("Enemy.mint", "tags Enemy\npooled 5\n")],
                Some(Side::Shared)
            )
            .is_ok()
        );
    }
    #[test]
    fn system_rejects_implicit_self_without_flagging_other_self_properties() {
        let input_self = input(
            "Service.mint",
            "extends System\nfunc Tick()\n    print(self.hp)\nend\n",
        );
        let errors = index_sources(&[input_self], Some(Side::Shared)).unwrap_err();
        assert_eq!(errors.0[0].code, "MINT1404");
        assert_eq!(errors.0[0].span.line, 3);
        assert_eq!(errors.0[0].span.column, 11);
        assert!(errors.0[0].fix.contains("bare member"));
        let property = input(
            "Service.mint",
            "extends System\nfunc Tick(obj: any)\n    print(obj.self)\nend\n",
        );
        assert!(index_sources(&[property], Some(Side::Shared)).is_ok());
    }
    #[test]
    fn systems_resolve_graph_and_reject_subclassing() {
        let sources = vec![
            input(
                "Score.mint",
                "@server\nextends System\nclassName Score\nfunc Ping()\nend\n",
            ),
            input(
                "Wave.mint",
                "@server\nextends System\nclassName Wave\nfunc Tick()\n    Score.Ping()\nend\n",
            ),
        ];
        let (index, _) = index_sources(&sources, Some(Side::Shared)).unwrap();
        assert_eq!(
            index.dependency_layers(&[0, 1]).unwrap(),
            vec![vec![0], vec![1]]
        );
        let reserved = vec![input("Any.mint", "className System\n")];
        let errors = index_sources(&reserved, Some(Side::Shared)).unwrap_err();
        assert_eq!(errors.0[0].code, "MINT1406");
        assert_eq!(errors.0[0].span.line, 1);
        assert_eq!(errors.0[0].span.column, 11);
        let child = vec![
            sources[0].clone(),
            input("Child.mint", "@server\nextends Score\n"),
        ];
        let errors = index_sources(&child, Some(Side::Shared)).unwrap_err();
        assert_eq!(errors.0[0].code, "MINT1405");
        assert_eq!(errors.0[0].span.line, 2);
        assert_eq!(errors.0[0].span.column, 9);
        let cycle = vec![
            input(
                "A.mint",
                "extends System\nclassName A\nfunc Tick()\n    B.Ping()\nend\n",
            ),
            input(
                "B.mint",
                "extends System\nclassName B\nfunc Ping()\n    A.Tick()\nend\n",
            ),
        ];
        let errors = index_sources(&cycle, Some(Side::Shared)).unwrap_err();
        assert_eq!(errors.0[0].code, "MINT0601");
        assert_eq!(errors.0[0].span.line, 2);
        assert_eq!(errors.0[0].span.column, 11);
        assert!(errors.0[0].message.contains("A -> B -> A"));
    }
    #[test]
    fn system_instance_operations_rejected_without_flagging_shadowed_names() {
        let system = input("Score.mint", "extends System\nclassName Score\n");
        for (expr, col) in [
            ("Score.new()", 11),
            ("Score:Destroy()", 11),
            ("Score[\"new\"]()", 11),
        ] {
            let caller = input("Caller.mint", &format!("func Work()\n    {expr}\nend\n"));
            let errors = index_sources(&[system.clone(), caller], Some(Side::Shared)).unwrap_err();
            assert_eq!(errors.0[0].code, "MINT1409");
            assert_eq!((errors.0[0].span.line, errors.0[0].span.column), (2, col));
        }
        for (source, line, column) in [
            ("var x: any = Score.new()\n", 1, 20),
            ("local x = Score.Destroy\n", 1, 17),
        ] {
            let errors = index_sources(
                &[system.clone(), input("Caller.mint", source)],
                Some(Side::Shared),
            )
            .unwrap_err();
            assert_eq!(
                (
                    errors.0[0].code,
                    errors.0[0].span.line,
                    errors.0[0].span.column
                ),
                ("MINT1409", line, column)
            );
        }
        let shadow = input(
            "Caller.mint",
            "func Work(Score: any)\n    Score.new()\nend\n",
        );
        assert!(index_sources(&[system.clone(), shadow], Some(Side::Shared)).is_ok());
        for source in [
            "extends System\nvar x: any = Score.new()\n",
            "extends System\nlocal x = Score.Destroy\n",
        ] {
            let errors =
                index_sources(&[input("Score.mint", source)], Some(Side::Shared)).unwrap_err();
            assert_eq!(errors.0[0].code, "MINT1409");
        }
        let dynamic = input(
            "Caller.mint",
            "local new = \"other\"\nfunc Work()\n    print(Score[new])\nend\n",
        );
        assert!(index_sources(&[system.clone(), dynamic], Some(Side::Shared)).is_ok());
        let own = input(
            "Score.mint",
            "extends System\nfunc Work()\n    Score.new()\nend\n",
        );
        assert_eq!(
            index_sources(&[own], Some(Side::Shared)).unwrap_err().0[0].code,
            "MINT1409"
        );
        let declaration = input("Score.mint", "extends System\nfunc Destroy()\nend\n");
        let errors = index_sources(&[declaration], Some(Side::Shared)).unwrap_err();
        assert_eq!(
            (
                errors.0[0].code,
                errors.0[0].span.line,
                errors.0[0].span.column
            ),
            ("MINT1409", 2, 6)
        );
    }
    #[test]
    fn system_init_rejects_other_system_references_but_respects_scope() {
        let other = input(
            "Score.mint",
            "extends System\nclassName Score\nfunc Ping()\nend\n",
        );
        let bad = input(
            "Wave.mint",
            "extends System\nfunc _init()\n    Score.Ping()\nend\n",
        );
        let error = index_sources(&[other.clone(), bad], Some(Side::Shared)).unwrap_err();
        assert_eq!(error.0[0].code, "MINT1407");
        assert_eq!((error.0[0].span.line, error.0[0].span.column), (3, 5));
        let shadow = input(
            "Wave.mint",
            "extends System\nfunc _init(Score: any)\n    Score.Ping()\nend\nfunc _ready()\n    Score.Ping()\nend\n",
        );
        assert!(index_sources(&[other, shadow], Some(Side::Shared)).is_ok());
    }
    #[test]
    fn component_replication_and_tag_annotation_are_rejected_with_locations() {
        let plugins = crate::plugins::PluginSet::load(
            Path::new("."),
            &["component".into(), "replication".into()],
        )
        .unwrap();
        let tagged = vec![input(
            "Health.mint",
            "-- @component in a comment\n@component(\"Enemy\")\nextends Component\n",
        )];
        let errors = index_sources_with_plugins(&tagged, Some(Side::Shared), &plugins).unwrap_err();
        assert_eq!(errors.0[0].code, "MINT1302");
        assert_eq!(errors.0[0].span.line, 2);
        assert_eq!(errors.0[0].span.column, 1);
        assert!(errors.0[0].message.contains("tagged instance"));
        let replicated = vec![input(
            "Health.mint",
            "extends Component\n@replicated var hp: number = 100\n",
        )];
        let errors =
            index_sources_with_plugins(&replicated, Some(Side::Shared), &plugins).unwrap_err();
        assert_eq!(errors.0[0].code, "MINT1303");
        assert_eq!(errors.0[0].span.line, 2);
        assert_eq!(errors.0[0].span.column, 1);
        assert!(errors.0[0].fix.contains("requires func"));
        // A reactive field is legal on a separately compiled Component.
        let reactive = vec![input(
            "Health.mint",
            "extends Component\nreactive var hp: number = 100\n",
        )];
        assert!(index_sources_with_plugins(&reactive, Some(Side::Shared), &plugins).is_ok());
    }
    #[test]
    fn component_name_is_reserved_at_its_declaration() {
        let sources = vec![input(
            "Tagged.mint",
            "-- Component mentioned in a comment\nclassName Component\n",
        )];
        let errors = index_sources(&sources, Some(Side::Shared)).unwrap_err();
        let error = &errors.0[0];
        assert_eq!(error.code, "MINT1301");
        assert_eq!(error.span.line, 2);
        assert_eq!(error.span.column, 11);
        assert!(error.message.contains("reserved"));
        assert!(error.fix.contains("@component"));
        let allowed = vec![input("Tagged.mint", "className TaggedEnemy\n")];
        assert!(index_sources(&allowed, Some(Side::Shared)).is_ok());
    }
    #[test]
    fn rejects_side_and_depth() {
        let sources = vec![
            input("A.mint", "@server\nclassName Alpha\n"),
            input("B.mint", "className Beta\nextends Alpha\n"),
        ];
        assert_eq!(
            index_sources(&sources, Some(Side::Shared)).unwrap_err().0[0].code,
            "MINT0903"
        );
        let sources = vec![
            input("A.mint", "className Alpha\n"),
            input("B.mint", "className Beta\nextends Alpha\n"),
            input("C.mint", "className Gamma\nextends Beta\n"),
        ];
        assert_eq!(
            index_sources(&sources, Some(Side::Shared)).unwrap_err().0[0].code,
            "MINT0201"
        );
    }
    #[test]
    fn references_create_real_import_edges_without_local_false_positives() {
        let inputs = vec![
            input(
                "A.mint",
                "className Alpha\nfunc Make()\n return Beta.new()\nend\n",
            ),
            input(
                "B.mint",
                "className Beta\nfunc Make()\n return Alpha.new()\nend\n",
            ),
        ];
        assert_eq!(
            index_sources(&inputs, Some(Side::Shared)).unwrap_err().0[0].code,
            "MINT0601"
        );
        let inputs = vec![
            input(
                "A.mint",
                "className Alpha\nfunc Make()\n local Beta = {}\n return Beta\nend\n",
            ),
            input(
                "B.mint",
                "className Beta\nfunc Make()\n return Alpha.new()\nend\n",
            ),
        ];
        assert!(index_sources(&inputs, Some(Side::Shared)).is_ok());
    }
    #[test]
    fn override_and_private_parent_diagnostics() {
        let parent = input(
            "A.mint",
            "className Base\nprivate var secret := 1\nfunc Move()\nend\nprivate func Calc()\nend\n",
        );
        let check = |child: &str| {
            index_sources(
                &[parent.clone(), input("B.mint", child)],
                Some(Side::Shared),
            )
            .unwrap_err()
            .0[0]
                .code
        };
        assert_eq!(check("extends Base\nfunc Move()\nend\n"), "MINT0210");
        assert_eq!(
            check("extends Base\noverride func Mov()\nend\n"),
            "MINT0211"
        );
        assert_eq!(
            check("extends Base\nfunc Bad()\n print(secret)\nend\n"),
            "MINT0212"
        );
        assert_eq!(
            check("extends Base\nfunc Bad()\n self:Calc()\nend\n"),
            "MINT0212"
        );
        assert!(index_sources(&[parent, input("B.mint", "extends Base\noverride func Move()\nend\nfunc Safe()\n local secret = 1\n print(secret)\nend\n")], Some(Side::Shared)).is_ok());
    }
    #[test]
    fn initializer_references_contribute_cycles_and_respect_file_locals() {
        let sources = vec![
            input("A.mint", "className Alpha\nvar other: any = Beta.new()\n"),
            input(
                "B.mint",
                "className Beta\nfunc Build()\n Alpha.new()\nend\n",
            ),
        ];
        assert_eq!(
            index_sources(&sources, Some(Side::Shared)).unwrap_err().0[0].code,
            "MINT0601"
        );
        let sources = vec![
            input(
                "A.mint",
                "className Alpha\nlocal Beta = { new = function() return 1 end }\nvar other: any = Beta.new()\n",
            ),
            input(
                "B.mint",
                "className Beta\nfunc Build()\n Alpha.new()\nend\n",
            ),
        ];
        let (index, _) = index_sources(&sources, Some(Side::Shared)).unwrap();
        assert_eq!(index.imports_from(0).count(), 0);
        assert_eq!(index.imports_from(1).collect::<Vec<_>>(), vec![0]);
    }
    #[test]
    fn type_only_references_detect_cycles_and_side_errors() {
        let sources = vec![
            input("A.mint", "className Alpha\nvar other: Beta?\n"),
            input("B.mint", "className Beta\nfunc Take(value: Alpha)\nend\n"),
        ];
        assert_eq!(
            index_sources(&sources, Some(Side::Shared)).unwrap_err().0[0].code,
            "MINT0601"
        );
        let sources = vec![
            input("A.mint", "@server\nclassName Alpha\n"),
            input("B.mint", "className Beta\nfunc Take(value: Alpha)\nend\n"),
        ];
        assert_eq!(
            index_sources(&sources, Some(Side::Shared)).unwrap_err().0[0].code,
            "MINT0903"
        );
        let sources = vec![
            input("A.mint", "className Alpha\n"),
            input(
                "B.mint",
                "className Beta\nfunc Take()\n type Alpha = number\n local value: Alpha = 1\n print(value)\nend\n",
            ),
        ];
        let (index, _) = index_sources(&sources, Some(Side::Shared)).unwrap();
        assert_eq!(index.value_imports_from(1).count(), 0);
    }
    #[test]
    fn service_and_event_sides_are_checked_with_local_shadowing() {
        assert_eq!(
            index_sources(
                &[input(
                    "A.mint",
                    "func Save()\n DataStoreService:GetDataStore('x')\nend\n"
                )],
                Some(Side::Shared)
            )
            .unwrap_err()
            .0[0]
                .code,
            "MINT0901"
        );
        assert_eq!(
            index_sources(
                &[input("A.mint", "@server\nservice UserInputService\n")],
                Some(Side::Shared)
            )
            .unwrap_err()
            .0[0]
                .code,
            "MINT0902"
        );
        assert_eq!(
            index_sources(
                &[input(
                    "A.mint",
                    "@server\non RenderStepped(dt: number)\nend\n"
                )],
                Some(Side::Shared)
            )
            .unwrap_err()
            .0[0]
                .code,
            "MINT0710"
        );
        let (idx, _) = index_sources(
            &[input(
                "A.mint",
                "func F()\n local DataStoreService = {}\n print(DataStoreService)\nend\n",
            )],
            Some(Side::Shared),
        )
        .unwrap();
        assert_eq!(idx.services_from(0).count(), 0);
        let (idx, _) = index_sources(
            &[input(
                "A.mint",
                "@server\nfunc F()\n print(DataStoreService)\nend\n",
            )],
            Some(Side::Shared),
        )
        .unwrap();
        assert_eq!(
            idx.services_from(0).collect::<Vec<_>>(),
            vec!["DataStoreService"]
        );
    }
    #[test]
    fn top_level_helpers_discover_class_and_service_dependencies() {
        let sources = vec![
            input("A.mint", "className Alpha\n"),
            input(
                "B.mint",
                "className Beta\nlocal function helper()\n return Alpha.new(), Players:GetPlayers()\nend\n",
            ),
        ];
        let (index, _) = index_sources(&sources, Some(Side::Shared)).unwrap();
        assert_eq!(index.value_imports_from(1).collect::<Vec<_>>(), vec![0]);
        assert_eq!(index.services_from(1).collect::<Vec<_>>(), vec!["Players"]);
    }
    #[test]
    fn direct_getservice_obeys_sides_and_lexical_shadowing() {
        let invalid = [
            "func Save()\n local store = game:GetService(\"DataStoreService\")\nend\n",
            "var store = game:GetService('DataStoreService')\n",
            "local function helper()\n return game:GetService('DataStoreService')\nend\n",
        ];
        for source in invalid {
            let diagnostics =
                index_sources(&[input("A.mint", source)], Some(Side::Shared)).unwrap_err();
            assert_eq!(diagnostics.0[0].code, "MINT0901", "{source}");
        }
        let (index, _) = index_sources(
            &[input(
                "A.mint",
                "@server\nfunc F()\n return game:GetService('DataStoreService')\nend\n",
            )],
            Some(Side::Shared),
        )
        .unwrap();
        assert_eq!(
            index.services_from(0).count(),
            0,
            "direct calls must not create redundant service injection"
        );
        for source in [
            "func F(game: any)\n return game:GetService('DataStoreService')\nend\n",
            "func F()\n local game = {}\n return game:GetService('DataStoreService')\nend\n",
            "func F()\n print(\"game:GetService('DataStoreService')\")\nend\n",
            "func F()\n return game:GetService('Players')\nend\n",
        ] {
            assert!(
                index_sources(&[input("A.mint", source)], Some(Side::Shared)).is_ok(),
                "{source}"
            );
        }
    }
    #[test]
    fn file_local_activation_order_controls_imports_and_service_checks() {
        let alpha = input("Alpha.mint", "className Alpha\n");
        let before = input(
            "Use.mint",
            "func F()\n return Alpha.new()\nend\nlocal Alpha = {}\n",
        );
        let (index, _) = index_sources(&[alpha, before], Some(Side::Shared)).unwrap();
        assert_eq!(index.value_imports_from(1).collect::<Vec<_>>(), vec![0]);
        let alpha = input("Alpha.mint", "className Alpha\n");
        let after = input(
            "Use.mint",
            "local Alpha = {}\nfunc F()\n return Alpha.new()\nend\n",
        );
        let (index, _) = index_sources(&[alpha, after], Some(Side::Shared)).unwrap();
        assert_eq!(index.value_imports_from(1).count(), 0);
        let alpha = input("Alpha.mint", "className Alpha\n");
        let initializer = input("Use.mint", "local Alpha = Alpha.new()\n");
        let (index, _) = index_sources(&[alpha, initializer], Some(Side::Shared)).unwrap();
        assert_eq!(index.value_imports_from(1).count(), 1);
        let before = input(
            "Use.mint",
            "func F()\n return game:GetService('DataStoreService')\nend\nlocal game = {}\n",
        );
        assert_eq!(
            index_sources(&[before], Some(Side::Shared)).unwrap_err().0[0].code,
            "MINT0901"
        );
        let after = input(
            "Use.mint",
            "local game = {}\nfunc F()\n return game:GetService('DataStoreService')\nend\n",
        );
        assert!(index_sources(&[after], Some(Side::Shared)).is_ok());
    }
    #[test]
    fn typeof_value_references_create_imports_with_sides_and_scopes() {
        for use_source in [
            "className Beta\ntype T = typeof(Alpha.new())\n",
            "className Beta\nvar item: typeof(Alpha.new())\n",
            "className Beta\nfunc F(v: typeof(Alpha.new()))\nend\n",
            "className Beta\nfunc F()\n local item: typeof(Alpha.new()) = nil :: any\nend\n",
        ] {
            let sources = [
                input("Alpha.mint", "className Alpha\n"),
                input("Beta.mint", use_source),
            ];
            let (index, _) = index_sources(&sources, Some(Side::Shared)).unwrap();
            assert_eq!(
                index.value_imports_from(1).collect::<Vec<_>>(),
                vec![0],
                "{use_source}"
            );
        }
        let sources = [
            input("Alpha.mint", "@server\nclassName Alpha\n"),
            input(
                "Beta.mint",
                "className Beta\ntype T = typeof(Alpha.new())\n",
            ),
        ];
        assert_eq!(
            index_sources(&sources, Some(Side::Shared)).unwrap_err().0[0].code,
            "MINT0903"
        );
        let sources = [
            input("Alpha.mint", "className Alpha\n"),
            input(
                "Beta.mint",
                "className Beta\nfunc F(Alpha: any)\n local x: typeof(Alpha.new()) = nil :: any\nend\n",
            ),
        ];
        assert_eq!(
            index_sources(&sources, Some(Side::Shared))
                .unwrap()
                .0
                .value_imports_from(1)
                .count(),
            0
        );
        let sources = [
            input(
                "Alpha.mint",
                "className Alpha\ntype T = typeof(Beta.new())\n",
            ),
            input(
                "Beta.mint",
                "className Beta\ntype T = typeof(Alpha.new())\n",
            ),
        ];
        assert_eq!(
            index_sources(&sources, Some(Side::Shared)).unwrap_err().0[0].code,
            "MINT0601"
        );
    }
    #[test]
    fn runservice_event_values_obey_side_and_shadowing() {
        for source in [
            "@server\nfunc F()\n RunService.RenderStepped:Connect(function() end)\nend\n",
            "@server\nfunc F()\n return game:GetService('RunService').RenderStepped\nend\n",
            "@server\nvar event = RunService.PreRender\n",
            "@server\nlocal function helper()\n return RunService.RenderStepped\nend\n",
        ] {
            let error = index_sources(&[input("A.mint", source)], Some(Side::Shared)).unwrap_err();
            assert_eq!(error.0[0].code, "MINT0902", "{source}");
        }
        for source in [
            "@client\nfunc F()\n return RunService.RenderStepped\nend\n",
            "@server\nfunc F(RunService: any)\n return RunService.RenderStepped\nend\n",
            "@server\nfunc F(game: any)\n return game:GetService('RunService').RenderStepped\nend\n",
            "@server\nfunc F()\n return RunService.Heartbeat\nend\n",
        ] {
            assert!(
                index_sources(&[input("A.mint", source)], Some(Side::Shared)).is_ok(),
                "{source}"
            );
        }
    }

    fn codes(result: Result<(ProjectIndex, Vec<ParsedClass>)>) -> Vec<(String, &'static str)> {
        let mut found: Vec<(String, &'static str)> = result
            .err()
            .map(|errors| errors.0)
            .unwrap_or_default()
            .into_iter()
            .map(|d| (d.file, d.code))
            .collect();
        found.sort();
        found
    }

    #[test]
    fn every_file_that_fails_on_its_own_is_reported() {
        let sources = [
            input("A.mint", "@server\npooled 0\nclassName A\n"),
            input("B.mint", "@server\nclassName B\n"),
            input("C.mint", "@server\npooled 0\nclassName C\n"),
        ];
        assert_eq!(
            codes(index_sources(&sources, Some(Side::Shared))),
            vec![
                ("A.mint".to_owned(), "MINT0101"),
                ("C.mint".to_owned(), "MINT0101")
            ]
        );
    }

    #[test]
    fn every_class_that_fails_a_cross_file_check_is_reported() {
        let sources = [
            input("A.mint", "@server\nextends Nope\nclassName A\n"),
            input("B.mint", "@server\nclassName B\n"),
            input("C.mint", "@server\nextends Gone\nclassName C\n"),
            input(
                "D.mint",
                "@client\nclassName D\nfunc F()\n return B.new()\nend\n",
            ),
        ];
        assert_eq!(
            codes(index_sources(&sources, Some(Side::Shared))),
            vec![
                ("A.mint".to_owned(), "MINT0202"),
                ("C.mint".to_owned(), "MINT0202"),
                ("D.mint".to_owned(), "MINT0901"),
            ]
        );
    }

    #[test]
    fn errors_that_follow_from_a_file_that_did_not_load_are_dropped() {
        let sources = [
            input("Base.mint", "@server\npooled 0\nclassName Base\n"),
            input("Child.mint", "@server\nextends Base\nclassName Child\n"),
        ];
        assert_eq!(
            codes(index_sources(&sources, Some(Side::Shared))),
            vec![("Base.mint".to_owned(), "MINT0101")]
        );
        // Without the broken file the same reference is a real error.
        assert_eq!(
            codes(index_sources(&sources[1..], Some(Side::Shared))),
            vec![("Child.mint".to_owned(), "MINT0202")]
        );
        // A file that could not even be read is named by the caller.
        assert_eq!(
            codes(index_project(
                &sources[1..],
                Some(Side::Shared),
                &crate::plugins::PluginSet::default(),
                &["Base".to_owned()],
            )),
            vec![]
        );
    }

    #[test]
    fn a_second_declaration_of_a_name_does_not_hide_errors_about_the_first() {
        // `Other.mint` fails (it declares `Same` again), but `Same` is in the
        // index, so an error that mentions `Same` is not a consequence of it.
        let sources = [
            input("Same.mint", "@server\nclassName Same\n"),
            input("Other.mint", "@server\nclassName Same\n"),
            input(
                "View.mint",
                "@client\nclassName View\nfunc F()\n return Same.new()\nend\n",
            ),
        ];
        let found = codes(index_sources(&sources, Some(Side::Shared)));
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(found.contains(&("View.mint".to_owned(), "MINT0901")));
    }

    #[test]
    fn failure_spreads_to_classes_that_extend_or_compose_a_failed_class() {
        let sources = [
            input("A.mint", "@server\nclassName A\n"),
            input("B.mint", "@server\nextends A\nclassName B\n"),
            input("C.mint", "@server\nclassName C\n"),
        ];
        let (_, parsed) = index_sources(&sources, Some(Side::Shared)).unwrap();
        let mut failed = vec![true, false, false];
        spread_failures(&parsed, &mut failed);
        assert_eq!(failed, vec![true, true, false]);
    }

    #[test]
    fn declared_names_are_the_stem_and_every_declaration_line() {
        assert_eq!(
            declared_names(
                Path::new("src/Thing.mint"),
                "@server\nclassName Enemy\nstruct Hit\n  dmg: number\nend\nenum 9bad\n"
            ),
            vec!["Thing".to_owned(), "Enemy".to_owned(), "Hit".to_owned()]
        );
    }

    #[test]
    fn body_syntax_errors_reports_one_error_per_broken_body() {
        let (path, source) = input(
            "A.mint",
            "@server\nclassName A\nfunc Go()\n    local x = = 1\nend\nfunc Ok()\n    return 1\nend\nfunc Stop()\n    local y = (\nend\n",
        );
        let (_, parsed) =
            index_sources(&[(path.clone(), source.clone())], Some(Side::Shared)).unwrap();
        let found: Vec<(usize, usize)> = body_syntax_errors(&path, &source, &parsed[0])
            .iter()
            .map(|d| (d.span.line, d.span.column))
            .collect();
        assert_eq!(found, vec![(4, 13), (10, 15)]);
    }
}
