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
//! `project` runs after the IR stages: tags-strict, parent resolution and
//! plugin component init validation. Reads: `inputs`, `parsed`, `index`,
//! `config`, `plugins`, `src`. Writes: `parents`, `warnings`.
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
    ctx.parents = parents;
    errors.finish()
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
