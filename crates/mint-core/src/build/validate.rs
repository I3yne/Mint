//! Stage: validation.
//!
//! `paths` runs before discovery: canonical paths, overlap and symlink
//! checks. Reads: `root`, `src`, `out`, `cache`, `config`, `write`. Writes:
//! nothing (it creates the output directory components when `write` is set).
//!
//! `replicated_writes` runs between the two halves of the replication IR
//! stage: the external-write scan, and in the same pass the scan for reads of
//! a replicated System field before readiness. Reads: `inputs`, `parsed`,
//! `replicated`. Writes: `warnings`.
//!
//! `project` runs after the IR stages: tags-strict, parent resolution,
//! plugin component init validation and package declarations (D183). Reads:
//! `inputs`, `parsed`, `index`, `config`, `plugins`, `src`, `mapping`.
//! Writes: `parents`, `warnings`.
use super::{BuildContext, io_error};
use crate::diagnostics::{Diagnostic, Diagnostics, Result, Span};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

/// Reject overlapping cache/source/output directories and symbolic links in
/// the output path before anything is discovered or written.
pub(crate) fn paths(ctx: &BuildContext) -> Result<()> {
    let cache = &ctx.cache;
    let out = &ctx.out;
    let src = &ctx.src;
    let root = &ctx.root;
    if cache.starts_with(out)
        || out.starts_with(cache)
        || cache.starts_with(src)
        || src.starts_with(cache)
    {
        return Err(io_error(
            cache,
            "cache, source and output directories must not overlap",
        ));
    }
    let canonical_src = crate::paths::canonical(src).map_err(|e| io_error(src, e))?;
    if !canonical_src.starts_with(root) {
        return Err(io_error(
            src,
            "source directory resolves outside the project",
        ));
    }
    let mut checked = root.clone();
    for part in ctx.config.out.components() {
        checked.push(part);
        match fs::symlink_metadata(&checked) {
            Ok(meta) if meta.file_type().is_symlink() => {
                return Err(io_error(
                    &checked,
                    "output directory may not contain symbolic links",
                ));
            }
            Ok(meta) if !meta.is_dir() => {
                return Err(io_error(&checked, "output component is not a directory"));
            }
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                if !ctx.write {
                    // A check writes nothing. A directory that does not exist
                    // is not a symbolic link and cannot overlap the sources, so
                    // the remaining path checks have nothing to look at.
                    return Ok(());
                }
                fs::create_dir(&checked).map_err(|e| io_error(&checked, e))?
            }
            Err(e) => return Err(io_error(&checked, e)),
        }
    }
    let canonical_out = crate::paths::canonical(out).map_err(|e| io_error(out, e))?;
    if canonical_out.starts_with(&canonical_src) || canonical_src.starts_with(&canonical_out) {
        return Err(io_error(
            out,
            "source and output directories must not overlap",
        ));
    }
    Ok(())
}

/// Every class declaration in the project, as a site for the alias clash
/// check (plan §2.3). The name is the class's effective name: the
/// `className` directive when it has one, the file stem otherwise. The
/// mapping file names the alias; the note points at the class.
fn class_name_sites(ctx: &BuildContext) -> Vec<crate::packages::ClassNameSite> {
    ctx.parsed
        .iter()
        .zip(&ctx.inputs)
        .filter(|(class, _)| class.header.kind == crate::parser::FileKind::Class)
        .map(|(class, (path, source))| {
            let (name, line, column) = class_name_site(class, source);
            crate::packages::ClassNameSite {
                name,
                file: crate::paths::display_path(path),
                line,
                column,
            }
        })
        .collect()
}

/// The effective class name and where it is declared: the `className`
/// directive's name when there is one, the start of the file otherwise
/// (the name then comes from the file stem). Used for the related place
/// of MINT1604: a mapping alias that names a class points at the class.
fn class_name_site(class: &crate::skeleton::ParsedClass, source: &str) -> (String, usize, usize) {
    let effective = class
        .header
        .schema
        .class_name
        .clone()
        .unwrap_or_else(|| class.header.schema.name.clone());
    // Locate the className directive, then its name. Header keywords are
    // contextual, so match on a word boundary.
    let header_end = class.header.member_offset.min(source.len());
    for (at, _) in source[..header_end].match_indices("className") {
        let before_ok = at == 0
            || !source[..at]
                .chars()
                .next_back()
                .is_some_and(|c: char| c.is_alphanumeric() || c == '_');
        if !before_ok {
            continue;
        }
        let after = &source[at + "className".len()..header_end];
        let mut name_at = None;
        for (pos, ch) in after.char_indices() {
            if ch.is_alphanumeric() || ch == '_' {
                name_at = Some(at + "className".len() + pos);
                break;
            }
            if !ch.is_whitespace() {
                break;
            }
        }
        if let Some(name_at) = name_at {
            let word: String = source[name_at..]
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            let span = Span::new(source, name_at, name_at + word.len());
            return (effective, span.line, span.column);
        }
    }
    (effective, 1, 1)
}

