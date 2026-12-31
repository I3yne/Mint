//! Stage: discover and index the project.
//!
//! Reads: `root`, `src`, `out`, `config`, `plugins`, `overlays`, and
//! `mint-packages.json` when there is one.
//! Writes: `inputs`, `index`, `parsed`, `mapping`, and the pass-through
//! `.luau` outputs in `outputs`.
use super::{BuildContext, io_error};
use crate::diagnostics::{Diagnostic, Diagnostics, Result, Span};
use crate::invariant::Invariant;
use std::{
    fs,
    path::{Path, PathBuf},
};

fn discover(dir: &Path, root: &Path, files: &mut Vec<PathBuf>) -> Result<()> {
    let mut entries = fs::read_dir(dir)
        .map_err(|e| io_error(dir, e))?
        .collect::<std::io::Result<Vec<_>>>()
        .map_err(|e| io_error(dir, e))?;
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let p = entry.path();
        let ty = entry.file_type().map_err(|e| io_error(&p, e))?;
        if ty.is_symlink() {
            return Err(io_error(
                &p,
                "symbolic links in source tree are not supported",
            ));
        }
        if ty.is_dir() {
            discover(&p, root, files)?;
        } else if ty.is_file() && p.extension().is_some_and(|e| e == "mint" || e == "luau") {
            files.push(
                p.strip_prefix(root)
                    .invariant("discovered under source")
                    .to_owned(),
            );
        }
    }
    Ok(())
}

fn passthrough_side(path: &Path, bytes: &[u8]) -> crate::config::Side {
    use crate::config::Side;
    let first = bytes
        .split(|byte| *byte == b'\n')
        .next()
        .unwrap_or_default();
    match std::str::from_utf8(first).ok().map(str::trim) {
        Some("--@server") => Side::Server,
        Some("--@client") => Side::Client,
        Some("--@shared") => Side::Shared,
        _ if path
            .file_name()
            .is_some_and(|name| name.to_string_lossy().ends_with(".server.luau")) =>
        {
            Side::Server
        }
        _ if path
            .file_name()
            .is_some_and(|name| name.to_string_lossy().ends_with(".client.luau")) =>
        {
            Side::Client
        }
        _ => Side::Shared,
    }
}

/// Read one `.mint` source. A file that is not UTF-8 is `MINT0003`, pointing
/// at the first invalid byte, instead of an opaque I/O error: an editor that
/// saved the file as UTF-16 or Latin-1 is something the author can fix, and
/// "stream did not contain valid UTF-8" does not say which file or where.
pub(crate) fn read_source(path: &Path) -> Result<String> {
    let bytes = fs::read(path).map_err(|e| io_error(path, e))?;
    match String::from_utf8(bytes) {
        Ok(text) => Ok(crate::paths::normalise_text(&text)),
        Err(error) => {
            let valid = error.utf8_error().valid_up_to();
            let prefix = String::from_utf8_lossy(&error.as_bytes()[..valid]).into_owned();
            Err(Diagnostic::error(
                "MINT0003",
                path,
                &prefix,
                Span::new(&prefix, valid, valid),
                format!("source file is not valid UTF-8 (first invalid byte at offset {valid})"),
                "save the file as UTF-8",
            )
            .into())
        }
    }
}

