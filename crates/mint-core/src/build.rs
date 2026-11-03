//! Minimal project build pipeline for the supported class vertical slice.
use crate::{
    codegen,
    config::Config,
    diagnostics::{Diagnostic, Diagnostics, Result, Span},
    project_loader,
    sourcemap::SourceMap,
};
use std::{
    fs,
    path::{Path, PathBuf},
};

fn io_error(path: &Path, error: impl std::fmt::Display) -> Diagnostics {
    Diagnostic::error(
        "MINT0002",
        path,
        "",
        Span::default(),
        format!("I/O error: {error}"),
        "check the project paths and permissions",
    )
    .into()
}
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
                    .expect("discovered under source")
                    .to_owned(),
            );
        }
    }
    Ok(())
}
/// Parse and validate every input before writing any generated class.
pub fn build(root: &Path) -> Result<Vec<PathBuf>> {
    let (config, _) = Config::load(root)?;
    let root = fs::canonicalize(root).map_err(|e| io_error(root, e))?;
    let src = root.join(&config.src);
    let out = root.join(&config.out);
    let cache = root.join(&config.cache);
    if cache.starts_with(&out)
        || out.starts_with(&cache)
        || cache.starts_with(&src)
        || src.starts_with(&cache)
    {
        return Err(io_error(
            &cache,
            "cache, source and output directories must not overlap",
        ));
    }
    let canonical_src = fs::canonicalize(&src).map_err(|e| io_error(&src, e))?;
    if !canonical_src.starts_with(&root) {
        return Err(io_error(
            &src,
            "source directory resolves outside the project",
        ));
    }
    let mut checked = root.clone();
    for part in config.out.components() {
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
                fs::create_dir(&checked).map_err(|e| io_error(&checked, e))?
            }
            Err(e) => return Err(io_error(&checked, e)),
        }
    }
    let canonical_out = fs::canonicalize(&out).map_err(|e| io_error(&out, e))?;
    if canonical_out.starts_with(&canonical_src) || canonical_src.starts_with(&canonical_out) {
        return Err(io_error(
            &out,
            "source and output directories must not overlap",
        ));
    }
    let mut files = vec![];
    discover(&src, &src, &mut files)?;
    let mut inputs = Vec::new();
    let mut outputs = Vec::new();
    let mut maps = Vec::new();
    for rel in files {
        let path = src.join(&rel);
        let source = fs::read_to_string(&path).map_err(|e| io_error(&path, e))?;
        if path.extension().is_some_and(|e| e == "luau") {
            outputs.push((out.join("shared").join(&rel), source));
        } else {
            inputs.push((path, source));
        }
    }
    // Index the complete project first so forward references, duplicate names,
    // side violations and inheritance cycles are detected before emitting files.
    let (_index, parsed) = project_loader::index_sources(&inputs, config.default_side.clone())?;
    for ((path, source), class) in inputs.iter().zip(parsed.iter()) {
        let (output, compiled, offsets) =
            codegen::compile_mapped(path, source, config.default_side.clone())?;
        let rel = path.strip_prefix(&src).expect("source under project src");
        let mut target = out.join(class.header.schema.side.as_str()).join(rel);
        target.set_extension("luau");
        let mut map_path = cache
            .join("maps")
            .join(target.strip_prefix(&out).expect("output under root"));
        map_path.set_extension("mintmap");
        let source_rel = path
            .strip_prefix(&root)
            .expect("source under root")
            .to_string_lossy()
            .replace('\\', "/");
        let map = SourceMap::from_offsets(source_rel, source, &output, &offsets, &compiled);
        let contents = serde_json::to_string_pretty(&map).expect("source map serializes");
        maps.push((map_path, contents));
        outputs.push((target, output));
    }
    let mut paths = std::collections::BTreeSet::new();
    for (path, _) in outputs.iter().chain(&maps) {
        if !paths.insert(path.clone()) {
            return Err(io_error(path, "multiple inputs map to the same output"));
        }
    }
    for (path, contents) in outputs.iter().chain(&maps) {
        let parent = path.parent().expect("output has parent");
        let mut current = root.clone();
        for part in parent
            .strip_prefix(&root)
            .expect("output stays beneath project directory")
            .components()
        {
            current.push(part);
            match fs::symlink_metadata(&current) {
                Ok(meta) if meta.file_type().is_symlink() => {
                    return Err(io_error(
                        &current,
                        "output path may not contain symbolic links",
                    ));
                }
                Ok(meta) if !meta.is_dir() => {
                    return Err(io_error(&current, "output component is not a directory"));
                }
                Ok(_) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    fs::create_dir(&current).map_err(|e| io_error(&current, e))?
                }
                Err(e) => return Err(io_error(&current, e)),
            }
        }
        if fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink()) {
            return Err(io_error(path, "output file may not be a symbolic link"));
        }
        fs::write(path, contents).map_err(|e| io_error(path, e))?;
    }
    Ok(outputs.into_iter().map(|(path, _)| path).collect())
}