/// Every problem of the mapping file itself is reported at load time
/// (`discover`); this checks what only the project can say: an alias that
/// names a class (MINT1604), a declared package with no entry anywhere
/// (MINT1605), a server-realm package used from client or shared code
/// (MINT1606), and a package name that collides with a file-local binding
/// (MINT0311, like an explicit service).
fn check_packages(ctx: &mut BuildContext, errors: &mut Diagnostics) {
    let sites = class_name_sites(ctx);
    if let Some(mapping) = &ctx.mapping {
        let path = ctx.root.join(crate::packages::MAPPING_FILE_NAME);
        // The file parsed at load time; if it cannot be re-read now there is
        // nothing to locate the alias in, so the clash check is skipped.
        if let Ok(text) = std::fs::read_to_string(&path) {
            errors.extend(crate::packages::validate_class_clash(
                mapping, &path, &text, &sites,
            ));
            // MINT1608 (D195): a manual entry whose `$path` lives inside a
            // folder `wally install` deletes and recreates. A warning — the
            // file still loads and the build proceeds; `lints::apply` keeps
            // it at the project's level for MINT1608.
            ctx.warnings
                .extend(crate::packages::manual_wally_folder_warnings(
                    &ctx.root, &path, &text, mapping,
                ));
        }
    }
    // D183: a similarity hint lists names as facts, never as a fix.
    fn levenshtein(a: &str, b: &str) -> usize {
        let b: Vec<char> = b.chars().collect();
        let mut row: Vec<usize> = (0..=b.len()).collect();
        for (i, a) in a.chars().enumerate() {
            let mut prev = row[0];
            row[0] = i + 1;
            for (j, &b) in b.iter().enumerate() {
                let temp = row[j + 1];
                row[j + 1] = (row[j] + 1)
                    .min(row[j + 1] + 1)
                    .min(prev + usize::from(a != b));
                prev = temp;
            }
        }
        row[b.len()]
    }
    for (id, class) in ctx.parsed.iter().enumerate() {
        if class.header.packages.is_empty() {
            continue;
        }
        let (path, source) = &ctx.inputs[id];
        let locals = crate::codegen::file_locals(class, source);
        for (alias, span) in class
            .header
            .packages
            .iter()
            .zip(&class.header.package_spans)
        {
            if locals.contains(alias) {
                errors.push(Diagnostic::error(
                    "MINT0311",
                    path,
                    source,
                    span.clone(),
                    format!("package '{alias}' conflicts with a file-local binding"),
                    "rename the local or remove the explicit package declaration",
                ));
                continue;
            }
            let entry = ctx
                .mapping
                .as_ref()
                .and_then(|mapping| mapping.entries.get(alias));
            let Some(entry) = entry else {
                let fix = if ctx.mapping.is_some() {
                    "add the alias to mint-packages.json (or run `mint packages sync` if it comes from Wally)"
                } else {
                    "run `mint packages sync` to write mint-packages.json, or create it with the alias"
                };
                let mut diagnostic = Diagnostic::error(
                    "MINT1605",
                    path,
                    source,
                    span.clone(),
                    format!("declared package '{alias}' is not in mint-packages.json"),
                    fix,
                );
                if let Some(mapping) = &ctx.mapping {
                    let similar = mapping
                        .entries
                        .keys()
                        .filter(|other| levenshtein(alias, other) <= 2)
                        .cloned()
                        .collect::<Vec<_>>();
                    if !similar.is_empty() {
                        diagnostic.notes.push(format!(
                            "similar names in the mapping (never applied): {}",
                            similar.join(", ")
                        ));
                    }
                }
                errors.push(diagnostic);
                continue;
            };
            if entry.realm == crate::packages::Realm::Server
                && class.header.schema.side != crate::config::Side::Server
            {
                errors.push(Diagnostic::error(
                    "MINT1606",
                    path,
                    source,
                    span.clone(),
                    format!("package '{alias}' has realm 'server' in mint-packages.json"),
                    "use a shared package, or move this class to the server side",
                ));
            }
        }
    }
}

/// Every enum of the project with the names of its members.
pub(crate) fn enum_members(ctx: &BuildContext) -> Result<Vec<(String, Vec<String>)>> {
    ctx.parsed
        .iter()
        .enumerate()
        .filter(|(_, candidate)| candidate.header.kind == crate::parser::FileKind::Enum)
        .map(|(i, _)| {
            crate::data_file::parse(&ctx.inputs[i].0, &ctx.inputs[i].1).map(|data| {
                (
                    data.name,
                    data.members.into_iter().map(|member| member.name).collect(),
                )
            })
        })
        .collect()
}

/// The replicated System fields that read as `nil` on a client before the
/// System is ready although their declared type does not allow `nil`: by
/// System name, each field with its type.
///
/// Before readiness the client facade holds only the defaults Mint can copy
/// into it, which are literals and members of shared enums
/// (`codegen::constant_initializer`, the same test `emit_project` uses to
/// write them). Every other initial value exists only on the server until the
/// first Create arrives.
pub(super) fn late_fields(
    ctx: &BuildContext,
) -> Result<BTreeMap<String, BTreeMap<String, String>>> {
    let mut late = BTreeMap::<String, BTreeMap<String, String>>::new();
    if !ctx
        .replicated
        .replicated_classes
        .iter()
        .any(|c| c.singleton)
    {
        return Ok(late);
    }
    let enums = enum_members(ctx)?;
    for replicated in ctx
        .replicated
        .replicated_classes
        .iter()
        .filter(|c| c.singleton)
    {
        let Some(declaring) = ctx.parsed.iter().find(|candidate| {
            let schema = &candidate.header.schema;
            schema.is_system()
                && schema.class_name.as_deref().unwrap_or(&schema.name) == replicated.qualified_name
        }) else {
            continue;
        };
        for field in &replicated.fields {
            let ty = field.type_name.trim();
            // `T?` already says the value may be nil; `any` and `unknown`
            // promise nothing.
            if ty.ends_with('?') || matches!(ty, "any" | "unknown" | "nil") {
                continue;
            }
            let copied = declaring
                .fields
                .iter()
                .find(|declared| declared.name == field.name)
                .and_then(|declared| declared.initializer.as_deref())
                .is_some_and(|value| crate::codegen::constant_initializer(value, &enums));
            if !copied {
                late.entry(replicated.qualified_name.clone())
                    .or_default()
                    .insert(field.name.clone(), ty.to_owned());
            }
        }
    }
    Ok(late)
}