/// Find every `.mint`/`.luau` file under `src`, read them, and index the
/// project so forward references, duplicate names, side violations and
/// inheritance cycles are detected before anything is emitted.
///
/// Also loads `mint-packages.json` when there is one (D183): problems of
/// the file itself are reported and stop the build here; a missing file is
/// not an error and leaves `ctx.mapping` empty — a class that declares a
/// package then gets MINT1605 in `validate_project`. The build never
/// creates or modifies the file.
pub(crate) fn run(ctx: &mut BuildContext) -> Result<()> {
    ctx.mapping = crate::packages::Mapping::load(&ctx.root)?;
    let mut files = vec![];
    discover(&ctx.src, &ctx.src, &mut files)?;
    // An unsaved buffer for a file that is not on disk yet takes the place it
    // will have once saved: the walk is depth first with names in order, which
    // is the order of the relative paths.
    for path in ctx.overlays.keys() {
        if let Ok(rel) = path.strip_prefix(&ctx.src)
            && rel.extension().is_some_and(|e| e == "mint")
            && let Err(at) = files.binary_search_by(|found| found.as_path().cmp(rel))
            && !files.iter().any(|found| found == rel)
        {
            files.insert(at, rel.to_owned());
        }
    }
    let mut inputs = Vec::new();
    let mut outputs = Vec::new();
    // A file that cannot be read does not stop the others from being checked
    // (M3). Its errors are kept, and the names it probably declares are handed
    // to the indexer so "unknown class" errors elsewhere are not reported on
    // top of them.
    let mut unreadable = Diagnostics::default();
    let mut missing = Vec::new();
    for rel in files {
        let path = ctx.src.join(&rel);
        if path.extension().is_some_and(|e| e == "luau") {
            match fs::read(&path) {
                Ok(bytes) => {
                    let side = passthrough_side(&path, &bytes);
                    outputs.push((ctx.out.join(side.as_str()).join(&rel), bytes));
                }
                Err(error) => unreadable.extend(io_error(&path, error)),
            }
        } else {
            // `read_source` strips a BOM and CRLF: both are things an editor
            // or a checkout adds, and neither is something the parser should see.
            crate::memo::checkpoint();
            // An editor buffer replaces the file on disk, saved or not.
            let text = match ctx.overlays.get(&path) {
                Some(text) => Ok(text.clone()),
                None => crate::memo::source(&path, read_source),
            };
            match text {
                Ok(source) => {
                    let canonical = ctx.config.syntax.canonicalize(&path, &source);
                    if !canonical.diagnostics.0.is_empty() {
                        unreadable.extend(canonical.diagnostics);
                        missing.extend(crate::project_loader::declared_names(&path, &source));
                        continue;
                    }
                    if let Some(map) = canonical.map {
                        ctx.syntax_maps
                            .insert(crate::paths::display_path(&path), map);
                    }
                    inputs.push((path, canonical.text));
                }
                Err(found) => {
                    unreadable.extend(found);
                    missing.extend(crate::project_loader::declared_names(&path, ""));
                }
            }
        }
    }
    ctx.inputs = inputs;
    // Index the complete project first so forward references, duplicate names,
    // side violations and inheritance cycles are detected before emitting files.
    let indexed = crate::project_loader::index_project(
        &ctx.inputs,
        ctx.config.default_side,
        &ctx.plugins,
        &missing,
    );
    let (index, parsed) = match indexed {
        Ok(indexed) if unreadable.0.is_empty() => indexed,
        Ok(_) => return Err(unreadable),
        Err(found) => {
            unreadable.extend(found);
            return Err(unreadable);
        }
    };
    ctx.index = index;
    ctx.parsed = parsed;
    ctx.outputs = outputs;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::test_support::{CONFIG, context, project};

    #[test]
    fn discovers_and_indexes_mint_sources() {
        let dir = project(CONFIG, &[("src/Enemy.mint", "@server\nclassName Enemy\n")]);
        let mut ctx = context(&dir);
        run(&mut ctx).unwrap();
        assert_eq!(ctx.inputs.len(), 1);
        assert_eq!(ctx.parsed.len(), 1);
        assert_eq!(
            ctx.parsed[0].header.schema.class_name.as_deref(),
            Some("Enemy")
        );
    }

    #[test]
    fn passes_luau_files_through_to_their_side() {
        let dir = project(
            CONFIG,
            &[
                ("src/Enemy.mint", "@server\nclassName Enemy\n"),
                ("src/helper.server.luau", "return {}\n"),
            ],
        );
        let mut ctx = context(&dir);
        run(&mut ctx).unwrap();
        assert_eq!(ctx.inputs.len(), 1);
        assert_eq!(ctx.outputs.len(), 1);
        assert!(ctx.outputs[0].0.ends_with("server/helper.server.luau"));
    }

    #[test]
    fn index_error_stops_the_stage() {
        let dir = project(
            CONFIG,
            &[
                ("src/A.mint", "className Same\n"),
                ("src/B.mint", "className Same\n"),
            ],
        );
        let mut ctx = context(&dir);
        assert!(run(&mut ctx).is_err());
    }
}
