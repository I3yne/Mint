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