/// External writes to replicated fields. A write through another object
/// cannot trigger that object's generated replication marker: diagnose typed
/// receivers (`MINT1206`) and warn for unknown ones (`MINT1214`).
///
/// The same pass over the bodies warns for a read of a replicated System
/// field that can be `nil` on a client before readiness (`MINT1216`).
pub(crate) fn replicated_writes(ctx: &mut BuildContext) -> Result<()> {
    // Every offending write is reported, not only the first.
    let mut errors = Diagnostics::default();
    let late = late_fields(ctx)?;
    let late_names = late.keys().map(String::as_str).collect::<BTreeSet<_>>();
    for (id, class) in ctx.parsed.iter().enumerate() {
        let (path, source) = &ctx.inputs[id];
        // On the server the name is the System itself, which has its values
        // from the start. Shared code also runs on clients.
        let reads_a_facade =
            !late.is_empty() && class.header.schema.side != crate::config::Side::Server;
        for function in &class.functions {
            let body = &source[function.body.clone()];
            let lowered =
                match crate::body::prepass::transform(path, body, source, function.body.start) {
                    Ok(lowered) => lowered,
                    Err(found) => {
                        errors.extend(found);
                        continue;
                    }
                };
            if reads_a_facade {
                for read in crate::body::spike::facade_field_reads(
                    &lowered.text,
                    &function.params,
                    &late_names,
                ) {
                    let Some(ty) = late
                        .get(&read.receiver)
                        .and_then(|fields| fields.get(&read.field))
                    else {
                        continue;
                    };
                    if read.guarded {
                        continue;
                    }
                    let at = function.body.start + lowered.original_offset(read.offset);
                    let name = format!("{}.{}", read.receiver, read.field);
                    ctx.warnings.push(
                        Diagnostic::error(
                            "MINT1216",
                            path,
                            source,
                            Span::new(source, at, at + name.len()),
                            format!(
                                "'{name}' is nil on a client until {} is ready, although its type is '{ty}'",
                                read.receiver
                            ),
                            "",
                        )
                        .warning(),
                    );
                }
            }
            for (offset, receiver, field, ty) in
                crate::body::spike::external_field_writes(&lowered.text, &function.params)
            {
                let matching = ctx
                    .replicated
                    .replicated_classes
                    .iter()
                    .filter(|candidate| candidate.fields.iter().any(|f| f.name == field))
                    .collect::<Vec<_>>();
                if matching.is_empty() {
                    continue;
                }
                let known = ty
                    .as_deref()
                    .map(str::trim)
                    .filter(|ty| !matches!(*ty, "any" | "unknown") && !ty.contains('|'));
                let matching_type = known.and_then(|ty| {
                    matching
                        .iter()
                        .find(|candidate| candidate.qualified_name == ty.trim_end_matches('?'))
                });
                let at = function.body.start + lowered.original_offset(offset);
                if matching_type.is_some() {
                    errors.push(Diagnostic::error("MINT1206", path, source, Span::new(source, at, at + receiver.len()), format!("external write to replicated field '{receiver}.{field}' is not instrumented"), "move the write into a method on the replicated object"));
                    continue;
                }
                if known.is_none() {
                    ctx.warnings.push(Diagnostic::error("MINT1214", path, source, Span::new(source, at, at + receiver.len()), format!("'{receiver}.{field}' may be an external write to a replicated field"), "write through a method of the replicated class, or verify that this is an unrelated object").warning());
                }
            }
        }
    }
    errors.finish()
}

/// Project-wide validation that needs the parsed index: strict tags, parent
/// resolution and plugin component init checks.
pub(crate) fn project(ctx: &mut BuildContext) -> Result<()> {
    // Every undeclared tag and every bad component initializer is reported.
    let mut errors = Diagnostics::default();
    if ctx.config.tags_strict {
        for (id, class) in ctx.parsed.iter().enumerate() {
            for tag in class
                .header
                .schema
                .tags
                .iter()
                .chain(&class.header.schema.tracked_tags)
            {
                if !ctx.config.tags.contains(tag) {
                    let (path, source) = &ctx.inputs[id];
                    let start = crate::lexer::tokenize(path, source)?
                        .iter()
                        .find(|token| {
                            !token.trivia
                                && token.text == tag
                                && token.span.start < class.header.member_offset
                        })
                        .map_or(0, |token| token.span.start);
                    errors.push(Diagnostic::error(
                        "MINT0731",
                        path,
                        source,
                        Span::new(source, start, start + tag.len()),
                        format!("tag '{tag}' is not declared in mint.config"),
                        "add it to the tags list or disable tagsStrict",
                    ));
                }
            }
        }
    }
    let parents: Vec<Option<usize>> = ctx
        .parsed
        .iter()
        .enumerate()
        .map(|(id, class)| {
            let schema = &class.header.schema;
            if matches!(schema.parent.as_str(), "Object" | "System" | "Component") {
                None
            } else {
                let relative = ctx.inputs[id]
                    .0
                    .parent()
                    .unwrap_or(Path::new(""))
                    .join(&schema.parent)
                    .with_extension("mint");
                ctx.index
                    .resolve(&schema.parent, &schema.side)
                    .or_else(|| ctx.inputs.iter().position(|(p, _)| *p == relative))
            }
        })
        .collect();
    for (id, class) in ctx.parsed.iter().enumerate() {
        if let Err(found) = ctx.plugins.validate_component_init(
            &ctx.inputs[id].0,
            &ctx.inputs[id].1,
            class,
            parents[id].map(|parent| &ctx.parsed[parent]),
        ) {
            errors.extend(found);
        }
    }
    check_packages(ctx, &mut errors);
    check_init_module_collisions(ctx, &mut errors);
    ctx.parents = parents;
    check_native_member_and_service_accesses(ctx, &mut errors);
    errors.finish()
}

fn check_init_module_collisions(ctx: &BuildContext, errors: &mut Diagnostics) {
    let mut seen_nodes = BTreeMap::<String, (usize, bool)>::new();
    for id in 0..ctx.parsed.len() {
        let out_path = ctx.output_path(id);
        let Ok(rel) = out_path.strip_prefix(&ctx.out) else {
            continue;
        };
        let is_init = rel.file_name().and_then(|n| n.to_str()) == Some("init.luau");
        let node = if is_init {
            rel.parent().unwrap_or(Path::new("")).to_path_buf()
        } else {
            rel.with_extension("")
        };
        let key = crate::paths::display_path(&node).to_lowercase();
        if is_init && key == "shared/mint" {
            let (path, source) = &ctx.inputs[id];
            errors.push(Diagnostic::error(
                "MINT0101",
                path,
                source,
                Span::new(source, 0, 0),
                "source output collides with generated shared/Mint runtime folder",
                "rename or move this source file",
            ));
            continue;
        }
        if let Some(&(prev_id, prev_is_init)) = seen_nodes.get(&key)
            && (is_init || prev_is_init)
        {
            let (path, source) = &ctx.inputs[id];
            let prev_rel = ctx
                .output_path(prev_id)
                .strip_prefix(&ctx.out)
                .map(crate::paths::display_path)
                .unwrap_or_default();
            errors.push(Diagnostic::error(
                "MINT0101",
                path,
                source,
                Span::new(source, 0, 0),
                format!(
                    "module output '{}' collides with '{prev_rel}': '<dir>/init.luau' and '<dir>.luau' resolve to the same module",
                    crate::paths::display_path(rel),
                ),
                "rename one of the source files",
            ));
        } else {
            seen_nodes.insert(key, (id, is_init));
        }
    }
}

fn reactive_signal_name(field: &str) -> String {
    let mut chars = field.chars();
    format!(
        "{}{}Changed",
        chars
            .next()
            .map(|c| c.to_ascii_uppercase())
            .unwrap_or_default(),
        chars.as_str()
    )
}

fn collect_component_instance_members(
    ctx: &BuildContext,
    comp_id: usize,
    visited: &mut std::collections::BTreeSet<usize>,
    out: &mut std::collections::BTreeSet<String>,
) {
    if !visited.insert(comp_id) {
        return;
    }
    let schema = &ctx.parsed[comp_id].header.schema;
    for field in schema.fields.iter().filter(|f| !f.is_static && !f.private) {
        out.insert(field.name.clone());
        if field.reactive {
            out.insert(reactive_signal_name(&field.name));
        }
    }
    for signal in &schema.signals {
        out.insert(signal.name.clone());
    }
    for method in schema.methods.iter().filter(|m| {
        !matches!(
            m.kind,
            crate::schema::MethodKind::Static | crate::schema::MethodKind::Private
        )
    }) {
        out.insert(method.name.clone());
    }
    for sub in ctx.index.components_from(comp_id) {
        collect_component_instance_members(ctx, sub, visited, out);
    }
}

fn collect_component_module_methods(
    ctx: &BuildContext,
    comp_id: usize,
    visited: &mut std::collections::BTreeSet<usize>,
    out: &mut std::collections::BTreeSet<String>,
) {
    if !visited.insert(comp_id) {
        return;
    }
    let schema = &ctx.parsed[comp_id].header.schema;
    for method in schema.methods.iter().filter(|m| {
        matches!(
            m.kind,
            crate::schema::MethodKind::Public | crate::schema::MethodKind::Override
        ) && !matches!(m.name.as_str(), "_init" | "_ready" | "_destroy")
    }) {
        out.insert(method.name.clone());
    }
    for sub in ctx.index.components_from(comp_id) {
        collect_component_module_methods(ctx, sub, visited, out);
    }
}

fn hierarchy_complete(ctx: &BuildContext, start_id: usize) -> bool {
    let mut visited = std::collections::BTreeSet::new();
    let mut cur = Some(start_id);
    while let Some(id) = cur {
        if !visited.insert(id) {
            return false;
        }
        let class = &ctx.parsed[id];
        let schema = &class.header.schema;
        if !schema.parent.is_empty()
            && schema.parent != "Object"
            && !schema.is_system()
            && !schema.is_component()
            && ctx.parents[id].is_none()
        {
            return false;
        }
        if ctx.index.components_from(id).count() != schema.components.len() {
            return false;
        }
        cur = ctx.parents[id];
    }
    true
}

fn system_member_set(
    ctx: &BuildContext,
    target_id: usize,
    same_file: bool,
) -> std::collections::BTreeSet<String> {
    let schema = &ctx.parsed[target_id].header.schema;
    let mut members = std::collections::BTreeSet::new();
    for field in &schema.fields {
        if same_file || !field.private {
            members.insert(field.name.clone());
        }
        if field.reactive {
            members.insert(reactive_signal_name(&field.name));
        }
    }
    for signal in &schema.signals {
        members.insert(signal.name.clone());
    }
    for method in &schema.methods {
        if same_file || !matches!(method.kind, crate::schema::MethodKind::Private) {
            members.insert(method.name.clone());
        }
    }
    if same_file {
        members.extend(["maid", "_init", "_ready"].into_iter().map(str::to_owned));
    }
    if ctx
        .replicated
        .for_class(schema.class_name.as_deref().unwrap_or(&schema.name))
        .is_some()
    {
        members.extend(["onReady", "isReady"].into_iter().map(str::to_owned));
    }
    members
}

fn class_module_member_set(
    ctx: &BuildContext,
    target_id: usize,
    same_file: bool,
) -> std::collections::BTreeSet<String> {
    let mut members: std::collections::BTreeSet<String> = [
        "new",
        "is",
        "cast",
        "Destroy",
        "HasTag",
        "AddTag",
        "RemoveTag",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    let mut visited = std::collections::BTreeSet::new();
    let mut cur = Some(target_id);
    while let Some(anc) = cur {
        if !visited.insert(anc) {
            break;
        }
        let is_own = anc == target_id;
        let schema = &ctx.parsed[anc].header.schema;
        for field in schema.fields.iter().filter(|f| f.is_static) {
            if (is_own && same_file) || !field.private {
                members.insert(field.name.clone());
            }
        }
        for owned in &schema.owned_fields {
            members.extend(owned.delegates.iter().cloned());
        }
        for method in &schema.methods {
            match method.kind {
                crate::schema::MethodKind::Public
                | crate::schema::MethodKind::Override
                | crate::schema::MethodKind::Static => {
                    members.insert(method.name.clone());
                }
                crate::schema::MethodKind::Private if is_own && same_file => {
                    members.insert(method.name.clone());
                }
                _ => {}
            }
        }
        let mut comp_visited = std::collections::BTreeSet::new();
        for comp_id in ctx.index.components_from(anc) {
            collect_component_module_methods(ctx, comp_id, &mut comp_visited, &mut members);
        }
        cur = ctx.parents[anc];
    }
    members
}

fn self_instance_member_set(
    ctx: &BuildContext,
    host_id: usize,
) -> (
    std::collections::BTreeSet<String>,
    std::collections::BTreeSet<String>,
) {
    let mut members: std::collections::BTreeSet<String> =
        ["maid", "Destroy", "HasTag", "AddTag", "RemoveTag"]
            .into_iter()
            .map(str::to_owned)
            .collect();
    let mut parent_privates = std::collections::BTreeSet::new();
    let mut visited = std::collections::BTreeSet::new();
    let mut cur = Some(host_id);
    while let Some(anc) = cur {
        if !visited.insert(anc) {
            break;
        }
        let is_own = anc == host_id;
        let schema = &ctx.parsed[anc].header.schema;
        if schema.annotation_args.contains_key("bind")
            || schema.annotations.iter().any(|a| a == "bind")
        {
            members.insert("target".to_owned());
        }
        for field in schema.fields.iter().filter(|f| !f.is_static) {
            if is_own || !field.private {
                members.insert(field.name.clone());
                if field.reactive {
                    members.insert(reactive_signal_name(&field.name));
                }
            } else {
                parent_privates.insert(field.name.clone());
            }
        }
        for signal in &schema.signals {
            members.insert(signal.name.clone());
        }
        for owned in &schema.owned_fields {
            members.insert(owned.name.clone());
            members.extend(owned.delegates.iter().cloned());
        }
        for method in schema
            .methods
            .iter()
            .filter(|m| !matches!(m.kind, crate::schema::MethodKind::Static))
        {
            if is_own || !matches!(method.kind, crate::schema::MethodKind::Private) {
                members.insert(method.name.clone());
            } else {
                parent_privates.insert(method.name.clone());
            }
        }
        let mut comp_visited = std::collections::BTreeSet::new();
        for comp_id in ctx.index.components_from(anc) {
            collect_component_instance_members(ctx, comp_id, &mut comp_visited, &mut members);
        }
        cur = ctx.parents[anc];
    }
    (members, parent_privates)
}

fn caller_shadow_names(ctx: &BuildContext, caller_id: usize) -> std::collections::BTreeSet<String> {
    let class = &ctx.parsed[caller_id];
    let mut names = std::collections::BTreeSet::new();
    names.extend(class.header.services.iter().cloned());
    names.extend(class.header.packages.iter().cloned());
    let mut visited = std::collections::BTreeSet::new();
    let mut cur = Some(caller_id);
    while let Some(anc) = cur {
        if !visited.insert(anc) {
            break;
        }
        let is_own = anc == caller_id;
        let schema = &ctx.parsed[anc].header.schema;
        for field in &schema.fields {
            if is_own || !field.private {
                names.insert(field.name.clone());
                if field.reactive {
                    names.insert(reactive_signal_name(&field.name));
                }
            }
        }
        for signal in &schema.signals {
            names.insert(signal.name.clone());
        }
        for owned in &schema.owned_fields {
            names.insert(owned.name.clone());
            names.extend(owned.delegates.iter().cloned());
        }
        for method in &schema.methods {
            if is_own || !matches!(method.kind, crate::schema::MethodKind::Private) {
                names.insert(method.name.clone());
            }
        }
        let mut comp_visited = std::collections::BTreeSet::new();
        for comp_id in ctx.index.components_from(anc) {
            collect_component_instance_members(ctx, comp_id, &mut comp_visited, &mut names);
        }
        cur = ctx.parents[anc];
    }
    names
}

fn check_native_member_and_service_accesses(ctx: &BuildContext, errors: &mut Diagnostics) {
    use crate::complete::probe::MARKER;
    use crate::parser::FileKind;

    let mut enum_variants: std::collections::BTreeMap<usize, std::collections::BTreeSet<String>> =
        std::collections::BTreeMap::new();
    let mut enum_lists: Vec<(usize, String, Vec<String>)> = Vec::new();
    let mut valid_structs: std::collections::BTreeSet<usize> = std::collections::BTreeSet::new();
    for (id, class) in ctx.parsed.iter().enumerate() {
        let (path, source) = &ctx.inputs[id];
        match class.header.kind {
            FileKind::Enum => {
                if let Ok((data, data_errors)) = crate::data_file::parse_recovering(path, source)
                    && data_errors.0.is_empty()
                {
                    let ordered: Vec<String> = data.members.into_iter().map(|m| m.name).collect();
                    enum_variants.insert(id, ordered.iter().cloned().collect());
                    enum_lists.push((id, data.name, ordered));
                }
            }
            FileKind::Struct => {
                if let Ok((_, data_errors)) = crate::data_file::parse_recovering(path, source)
                    && data_errors.0.is_empty()
                {
                    valid_structs.insert(id);
                }
            }
            _ => {}
        }
    }

    for (id, class) in ctx.parsed.iter().enumerate() {
        if class.header.kind != FileKind::Class {
            continue;
        }
        let (path, source) = &ctx.inputs[id];
        let schema = &class.header.schema;
        let shadows = caller_shadow_names(ctx, id);
        let check_self_class =
            !schema.is_system() && !schema.is_component() && hierarchy_complete(ctx, id);
        let (self_members, parent_privates) = if check_self_class {
            self_instance_member_set(ctx, id)
        } else {
            Default::default()
        };

        let mut check_snippet =
            |accesses: Vec<crate::body::FreeMemberAccess>,
             services: Vec<crate::body::DirectServiceLiteral>,
             file_locals: &[String],
             allow_self: bool,
             map_span: &dyn Fn(crate::body::SourceLocation, usize) -> Span| {
                let game_shadowed =
                    shadows.contains("game") || file_locals.iter().any(|name| name == "game");
                if !game_shadowed {
                    for svc in services {
                        if svc.name.contains(MARKER) || crate::sides::is_service(&svc.name) {
                            continue;
                        }
                        let hint = crate::diagnostics::did_you_mean(
                            &svc.name,
                            crate::sides::service_names(),
                        )
                        .map(|s| format!("; did you mean '{s}'?"))
                        .unwrap_or_default();
                        let span = map_span(svc.literal_location, svc.literal_len.max(1));
                        errors.push(Diagnostic::error(
                            "MINT0320",
                            path,
                            source,
                            span,
                            format!("unknown Roblox service '{}'{hint}", svc.name),
                            "",
                        ));
                    }
                }

                for access in accesses {
                    if access.receiver == MARKER
                        || access.member == MARKER
                        || access.receiver.contains(MARKER)
                        || access.member.contains(MARKER)
                        || access.member.starts_with("__")
                    {
                        continue;
                    }
                    if access.receiver == "self" {
                        if !allow_self || !check_self_class {
                            continue;
                        }
                        if self_members.contains(&access.member)
                            || parent_privates.contains(&access.member)
                        {
                            continue;
                        }
                        let hint = crate::diagnostics::did_you_mean(
                            &access.member,
                            self_members.iter().map(String::as_str),
                        )
                        .map(|s| format!("; did you mean '{s}'?"))
                        .unwrap_or_default();
                        let span = map_span(access.member_location, access.member.len());
                        let sep = if access.is_colon { ':' } else { '.' };
                        errors.push(Diagnostic::error(
                            "MINT0320",
                            path,
                            source,
                            span,
                            format!("unknown member 'self{sep}{}'{hint}", access.member),
                            "",
                        ));
                        continue;
                    }

                    if file_locals.iter().any(|local| local == &access.receiver) {
                        continue;
                    }
                    let own_class_name = schema.class_name.as_deref().unwrap_or(&schema.name);
                    let is_self_type_ref = access.receiver == own_class_name
                        || (schema.is_system() && access.receiver == schema.name);
                    if !is_self_type_ref && shadows.contains(&access.receiver) {
                        continue;
                    }
                    let target_id = if is_self_type_ref {
                        Some(id)
                    } else {
                        ctx.index.resolve(&access.receiver, &schema.side)
                    };
                    let Some(target_id) = target_id else {
                        continue;
                    };
                    let target = &ctx.parsed[target_id];
                    let target_side = target.header.schema.side;
                    if target_side != crate::config::Side::Shared && target_side != schema.side {
                        continue;
                    }

                    match target.header.kind {
                        FileKind::Enum => {
                            let Some(variants) = enum_variants.get(&target_id) else {
                                continue;
                            };
                            if !access.is_colon && variants.contains(&access.member) {
                                continue;
                            }
                            let hint = crate::diagnostics::did_you_mean(
                                &access.member,
                                variants.iter().map(String::as_str),
                            )
                            .map(|s| format!("; did you mean '{s}'?"))
                            .unwrap_or_default();
                            let span = map_span(access.member_location, access.member.len());
                            errors.push(Diagnostic::error(
                                "MINT0320",
                                path,
                                source,
                                span,
                                format!(
                                    "unknown enum variant '{}.{}'{hint}",
                                    access.receiver, access.member
                                ),
                                "",
                            ));
                        }
                        FileKind::Struct => {
                            if !valid_structs.contains(&target_id) {
                                continue;
                            }
                            let allowed = ["new", "clone"];
                            if !access.is_colon && allowed.contains(&access.member.as_str()) {
                                continue;
                            }
                            let hint = crate::diagnostics::did_you_mean(&access.member, allowed)
                                .map(|s| format!("; did you mean '{s}'?"))
                                .unwrap_or_default();
                            let span = map_span(access.member_location, access.member.len());
                            errors.push(Diagnostic::error(
                                "MINT0320",
                                path,
                                source,
                                span,
                                format!(
                                    "unknown member '{}.{}'{hint}",
                                    access.receiver, access.member
                                ),
                                "",
                            ));
                        }
                        FileKind::Class if target.header.schema.is_system() => {
                            if matches!(access.member.as_str(), "new" | "Destroy") {
                                continue;
                            }
                            let valid = system_member_set(ctx, target_id, target_id == id);
                            if valid.contains(&access.member) {
                                continue;
                            }
                            let hint = crate::diagnostics::did_you_mean(
                                &access.member,
                                valid.iter().map(String::as_str),
                            )
                            .map(|s| format!("; did you mean '{s}'?"))
                            .unwrap_or_default();
                            let span = map_span(access.member_location, access.member.len());
                            let sep = if access.is_colon { ':' } else { '.' };
                            errors.push(Diagnostic::error(
                                "MINT0320",
                                path,
                                source,
                                span,
                                format!(
                                    "unknown System member '{}{sep}{}'{hint}",
                                    access.receiver, access.member
                                ),
                                "",
                            ));
                        }
                        FileKind::Class if !target.header.schema.is_component() => {
                            if !hierarchy_complete(ctx, target_id) {
                                continue;
                            }
                            let valid = class_module_member_set(ctx, target_id, target_id == id);
                            if valid.contains(&access.member) {
                                continue;
                            }
                            let hint = crate::diagnostics::did_you_mean(
                                &access.member,
                                valid.iter().map(String::as_str),
                            )
                            .map(|s| format!("; did you mean '{s}'?"))
                            .unwrap_or_default();
                            let span = map_span(access.member_location, access.member.len());
                            let sep = if access.is_colon { ':' } else { '.' };
                            errors.push(Diagnostic::error(
                                "MINT0320",
                                path,
                                source,
                                span,
                                format!(
                                    "unknown member '{}{sep}{}'{hint}",
                                    access.receiver, access.member
                                ),
                                "",
                            ));
                        }
                        _ => {}
                    }
                }
            };

        let side_enums: Vec<(String, Vec<String>)> = enum_lists
            .iter()
            .filter(|(eid, _, _)| {
                let eside = ctx.parsed[*eid].header.schema.side;
                eside == crate::config::Side::Shared || eside == schema.side
            })
            .map(|(_, name, members)| (name.clone(), members.clone()))
            .collect();

        let mut match_errors = Diagnostics::default();
        for function in &class.functions {
            let locals = crate::codegen::file_locals_before(class, source, function.header.start);
            let original = &source[function.body.clone()];
            let Ok(preliminary) =
                crate::body::prepass::transform(path, original, source, function.body.start)
            else {
                continue;
            };
            let params: Vec<crate::body::ParamSpec> = function
                .params
                .iter()
                .map(|p| crate::body::ParamSpec {
                    name: p.name.clone(),
                    source_location: None,
                })
                .collect();
            let mut shadowed: std::collections::BTreeSet<String> = locals
                .iter()
                .cloned()
                .chain(shadows.iter().cloned())
                .collect();
            if let Ok(bound) =
                crate::body::bound_names(&format!("\n{}", preliminary.text), &params, function.line)
            {
                shadowed.extend(bound);
            }
            let active_enums: Vec<(String, Vec<String>)> = side_enums
                .iter()
                .filter(|(name, _)| !shadowed.contains(name))
                .cloned()
                .collect();
            let lowered = match crate::body::prepass::transform_with_enums(
                path,
                original,
                source,
                function.body.start,
                &active_enums,
                false,
            ) {
                Ok(lowered) => lowered,
                Err(match_err) => {
                    match_errors.extend(match_err);
                    continue;
                }
            };
            let body = format!("\n{}", lowered.text);
            let Ok((accesses, services)) =
                crate::body::free_member_and_service_accesses(&body, &params, function.line)
            else {
                continue;
            };
            let allow_self = !matches!(function.kind, crate::schema::MethodKind::Static);
            check_snippet(accesses, services, &locals, allow_self, &|loc, width| {
                let s = lowered.original_span(
                    source,
                    function.body.start,
                    loc.line.saturating_sub(function.line).max(1),
                    loc.column,
                );
                Span::new(source, s.start, (s.start + width).min(source.len()))
            });
        }

        let mut expressions = Vec::new();
        for (field, metadata) in class.fields.iter().zip(&schema.fields) {
            if let Some(ir) = &field.init_range {
                let start_line = Span::new(source, ir.start, ir.start).line;
                expressions.push((&source[ir.clone()], ir.start, start_line));
            } else if let Some(value) = field.initializer.as_deref() {
                expressions.push((
                    value,
                    field.range.start + source[field.range.clone()].rfind(value).unwrap_or(0),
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
        for (value, base, line) in expressions {
            let locals = crate::codegen::file_locals_before(class, source, base);
            let Ok(lowered) = crate::body::prepass::transform(path, value, source, base) else {
                continue;
            };
            let body = format!("\nreturn {}", lowered.text);
            let Ok((accesses, services)) =
                crate::body::free_member_and_service_accesses(&body, &[], line)
            else {
                continue;
            };
            check_snippet(accesses, services, &locals, false, &|loc, width| {
                let rel_line = loc.line.saturating_sub(line).max(1);
                let column = if rel_line == 1 {
                    loc.column.saturating_sub("return ".len()).max(1)
                } else {
                    loc.column.max(1)
                };
                let s = lowered.original_span(source, base, rel_line, column);
                Span::new(source, s.start, (s.start + width).min(source.len()))
            });
        }

        for range in &class.passthrough {
            let locals = crate::codegen::file_locals_before(class, source, range.start);
            let declaration = &source[range.clone()];
            let Ok((accesses, services)) =
                crate::body::free_member_and_service_accesses(&format!("\n{declaration}"), &[], 1)
            else {
                continue;
            };
            check_snippet(accesses, services, &locals, false, &|loc, width| {
                let local_span =
                    Span::at_line_column(declaration, loc.line.saturating_sub(1), loc.column);
                let start = range.start + local_span.start;
                Span::new(source, start, (start + width).min(source.len()))
            });
        }
        errors.extend(match_errors);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::test_support::{CONFIG, context, project, run_until};

    #[test]
    fn overlapping_directories_are_rejected() {
        let dir = project(
            "src = src\nout = src/out\nproject = default.project.json\ncache = .mint\n",
            &[("src/Enemy.mint", "@server\nclassName Enemy\n")],
        );
        let ctx = context(&dir);
        assert!(paths(&ctx).is_err());
    }

    #[test]
    fn undeclared_tag_fails_strict_validation() {
        let dir = project(
            "src = src\nout = out\nproject = default.project.json\ncache = .mint\ntagsStrict = true\ntags = Other\n",
            &[("src/Enemy.mint", "@server\nclassName Enemy\ntags Boss\n")],
        );
        let mut ctx = context(&dir);
        run_until(&mut ctx, "validate_project");
        let error = project_stage_error(&mut ctx);
        assert!(error.contains("MINT0731"), "{error}");
    }

    #[test]
    fn a_manual_package_inside_a_wally_folder_is_a_warning_and_the_build_proceeds() {
        let dir = project(
            CONFIG,
            &[
                ("src/Enemy.mint", "@server\nclassName Enemy\n"),
                ("Packages/Greeter.lua", "return nil\n"),
                (
                    "mint-packages.json",
                    "{\"Greeter\":{\"$path\":\"Packages/Greeter.lua\",\"source\":\"manual\"}}",
                ),
            ],
        );
        let mut ctx = context(&dir);
        run_until(&mut ctx, "emit_classes");
        assert!(
            ctx.warnings
                .iter()
                .any(|warning| warning.code == "MINT1608"),
            "warnings: {:?}",
            ctx.warnings
        );
    }

    fn project_stage_error(ctx: &mut BuildContext) -> String {
        format!(
            "{:?}",
            super::project(ctx).expect_err("validation must fail")
        )
    }

    #[test]
    fn valid_project_resolves_parents() {
        let dir = project(
            CONFIG,
            &[
                ("src/Base.mint", "@server\nclassName Base\n"),
                ("src/Child.mint", "@server\nextends Base\nclassName Child\n"),
            ],
        );
        let mut ctx = context(&dir);
        run_until(&mut ctx, "validate_project");
        super::project(&mut ctx).unwrap();
        assert_eq!(ctx.parents.len(), 2);
        assert_eq!(ctx.parents.iter().filter(|p| p.is_some()).count(), 1);
    }

    #[test]
    fn typed_external_write_to_replicated_field_is_rejected() {
        let dir = project(
            CONFIG,
            &[
                (
                    "src/Enemy.mint",
                    "@server\n@replicated\nclassName Enemy\n@replicated var hp: number = 100\n",
                ),
                (
                    "src/Hitter.mint",
                    "@server\nclassName Hitter\nfunc Hit(target: Enemy)\n    target.hp = 0\nend\n",
                ),
            ],
        );
        let mut ctx = context(&dir);
        run_until(&mut ctx, "replicated_writes");
        let error = format!("{:?}", replicated_writes(&mut ctx).expect_err("must fail"));
        assert!(error.contains("MINT1206"), "{error}");
    }
}
