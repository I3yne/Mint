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
        Span::new("", 0, 0),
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuildTarget {
    Roblox,
    Lune,
}

/// Parse and validate every input before writing any generated class.
/// Upper bound on how long the generated client bootstrap waits for its
/// ReplicatedStorage root before warning and continuing.
const CLIENT_WAIT_SECONDS: f64 = 5.0;

pub fn build(root: &Path) -> Result<Vec<PathBuf>> {
    build_target(root, BuildTarget::Roblox)
}

fn lune_require(from: &Path, to: &Path) -> String {
    let from_dir = from.parent().expect("output parent");
    let a: Vec<_> = from_dir.components().collect();
    let b: Vec<_> = to.components().collect();
    let common = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let mut pieces = vec!["..".to_owned(); a.len() - common];
    pieces.extend(
        b[common..]
            .iter()
            .map(|part| part.as_os_str().to_string_lossy().into_owned()),
    );
    if let Some(last) = pieces.last_mut()
        && last.ends_with(".luau")
    {
        last.truncate(last.len() - 5);
    }
    let mut path = pieces.join("/");
    if !path.starts_with('.') {
        path = format!("./{path}");
    }
    format!("require({})", serde_json::to_string(&path).unwrap())
}

pub struct BuildReport {
    pub files: Vec<PathBuf>,
    pub warnings: Vec<Diagnostic>,
    pub compiled: usize,
    pub reused: usize,
    pub written: usize,
    pub system_startup: std::collections::BTreeMap<String, Vec<Vec<String>>>,
}

pub fn build_target(root: &Path, target_kind: BuildTarget) -> Result<Vec<PathBuf>> {
    build_report(root, target_kind).map(|report| report.files)
}

pub fn build_report(root: &Path, target_kind: BuildTarget) -> Result<BuildReport> {
    build_report_with_mode(root, target_kind, None)
}

pub fn build_report_with_mode(
    root: &Path,
    target_kind: BuildTarget,
    mode: Option<crate::config::Mode>,
) -> Result<BuildReport> {
    let (mut config, config_diagnostics) = Config::load(root)?;
    if let Some(mode) = mode {
        config.mode = mode;
    }
    let plugins = crate::plugins::PluginSet::load(root, &config.plugins)?;
    let mut warnings = config_diagnostics.0;
    if target_kind == BuildTarget::Lune && config.registry == crate::config::Registry::Lazy {
        warnings.push(
            Diagnostic::error(
                "MINT0603",
                root.join("mint.config"),
                "",
                Span::new("", 0, 0),
                "Lune may not allow uncached require inside a lazy registry metamethod",
                "use registry = eager or preload modules before accessing a lazy registry",
            )
            .warning(),
        );
    }
    // `paths::canonical`, not `fs::canonicalize`: on Windows the latter returns a
    // `\\?\` verbatim path, and `src`/`out`/`cache` below all derive from this one,
    // so the prefix would reach every diagnostic, source map, IR and schema path.
    let root = crate::paths::canonical(root).map_err(|e| io_error(root, e))?;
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
    let canonical_src = crate::paths::canonical(&src).map_err(|e| io_error(&src, e))?;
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
    let canonical_out = crate::paths::canonical(&out).map_err(|e| io_error(&out, e))?;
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
    let mut artifacts = Vec::new();
    let mut compiled_count = 0;
    let mut reused_count = 0;
    let compiler_hash = std::env::current_exe()
        .ok()
        .and_then(|path| fs::read(path).ok())
        .map(|bytes| crate::storage::hash(&bytes));
    for rel in files {
        let path = src.join(&rel);
        if path.extension().is_some_and(|e| e == "luau") {
            let bytes = fs::read(&path).map_err(|e| io_error(&path, e))?;
            let side = passthrough_side(&path, &bytes);
            outputs.push((out.join(side.as_str()).join(&rel), bytes));
        } else {
            // `paths::read_text` strips a BOM and CRLF: both are things an editor
            // or a checkout adds, and neither is something the parser should see.
            let source = crate::paths::read_text(&path).map_err(|e| io_error(&path, e))?;
            inputs.push((path, source));
        }
    }
    // Index the complete project first so forward references, duplicate names,
    // side violations and inheritance cycles are detected before emitting files.
    let (mut index, parsed) =
        project_loader::index_sources_with_plugins(&inputs, config.default_side, &plugins)?;
    // Replication: build the transport-independent IR before emitting anything,
    // so a bad `@remote` fails the build without half-written output.
    let remote_enabled = config.plugins.iter().any(|name| name == "replication");
    let mut data_shapes: Vec<crate::remote::DataShape> = Vec::new();
    for (path, source) in &inputs {
        if let Ok(crate::skeleton::ParsedFile::Data(file)) =
            crate::skeleton::parse_file(path, source, config.default_side)
        {
            let side = crate::parser::parse_header(path, source, config.default_side)
                .map(|header| header.schema.side)
                .unwrap_or(crate::config::Side::Shared);
            // Both enums and structs can be a remote parameter: an enum by its
            // member list, a struct by its field types.
            let is_enum = file.kind == crate::data_file::DataKind::Enum;
            data_shapes.push(crate::remote::DataShape {
                name: file.name.clone(),
                side,
                members: file.members.iter().map(|m| m.name.clone()).collect(),
                fields: file
                    .members
                    .iter()
                    .map(|m| (m.name.clone(), m.type_name.clone()))
                    .collect(),
                is_enum,
                // Data modules keep their source folder in the output, which is
                // where a facade must import them from.
                dir: Path::new(path)
                    .strip_prefix(&src)
                    .ok()
                    .and_then(|relative| relative.parent())
                    .map(|parent| parent.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_default()
                    .trim_matches('/')
                    .to_string(),
            });
        }
    }
    let remote_config = crate::remote::RemoteConfig::from_config(&config);
    let mut remotes = crate::remote::collect(&index, &data_shapes, &remote_config, remote_enabled)?;
    warnings.extend(crate::remote::limit_warnings(&remotes, &remote_config));
    // Facade placement mirrors the class's folder below `src`, so both sides and
    // the loader agree on one path without any generated Luau knowing about it.
    for remote in &mut remotes.remotes {
        let path = Path::new(&remote.file);
        let relative = path.strip_prefix(&src).ok().unwrap_or(path);
        if let Some(parent) = relative.parent() {
            let dir = parent.to_string_lossy().replace('\\', "/");
            remote.dir = dir.trim_matches('/').to_string();
        }
    }
    crate::remote::annotate_schemas(&mut index, &remotes);
    // (server, client) loaders that exist for this build.
    let mut remote_sides = (false, false);
    if !remotes.is_empty() {
        // Facades and the per-side loader are wholly generated, so they are
        // written like pass-through files rather than compiled artifacts.
        use crate::remote_backend::{Backend, RemoteEventBackend};
        let backend = RemoteEventBackend::default();
        // Generated code names the project's actual shared tree, because a side
        // module cannot reach it through relative parents.
        let shared = crate::rojo::RojoMap::load(&root.join(&config.project))?
            .replicated_storage_child_for(&out.join("shared"))
            .unwrap_or_else(|| "Shared".into());
        for generated in backend
            .facades(&remotes, &shared)
            .into_iter()
            .chain(backend.loaders(&remotes, &shared, &remote_config.folder))
        {
            // Remember which sides got a loader: the bootstrap below must call
            // `load()` before any phase, and `outputs` is not on disk yet.
            if generated.path == "server/MintRemotes.luau" {
                remote_sides.0 = true;
            }
            if generated.path == "client/MintRemotes.luau" {
                remote_sides.1 = true;
            }
            // A generated file gets a map too, so `mint map` on a trace through
            // a facade lands on the `.mint` line that declared the remote.
            if let Some((file, line)) = &generated.origin {
                let target = out.join(&generated.path);
                let mut map_path = cache
                    .join("maps")
                    .join(target.strip_prefix(&out).expect("output under root"));
                map_path.set_extension("mintmap");
                if let Some(parent) = map_path.parent() {
                    fs::create_dir_all(parent).map_err(|e| io_error(parent, e))?;
                }
                // Compared through `display_path` on both sides rather than as raw
                // `to_string_lossy` against the schema's string: those agree today
                // only because both derive from the same stripped root, and a
                // future change to either side would silently blank the source map
                // (the empty string below is the failure mode, and it produces a
                // map that points at line 1 of nothing).
                let source = inputs
                    .iter()
                    .find(|(path, _)| crate::paths::display_path(path) == file.as_str())
                    .map(|(_, text)| text.as_str())
                    .unwrap_or("");
                let map =
                    crate::remote_backend::generated_map(file, source, &generated.source, *line);
                let encoded = serde_json::to_vec_pretty(&map).expect("map serializes");
                fs::write(&map_path, encoded).map_err(|e| io_error(&map_path, e))?;
            }
            outputs.push((out.join(&generated.path), generated.source.into_bytes()));
        }
    }
    if !remotes.is_empty() {
        crate::remote::write_ir(&root, &config.cache, &remotes)
            .map_err(|e| io_error(&root.join(&config.cache), e))?;
    }
    // `@replicated` is a separate manifest because it has a separate reader:
    // the client bootstrap and the runtime load it without touching remotes.
    let replicated = crate::replication::collect(
        &index,
        &remote_config,
        &data_shapes,
        remote_enabled,
        (config.replication_rate, config.replication_snapshot_chunk),
    )?;
    // The IR retains per-class snapshot chunks for a future scheduler, but the
    // current sender only uses the project-wide budget. Never silently imply
    // that an explicit class option changes wire behavior.
    for (id, class) in parsed.iter().enumerate() {
        let Some(options) = class.header.schema.annotation_args.get("replicated") else {
            continue;
        };
        if !options.split(',').any(|part| {
            part.split_once('=')
                .is_some_and(|(key, _)| key.trim() == "chunk")
        }) {
            continue;
        }
        let (path, source) = &inputs[id];
        let tokens = crate::lexer::tokenize(path, source)?;
        for range in &class.header.annotation_ranges {
            let header: Vec<_> = tokens
                .iter()
                .filter(|token| {
                    !token.trivia && token.span.start >= range.start && token.span.end <= range.end
                })
                .collect();
            if header.get(1).is_none_or(|token| token.text != "replicated") {
                continue;
            }
            if let Some(pair) = header
                .windows(2)
                .find(|pair| pair[0].text == "chunk" && pair[1].text == "=")
            {
                warnings.push(Diagnostic::error("MINT1215", path, source, pair[0].span.clone(), "class-level `@replicated(chunk = ...)` is ignored", "remove `chunk` and configure the project-wide `replicationSnapshotChunk` instead").warning());
            }
        }
    }
    // A write through another object cannot trigger that object's generated
    // replication marker. Diagnose typed receivers and warn for unknown ones.
    for (id, class) in parsed.iter().enumerate() {
        let (path, source) = &inputs[id];
        for function in &class.functions {
            let body = &source[function.body.clone()];
            let lowered = crate::body::prepass::transform(path, body, source, function.body.start)?;
            for (offset, receiver, field, ty) in
                crate::body::spike::external_field_writes(&lowered.text, &function.params)
            {
                let matching = replicated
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
                    return Err(Diagnostic::error("MINT1206", path, source, Span::new(source, at, at + receiver.len()), format!("external write to replicated field '{receiver}.{field}' is not instrumented"), "move the write into a method on the replicated object").into());
                }
                if known.is_none() {
                    warnings.push(Diagnostic::error("MINT1214", path, source, Span::new(source, at, at + receiver.len()), format!("'{receiver}.{field}' may be an external write to a replicated field"), "write through a method of the replicated class, or verify that this is an unrelated object").warning());
                }
            }
        }
    }
    crate::replication::annotate_schemas(&mut index, &replicated);
    crate::replication::write_ir(&root, &config.cache, &replicated)
        .map_err(|e| io_error(&root.join(&config.cache), e))?;
    if config.tags_strict {
        for (id, class) in parsed.iter().enumerate() {
            for tag in class
                .header
                .schema
                .tags
                .iter()
                .chain(&class.header.schema.tracked_tags)
            {
                if !config.tags.contains(tag) {
                    let (path, source) = &inputs[id];
                    let start = crate::lexer::tokenize(path, source)?
                        .iter()
                        .find(|token| {
                            !token.trivia
                                && token.text == tag
                                && token.span.start < class.header.member_offset
                        })
                        .map_or(0, |token| token.span.start);
                    return Err(Diagnostic::error(
                        "MINT0731",
                        path,
                        source,
                        Span::new(source, start, start + tag.len()),
                        format!("tag '{tag}' is not declared in mint.config"),
                        "add it to the tags list or disable tagsStrict",
                    )
                    .into());
                }
            }
        }
    }
    let parents: Vec<Option<usize>> = parsed
        .iter()
        .enumerate()
        .map(|(id, class)| {
            let schema = &class.header.schema;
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
                    .or_else(|| inputs.iter().position(|(p, _)| *p == relative))
            }
        })
        .collect();
    fn has_composition(
        index: &crate::project::ProjectIndex,
        parents: &[Option<usize>],
        id: usize,
    ) -> bool {
        index.components_from(id).next().is_some()
            || parents[id].is_some_and(|parent| has_composition(index, parents, parent))
    }
    for (id, class) in parsed.iter().enumerate() {
        plugins.validate_component_init(
            &inputs[id].0,
            &inputs[id].1,
            class,
            parents[id].map(|parent| &parsed[parent]),
        )?;
    }
    let output_path = |id: usize| {
        let rel = inputs[id]
            .0
            .strip_prefix(&src)
            .expect("source under project src");
        let mut target = out.join(parsed[id].header.schema.side.as_str()).join(rel);
        target.set_extension("luau");
        target
    };
    // Where a class's facade lives in `out`. Mirrors the class's folder below
    // `src`, exactly as the backend places it.
    let facade_output_path = |out: &Path, schema: &crate::schema::ClassSchema| -> PathBuf {
        let class = schema
            .class_name
            .clone()
            .unwrap_or_else(|| schema.name.clone());
        let relative = Path::new(&schema.file);
        let below = relative
            .strip_prefix(&src)
            .ok()
            .and_then(|path| path.parent())
            .map(|parent| parent.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default();
        let below = below.trim_matches('/');
        if below.is_empty() {
            out.join("shared").join(format!("{class}Remotes.luau"))
        } else {
            out.join("shared")
                .join(below)
                .join(format!("{class}Remotes.luau"))
        }
    };
    // `<Folder>/<Class>Replica.luau`, mirroring the source layout the way
    // `facade_output_path` does for remotes.
    let replica_facade_output_path = |out: &Path, schema: &crate::schema::ClassSchema| -> PathBuf {
        let class = schema
            .class_name
            .clone()
            .unwrap_or_else(|| schema.name.clone());
        let below = Path::new(&schema.file)
            .strip_prefix(&src)
            .ok()
            .and_then(|path| path.parent())
            .map(|parent| parent.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default();
        let below = below.trim_matches('/');
        if below.is_empty() {
            out.join("shared").join(format!("{class}Replica.luau"))
        } else {
            out.join("shared")
                .join(below)
                .join(format!("{class}Replica.luau"))
        }
    };
    // A class on the opposite side is reachable only through a generated module:
    // `<Class>Remotes.luau` if it owns remotes, else `<Class>Replica.luau` if it
    // replicates. `None` means the class module itself is the right target.
    let opposite_module = |other: usize, caller: crate::config::Side| -> Option<PathBuf> {
        if caller.sees(&parsed[other].header.schema.side) {
            return None;
        }
        if index.has_remotes(other) {
            return Some(facade_output_path(&out, &parsed[other].header.schema));
        }
        let qualified = parsed[other]
            .header
            .schema
            .class_name
            .clone()
            .unwrap_or_else(|| parsed[other].header.schema.name.clone());
        replicated
            .for_class(&qualified)
            .map(|_| replica_facade_output_path(&out, &parsed[other].header.schema))
    };
    // Whether a cross-side import of `other` lands on `<Class>Replica.luau`, which
    // is what decides if the emitted module needs a `type X = X.XReplica` alias.
    // A remotes facade exports stubs and gets no alias; a replica facade needs one
    // or `Enemy?` is an unknown type in client code.
    //
    // This must agree with `opposite_module`: a class visible to the caller is
    // imported directly, so it keeps its own class type and must NOT be aliased to
    // a replica (a server importing its own replicated class is the common case).
    let replica_facade_target = |other: usize, caller: crate::config::Side| -> bool {
        if caller.sees(&parsed[other].header.schema.side) {
            return false;
        }
        if index.has_remotes(other) {
            return false;
        }
        let qualified = parsed[other]
            .header
            .schema
            .class_name
            .clone()
            .unwrap_or_else(|| parsed[other].header.schema.name.clone());
        replicated.for_class(&qualified).is_some()
    };
    // Every Mint class derives from Object, even when it has no hooks.
    let uses_runtime: Vec<bool> = parsed
        .iter()
        .map(|class| class.header.kind == crate::parser::FileKind::Class)
        .collect();
    fn components_need_maid(
        index: &crate::project::ProjectIndex,
        parsed: &[crate::skeleton::ParsedClass],
        id: usize,
    ) -> bool {
        index.components_from(id).any(|component| {
            parsed[component].header.schema.uses_maid
                || components_need_maid(index, parsed, component)
        })
    }
    let uses_maid: Vec<bool> = parsed
        .iter()
        .enumerate()
        .map(|(id, class)| {
            class.header.schema.uses_maid
                || components_need_maid(&index, &parsed, id)
                || parents[id].is_some_and(|parent| components_need_maid(&index, &parsed, parent))
                || parents[id].is_some_and(|parent| {
                    parsed[parent].header.schema.uses_maid
                        || class.header.schema.ons.iter().any(|handler| {
                            parsed[parent]
                                .header
                                .schema
                                .signals
                                .iter()
                                .any(|signal| signal.name == handler.target)
                        })
                })
        })
        .collect();
    fn components_have_event(
        index: &crate::project::ProjectIndex,
        parsed: &[crate::skeleton::ParsedClass],
        id: usize,
        kind: crate::schedule::EventKind,
    ) -> bool {
        index.components_from(id).any(|child| {
            parsed[child]
                .header
                .schema
                .ons
                .iter()
                .any(|handler| crate::schedule::event_kind(&handler.target) == Some(kind))
                || components_have_event(index, parsed, child, kind)
        })
    }
    fn components_have_shutdown(
        index: &crate::project::ProjectIndex,
        parsed: &[crate::skeleton::ParsedClass],
        id: usize,
    ) -> bool {
        index.components_from(id).any(|child| {
            parsed[child]
                .header
                .schema
                .ons
                .iter()
                .any(|handler| handler.target == "Shutdown")
                || components_have_shutdown(index, parsed, child)
        })
    }
    let uses_scheduler: Vec<bool> = parsed
        .iter()
        .enumerate()
        .map(|(id, class)| {
            class.header.schema.ons.iter().any(|handler| {
                crate::schedule::event_kind(&handler.target)
                    == Some(crate::schedule::EventKind::RunService)
            }) || components_have_event(&index, &parsed, id, crate::schedule::EventKind::RunService)
        })
        .collect();
    let uses_phase: Vec<bool> = parsed
        .iter()
        .enumerate()
        .map(|(id, class)| {
            class.header.schema.ons.iter().any(|handler| {
                crate::schedule::event_kind(&handler.target)
                    == Some(crate::schedule::EventKind::Phase)
            }) || components_have_event(&index, &parsed, id, crate::schedule::EventKind::Phase)
        })
        .collect();
    let pooled_descendants: Vec<bool> = (0..parsed.len())
        .map(|ancestor| {
            parsed.iter().enumerate().any(|(id, class)| {
                let mut next = parents[id];
                while let Some(parent) = next {
                    if parent == ancestor && class.header.pooled {
                        return true;
                    }
                    next = parents[parent];
                }
                false
            })
        })
        .collect();
    let builtin_uses: Vec<Vec<String>> = parsed
        .iter()
        .enumerate()
        .map(|(id, class)| {
            crate::builtins::used(
                &inputs[id].0,
                &inputs[id].1,
                class,
                &index,
                parents[id].map(|parent| &parsed[parent]),
                &plugins,
            )
        })
        .collect::<Result<_>>()?;
    let uses_mint: Vec<bool> = inputs
        .iter()
        .enumerate()
        .map(|(id, (path, source))| {
            !parsed[id].header.schema.implements.is_empty()
                || parents[id].is_some_and(|parent| {
                    !crate::interface_file::composed_interfaces(&index, &parsed, parent).is_empty()
                })
                || (uses_phase[id] && !parsed[id].header.schema.is_system())
                || has_composition(&index, &parents, id)
                || !parsed[id].header.schema.tracked_tags.is_empty()
                || parents[id]
                    .is_some_and(|parent| !parsed[parent].header.schema.tracked_tags.is_empty())
                || (config.mode == crate::config::Mode::Debug
                    && uses_scheduler[id]
                    && !parsed[id].header.schema.is_system())
                || crate::lexer::tokenize(path, source).is_ok_and(|tokens| {
                    tokens
                        .iter()
                        .any(|token| !token.trivia && token.text == "Mint")
                })
        })
        .collect();
    const PLUGIN_RUNTIME: [&str; 11] = [
        "Services",
        "Signal",
        "Mint",
        "Object",
        "Maid",
        "Scheduler",
        "Pool",
        "Timer",
        "Spring",
        "TweenHelper",
        "TableUtil",
    ];
    let provided_used: Vec<_> = plugins
        .plugins
        .iter()
        .flat_map(|plugin| &plugin.modules)
        .filter(|module| {
            builtin_uses
                .iter()
                .any(|names| names.contains(&module.name))
        })
        .collect();
    let plugin_dependencies: Vec<&str> = PLUGIN_RUNTIME
        .into_iter()
        .filter(|name| {
            provided_used
                .iter()
                .any(|module| module.source.contains(&format!("__MINT_REQUIRE_{name}__")))
        })
        .collect();
    let server_schedule =
        crate::schedule::build_composed(crate::config::Side::Server, &inputs, &parsed, &index)?;
    let client_schedule =
        crate::schedule::build_composed(crate::config::Side::Client, &inputs, &parsed, &index)?;
    if uses_scheduler.iter().any(|used| *used) || uses_phase.iter().any(|used| *used) {
        outputs.push((
            out.join("server/MintSchedule.luau"),
            crate::schedule::emit(&server_schedule).into_bytes(),
        ));
        outputs.push((
            out.join("client/MintSchedule.luau"),
            crate::schedule::emit(&client_schedule).into_bytes(),
        ));
        outputs.push((
            out.join("shared/Mint/MintSchedule.luau"),
            crate::schedule::emit_combined(
                &server_schedule,
                &client_schedule,
                target_kind == BuildTarget::Lune,
            )
            .into_bytes(),
        ));
    }
    let manual_lifecycle = !config.bootstrap
        && parsed.iter().enumerate().any(|(id, class)| {
            class.header.schema.is_system()
                || (!class.header.schema.is_component()
                    && components_have_shutdown(&index, &parsed, id))
                || (!class.header.schema.is_component()
                    && class
                        .header
                        .schema
                        .ons
                        .iter()
                        .any(|handler| handler.target == "Shutdown"))
        });
    let uses_signal: Vec<bool> = parsed
        .iter()
        .map(|class| !class.header.schema.signals.is_empty())
        .collect();
    if uses_runtime.iter().any(|used| *used)
        || config.bootstrap
        || manual_lifecycle
        || uses_mint.iter().any(|used| *used)
        || builtin_uses.iter().any(|names| !names.is_empty())
    {
        let mut modules = vec![];
        if uses_runtime.iter().any(|used| *used) {
            modules.push("Object");
        }
        if config.bootstrap || manual_lifecycle || uses_mint.iter().any(|used| *used) {
            modules.push("Mint");
        }
        if uses_scheduler.iter().any(|used| *used) || uses_phase.iter().any(|used| *used) {
            modules.push("Services");
        }
        if uses_maid.iter().any(|used| *used) {
            modules.push("Maid");
        }
        if uses_signal.iter().any(|used| *used) {
            modules.push("Signal");
        }
        if uses_scheduler.iter().any(|used| *used) {
            modules.push("Scheduler");
        }
        if parsed.iter().any(|class| class.header.pooled) {
            modules.push("Pool");
        }
        modules.extend(plugin_dependencies.iter().copied());
        // `@remote` facades require `Mint/Net` directly, so it joins the
        // closure whenever one is emitted. A project that enables the plugin but
        // declares no remotes pays nothing for it.
        let facades_emitted = index.has_remotes_at_least_one();
        if remote_enabled && facades_emitted && !modules.contains(&"Net") {
            modules.push("Net");
        }
        // Same rule for replication: only a project that actually replicates
        // gets the runtime. A class that does not replicate pays neither the
        // file nor the require.
        if !replicated.is_empty() && !modules.contains(&"Replication") {
            modules.push("Replication");
        }

        if parsed
            .iter()
            .any(|class| class.header.schema.annotations.iter().any(|a| a == "bind"))
        {
            modules.push("Binding");
            if config.mode == crate::config::Mode::Debug && !modules.contains(&"Mint") {
                modules.push("Mint");
            }
        }

        for names in &builtin_uses {
            for name in names {
                if plugins.module(name).is_none() {
                    modules.push(name.as_str());
                }
            }
        }
        for (name, contents) in crate::runtime_assets::collect_with(
            &modules,
            target_kind == BuildTarget::Lune,
            config.native_scheduler,
        )? {
            outputs.push((out.join("shared/Mint").join(name), contents));
        }
    }
    for module in provided_used {
        let module_path = out
            .join(module.side.as_str())
            .join("Mint")
            .join(format!("{}.luau", module.name));
        let rojo = if target_kind == BuildTarget::Roblox && !plugin_dependencies.is_empty() {
            Some(crate::rojo::RojoMap::load(&root.join(&config.project))?)
        } else {
            None
        };
        let mut contents = module.source.clone();
        for dependency in &plugin_dependencies {
            let marker = format!("__MINT_REQUIRE_{dependency}__");
            if contents.contains(&marker) {
                let target = out.join("shared/Mint").join(format!("{dependency}.luau"));
                let require = if let Some(rojo) = &rojo {
                    rojo.module_require(
                        &module_path,
                        &target,
                        &module.side,
                        &crate::config::Side::Shared,
                        config.client_wait_for_child,
                    )?
                } else {
                    lune_require(&module_path, &target)
                };
                contents = contents.replace(&marker, &require);
            }
        }
        let unresolved = crate::lexer::tokenize(&module.path, &contents)?
            .into_iter()
            .find(|token| !token.trivia && token.text.starts_with("__MINT_REQUIRE_"));
        if let Some(token) = unresolved {
            return Err(Diagnostic::error(
                "MINT0001",
                &module.path,
                &contents,
                token.span,
                format!("unknown runtime dependency placeholder '{}'", token.text),
                "use a supported __MINT_REQUIRE_<runtime module>__ placeholder",
            )
            .into());
        }
        outputs.push((module_path, contents.into_bytes()));
    }
    for (id, ((path, source), class)) in inputs.iter().zip(parsed.iter()).enumerate() {
        let import_ids: Vec<_> = index.value_imports_from(id).collect();
        let needs_require = parents[id].is_some()
            || !import_ids.is_empty()
            || uses_runtime[id]
            || uses_signal[id]
            || !class.header.schema.implements.is_empty()
            || !builtin_uses[id].is_empty();
        let rojo = if target_kind == BuildTarget::Roblox && needs_require {
            Some(crate::rojo::RojoMap::load(&root.join(&config.project))?)
        } else {
            None
        };
        let require_for = |other: usize| -> Result<String> {
            // A reference that crossed sides resolved through a facade, so the
            // require must name the facade, not the (invisible) class module.
            let target = opposite_module(other, class.header.schema.side)
                .unwrap_or_else(|| output_path(other));
            if let Some(rojo) = &rojo {
                rojo.module_require(
                    &output_path(id),
                    &target,
                    &class.header.schema.side,
                    &crate::config::Side::Shared,
                    config.client_wait_for_child,
                )
            } else {
                Ok(lune_require(&output_path(id), &target))
            }
        };
        let require = parents[id].map(require_for).transpose()?;
        let parent = parents[id].map(|parent| codegen::Parent {
            class: &parsed[parent],
            require: require.as_deref().unwrap(),
        });
        let interface_ids = if class.header.schema.is_component() {
            Vec::new()
        } else {
            let mut ids = Vec::new();
            for (_, usage) in crate::interface_file::composed_interfaces(&index, &parsed, id) {
                if let Some(target) = index.resolve(&usage.name, &class.header.schema.side)
                    && !ids.contains(&target)
                {
                    ids.push(target);
                }
            }
            ids
        };
        let interface_requires = interface_ids
            .iter()
            .map(|&other| require_for(other))
            .collect::<Result<Vec<_>>>()?;
        let interfaces = interface_ids
            .iter()
            .zip(&interface_requires)
            .map(|(&other, require)| codegen::Import {
                name: parsed[other]
                    .header
                    .schema
                    .class_name
                    .as_deref()
                    .expect("named interface"),
                require,
                facade: false,
                replica: false,
            })
            .collect::<Vec<_>>();
        let parent_has_interfaces = parents[id].is_some_and(|parent| {
            !crate::interface_file::composed_interfaces(&index, &parsed, parent).is_empty()
        });
        let component_ids = index.components_from(id).collect::<Vec<_>>();
        let component_requires = component_ids
            .iter()
            .map(|&other| require_for(other))
            .collect::<Result<Vec<_>>>()?;
        fn flattened_components<'a>(
            index: &crate::project::ProjectIndex,
            parsed: &'a [crate::skeleton::ParsedClass],
            id: usize,
            output: &mut Vec<&'a crate::skeleton::ParsedClass>,
        ) {
            for component in index.components_from(id) {
                flattened_components(index, parsed, component, output);
                output.push(&parsed[component]);
            }
        }
        let mut component_members = Vec::new();
        let mut ancestors = Vec::new();
        let mut ancestor = parents[id];
        while let Some(parent) = ancestor {
            ancestors.push(parent);
            ancestor = parents[parent];
        }
        for parent in ancestors.into_iter().rev() {
            flattened_components(&index, &parsed, parent, &mut component_members);
        }
        let mut own_component_members = Vec::new();
        flattened_components(&index, &parsed, id, &mut own_component_members);
        component_members.extend(own_component_members.iter().copied());
        let parent_component_scheduler = parents[id].is_some_and(|parent| {
            components_have_event(
                &index,
                &parsed,
                parent,
                crate::schedule::EventKind::RunService,
            )
        });
        let components = component_ids
            .iter()
            .zip(&component_requires)
            .map(|(&other, require)| codegen::ComponentImport {
                class: &parsed[other],
                require,
            })
            .collect::<Vec<_>>();
        let import_requires: Vec<_> = import_ids
            .iter()
            .map(|other| require_for(*other))
            .collect::<Result<_>>()?;
        let imports: Vec<_> = import_ids
            .iter()
            .zip(&import_requires)
            .map(|(other, require)| codegen::Import {
                name: parsed[*other]
                    .header
                    .schema
                    .class_name
                    .as_deref()
                    .expect("named class reference"),
                require,
                // A class on the other side is reachable only through the module
                // generated for it: `<Class>Remotes` when it owns remotes, and
                // `<Class>Replica` when it replicates (D077). Either way it exports
                // a facade, not a class, so no type alias is emitted.
                facade: opposite_module(*other, class.header.schema.side).is_some(),
                replica: replica_facade_target(*other, class.header.schema.side),
            })
            .collect();
        let builtin_requires: Vec<String> = builtin_uses[id]
            .iter()
            .map(|name| {
                let side = plugins
                    .module(name)
                    .map_or(crate::config::Side::Shared, |module| module.side);
                let target = out
                    .join(side.as_str())
                    .join("Mint")
                    .join(format!("{name}.luau"));
                if let Some(rojo) = &rojo {
                    rojo.module_require(
                        &output_path(id),
                        &target,
                        &class.header.schema.side,
                        &side,
                        config.client_wait_for_child,
                    )
                } else {
                    Ok(lune_require(&output_path(id), &target))
                }
            })
            .collect::<Result<_>>()?;
        let builtin_imports: Vec<codegen::Import<'_>> = builtin_uses[id]
            .iter()
            .zip(&builtin_requires)
            .map(|(name, require)| codegen::Import {
                name,
                require,
                facade: false,
                replica: false,
            })
            .collect();
        // A class that replicates needs the replication runtime; every other
        // class must not pay for it, so the require is computed only here.
        let replication_require = if replicated
            .for_class(
                &class
                    .header
                    .schema
                    .class_name
                    .clone()
                    .unwrap_or_else(|| class.header.schema.name.clone()),
            )
            .is_some()
        {
            let target = out.join("shared/Mint/Replication.luau");
            Some(if let Some(rojo) = &rojo {
                rojo.module_require(
                    &output_path(id),
                    &target,
                    &class.header.schema.side,
                    &crate::config::Side::Shared,
                    config.client_wait_for_child,
                )?
            } else {
                lune_require(&output_path(id), &target)
            })
        } else {
            None
        };
        let binding_require = if class.header.schema.annotations.iter().any(|a| a == "bind") {
            let target = out.join("shared/Mint/Binding.luau");
            Some(if let Some(rojo) = &rojo {
                rojo.module_require(
                    &output_path(id),
                    &target,
                    &class.header.schema.side,
                    &crate::config::Side::Shared,
                    config.client_wait_for_child,
                )?
            } else {
                lune_require(&output_path(id), &target)
            })
        } else {
            None
        };
        let object_require = if uses_runtime[id] {
            let object_path = out.join("shared/Mint/Object.luau");
            Some(if let Some(rojo) = &rojo {
                rojo.module_require(
                    &output_path(id),
                    &object_path,
                    &class.header.schema.side,
                    &crate::config::Side::Shared,
                    config.client_wait_for_child,
                )?
            } else {
                lune_require(&output_path(id), &object_path)
            })
        } else {
            None
        };
        let pool_require = if class.header.pooled {
            let pool_path = out.join("shared/Mint/Pool.luau");
            Some(if let Some(rojo) = &rojo {
                rojo.module_require(
                    &output_path(id),
                    &pool_path,
                    &class.header.schema.side,
                    &crate::config::Side::Shared,
                    config.client_wait_for_child,
                )?
            } else {
                lune_require(&output_path(id), &pool_path)
            })
        } else {
            None
        };
        let maid_require = if uses_maid[id] {
            let maid_path = out.join("shared/Mint/Maid.luau");
            Some(if let Some(rojo) = &rojo {
                rojo.module_require(
                    &output_path(id),
                    &maid_path,
                    &class.header.schema.side,
                    &crate::config::Side::Shared,
                    config.client_wait_for_child,
                )?
            } else {
                lune_require(&output_path(id), &maid_path)
            })
        } else {
            None
        };
        let signal_require = if uses_signal[id] {
            let signal_path = out.join("shared/Mint/Signal.luau");
            Some(if let Some(rojo) = &rojo {
                rojo.module_require(
                    &output_path(id),
                    &signal_path,
                    &class.header.schema.side,
                    &crate::config::Side::Shared,
                    config.client_wait_for_child,
                )?
            } else {
                lune_require(&output_path(id), &signal_path)
            })
        } else {
            None
        };
        let scheduler_require = if uses_scheduler[id] {
            let scheduler_path = out.join("shared/Mint/Scheduler.luau");
            Some(if let Some(rojo) = &rojo {
                rojo.module_require(
                    &output_path(id),
                    &scheduler_path,
                    &class.header.schema.side,
                    &crate::config::Side::Shared,
                    config.client_wait_for_child,
                )?
            } else {
                lune_require(&output_path(id), &scheduler_path)
            })
        } else {
            None
        };
        let schedule_require = if uses_scheduler[id] || uses_phase[id] {
            let schedule_path = out.join("shared/Mint/MintSchedule.luau");
            Some(if let Some(rojo) = &rojo {
                rojo.module_require(
                    &output_path(id),
                    &schedule_path,
                    &class.header.schema.side,
                    &crate::config::Side::Shared,
                    config.client_wait_for_child,
                )?
            } else {
                lune_require(&output_path(id), &schedule_path)
            })
        } else {
            None
        };
        let mint_require = if uses_mint[id] {
            let mint_path = out.join("shared/Mint/Mint.luau");
            Some(if let Some(rojo) = &rojo {
                rojo.module_require(
                    &output_path(id),
                    &mint_path,
                    &class.header.schema.side,
                    &crate::config::Side::Shared,
                    config.client_wait_for_child,
                )?
            } else {
                lune_require(&output_path(id), &mint_path)
            })
        } else {
            None
        };
        let enums: Vec<(String, Vec<String>)> = parsed
            .iter()
            .enumerate()
            .filter(|(_, candidate)| {
                class.header.schema.side.sees(&candidate.header.schema.side)
                    && candidate.header.kind == crate::parser::FileKind::Enum
            })
            .map(|(other, _)| {
                crate::data_file::parse(&inputs[other].0, &inputs[other].1).map(|data| {
                    (
                        data.name,
                        data.members.into_iter().map(|member| member.name).collect(),
                    )
                })
            })
            .collect::<Result<_>>()?;
        let tag_classes: Vec<(&str, bool)> = parsed
            .iter()
            .enumerate()
            .filter(|(_, candidate)| class.header.schema.side.sees(&candidate.header.schema.side))
            .filter_map(|(other, candidate)| {
                candidate.header.schema.class_name.as_deref().map(|name| {
                    let dynamic = candidate.header.schema.dynamic_tags
                        || parents[other]
                            .is_some_and(|parent| parsed[parent].header.schema.dynamic_tags);
                    (name, dynamic)
                })
            })
            .collect();
        let reactive_systems = import_ids
            .iter()
            .filter_map(|other| {
                let schema = &parsed[*other].header.schema;
                if !schema.is_system()
                    || opposite_module(*other, class.header.schema.side).is_some()
                {
                    return None;
                }
                let name = schema.class_name.as_deref()?;
                let reactive = schema
                    .fields
                    .iter()
                    .filter(|field| field.reactive && !field.private)
                    .collect::<Vec<_>>();
                let enum_fields = reactive
                    .iter()
                    .filter_map(|field| {
                        let ty = field.type_name.as_ref().or(field.inferred_type.as_ref())?;
                        enums
                            .iter()
                            .any(|(name, _)| name == ty.trim())
                            .then(|| (field.name.clone(), ty.clone()))
                    })
                    .collect();
                Some(codegen::ReactiveSystem {
                    name,
                    fields: reactive
                        .into_iter()
                        .map(|field| field.name.clone())
                        .collect(),
                    enum_fields,
                    replicated: replicated.for_class(name),
                })
            })
            .collect::<Vec<_>>();
        let mut narrow_types = import_ids
            .iter()
            .filter_map(|&other| {
                let candidate = &parsed[other];
                ((candidate.header.kind == crate::parser::FileKind::Interface
                    || (candidate.header.kind == crate::parser::FileKind::Class
                        && !candidate.header.schema.is_system()
                        && !candidate.header.schema.is_component()))
                    && opposite_module(other, class.header.schema.side).is_none())
                .then_some(candidate.header.schema.class_name.as_deref())
                .flatten()
            })
            .collect::<Vec<_>>();
        narrow_types.extend(interfaces.iter().map(|import| import.name));
        if !class.header.schema.is_system()
            && !class.header.schema.is_component()
            && let Some(name) = class.header.schema.class_name.as_deref()
        {
            narrow_types.push(name);
        }
        let target = output_path(id);
        let mut map_path = cache
            .join("maps")
            .join(target.strip_prefix(&out).expect("output under root"));
        map_path.set_extension("mintmap");
        let mut artifact_path = cache
            .join("artifacts")
            .join(target.strip_prefix(&out).expect("output under root"));
        artifact_path.set_extension("mintcache");
        let dependencies: Vec<_> = index
            .imports_from(id)
            .map(|dep| &parsed[dep].header.schema)
            .collect();
        let service_names: Vec<_> = index.services_from(id).collect();
        let import_key: Vec<_> = imports
            .iter()
            .map(|import| (import.name, import.require))
            .collect();
        let key = serde_json::to_string(&serde_json::json!({
            "compiler": compiler_hash, "target": format!("{target_kind:?}"), "config": config, "plugins": plugins,
            "source": source, "path": path, "dependencies": dependencies,
            "parentRequire": require, "components": component_requires, "imports": import_key, "builtins": builtin_requires, "services": service_names, "tagClasses": tag_classes, "enums": enums,
            "usedAsParent": parents.contains(&Some(id)), "pooledDescendants": pooled_descendants[id], "poolRequire": pool_require, "objectRequire": object_require, "maidRequire": maid_require, "signalRequire": signal_require, "schedulerRequire": scheduler_require, "scheduleRequire": schedule_require, "mintRequire": mint_require, "bindingRequire": binding_require,
        }))
        .expect("cache key serializes");
        let cached = if compiler_hash.is_some() {
            crate::storage::load_artifact(&root, &artifact_path, &key)?
        } else {
            None
        };
        let entry = if let Some(entry) = cached {
            reused_count += 1;
            entry
        } else {
            compiled_count += 1;
            let (output, offsets) = if class.header.kind == crate::parser::FileKind::Class {
                let (output, _compiled, offsets) = codegen::compile_project(
                    path,
                    source,
                    config.default_side,
                    parent,
                    parents.contains(&Some(id)),
                    &imports,
                    &service_names,
                    object_require
                        .as_deref()
                        .map(|object_require| codegen::Runtime {
                            object_require,
                            plugins: &plugins,
                            pool_require: pool_require.as_deref(),
                            pooled_descendants: pooled_descendants[id],
                            maid_require: maid_require.as_deref(),
                            signal_require: signal_require.as_deref(),
                            scheduler_require: scheduler_require.as_deref(),
                            schedule_require: schedule_require.as_deref(),
                            mint_require: mint_require.as_deref(),
                            strict_tags: config.tags_strict.then_some(config.tags.as_slice()),
                            tag_classes: &tag_classes,
                            enums: &enums,
                            builtins: &builtin_imports,
                            components: &components,
                            interfaces: &interfaces,
                            narrow_types: &narrow_types,
                            parent_has_interfaces,
                            resolved_schema: Some(&parsed[id].header.schema),
                            component_members: &component_members,
                            own_component_members: &own_component_members,
                            parent_component_scheduler,
                            reactive_systems: &reactive_systems,
                            read_modifier: config.use_read_modifier,
                            debug: config.mode == crate::config::Mode::Debug,
                            replication_require: replication_require.as_deref(),
                            binding_require: binding_require.as_deref(),
                            replicated: replicated.for_class(
                                &parsed[id]
                                    .header
                                    .schema
                                    .class_name
                                    .clone()
                                    .unwrap_or_else(|| parsed[id].header.schema.name.clone()),
                            ),
                        }),
                )?;
                (output, offsets)
            } else if class.header.kind == crate::parser::FileKind::Interface {
                let interface = crate::interface_file::parse(path, source)?;
                let output =
                    crate::interface_file::emit(&interface, signal_require.as_deref(), &imports)?;
                let offsets = vec![interface.span.start; output.len()];
                (output, offsets)
            } else {
                crate::data_file::emit_with_imports(
                    path,
                    source,
                    &imports,
                    &service_names,
                    &builtin_imports,
                )?
            };
            let source_rel = path
                .strip_prefix(&root)
                .expect("source under root")
                .to_string_lossy()
                .replace('\\', "/");
            let mut map = SourceMap::from_offsets(source_rel, source, &output, &offsets, class);
            if class.header.kind == crate::parser::FileKind::Struct {
                let data = crate::data_file::parse(path, source)?;
                for member in data
                    .members
                    .iter()
                    .filter(|member| member.default.is_some())
                {
                    let prefix = format!("    if {} == nil then ", member.name);
                    if let Some((line, _)) = output
                        .lines()
                        .enumerate()
                        .find(|(_, line)| line.starts_with(&prefix))
                    {
                        map.map_generated_line(
                            line + 1,
                            member.span.line,
                            format!("{}.new.{}", data.name, member.name),
                        );
                    }
                }
            }
            // A replicated class gains a generated descriptor in the prologue:
            // `Enemy.__repId = 1234; ... __mint_Rep.describe(1234, "Enemy", { "hp" }, 20);`.
            // Because the prologue is spliced in above the body, every byte of it
            // maps to line 1, so a traceback through `describe` would blame
            // `--!strict`. Point that line at the first `@replicated` field
            // instead — the line an author edits, and the one whose name is wrong
            // in the descriptor when the spec is wrong. Only for a class that
            // actually replicates; everything else is untouched.
            let class_name = class
                .header
                .schema
                .class_name
                .clone()
                .unwrap_or_else(|| class.header.schema.name.clone());
            if class.header.kind == crate::parser::FileKind::Class
                && let Some(replicated) = replicated.for_class(&class_name)
                // Only a field declared *in this file*: an inherited field's
                // line belongs to the parent's source, and the map names this
                // file. With no field of its own the descriptor stays on line 1,
                // which is the header — the next best line to blame.
                && let Some(field) = replicated.fields.iter().find(|f| f.owner == class_name)
            {
                let marker = format!("__mint_Rep.describe({}, ", replicated.id);
                if let Some((line, _)) = output
                    .lines()
                    .enumerate()
                    .find(|(_, text)| text.contains(&marker))
                {
                    map.remap_line(line + 1, field.line);
                }
            }
            let map = serde_json::to_string_pretty(&map).expect("source map serializes");
            crate::storage::Artifact {
                version: 1,
                hash: crate::storage::hash(key.as_bytes()),
                key,
                output_hash: crate::storage::hash(output.as_bytes()),
                map_hash: crate::storage::hash(map.as_bytes()),
                output,
                map,
            }
        };
        warnings.extend(codegen::narrowing_warnings(
            path,
            source,
            class,
            &narrow_types,
        ));
        warnings.extend(codegen::initialization_warnings(path, source, class));
        let artifact = serde_json::to_vec(&entry).expect("artifact serializes");
        outputs.push((target, entry.output.into_bytes()));
        maps.push((map_path, entry.map.into_bytes()));
        artifacts.push((artifact_path, artifact));
    }
    // Registry membership follows className visibility, not file names.
    for side in [
        crate::config::Side::Shared,
        crate::config::Side::Server,
        crate::config::Side::Client,
    ] {
        let registry_path = out
            .join(side.as_str())
            .join(format!("{}.luau", config.registry_name));
        let visible: Vec<_> = parsed
            .iter()
            .enumerate()
            .filter(|(_, class)| {
                class.header.schema.class_name.is_some() && side.sees(&class.header.schema.side)
            })
            .collect();
        let rojo = if target_kind == BuildTarget::Roblox && !visible.is_empty() {
            Some(crate::rojo::RojoMap::load(&root.join(&config.project))?)
        } else {
            None
        };
        let mut entries = Vec::new();
        for (id, class) in visible {
            let require = if let Some(rojo) = &rojo {
                rojo.module_require(
                    &registry_path,
                    &output_path(id),
                    &side,
                    &class.header.schema.side,
                    config.client_wait_for_child,
                )?
            } else {
                lune_require(&registry_path, &output_path(id))
            };
            entries.push(crate::registry::Entry {
                name: class.header.schema.class_name.clone().unwrap(),
                require,
            });
        }
        entries.sort_by(|a, b| a.name.cmp(&b.name));
        let contents = crate::registry::emit(config.registry, &entries);
        outputs.push((registry_path, contents.into_bytes()));
    }
    // Manual and automatic startup share the same idempotent client loader.
    // Explicit requires are needed even with a lazy registry.
    let binding_ids: Vec<_> = parsed
        .iter()
        .enumerate()
        .filter(|(_, class)| class.header.schema.annotations.iter().any(|a| a == "bind"))
        .map(|(id, _)| id)
        .collect();
    if !binding_ids.is_empty() {
        let loader = out.join("client/MintRemotes.luau");
        let rojo = if target_kind == BuildTarget::Roblox {
            Some(crate::rojo::RojoMap::load(&root.join(&config.project))?)
        } else {
            None
        };
        let require_for = |target: &Path, side: &crate::config::Side| -> Result<String> {
            if let Some(rojo) = &rojo {
                rojo.module_require(
                    &loader,
                    target,
                    &crate::config::Side::Client,
                    side,
                    config.client_wait_for_child,
                )
            } else {
                Ok(lune_require(&loader, target))
            }
        };
        let mut binding_load = String::new();
        for id in binding_ids {
            let require = require_for(&output_path(id), &crate::config::Side::Client)?;
            binding_load.push_str(&format!("    local _ = {require}\n"));
        }
        let binding = require_for(
            &out.join("shared/Mint/Binding.luau"),
            &crate::config::Side::Shared,
        )?;
        binding_load.push_str(&format!(
            "    local Binding = {binding}\n    Binding.start()\n"
        ));
        if config.mode == crate::config::Mode::Debug {
            let mint = require_for(
                &out.join("shared/Mint/Mint.luau"),
                &crate::config::Side::Shared,
            )?;
            binding_load.push_str(&format!(
                "    local Mint = {mint}\n    Mint.addLeakReporter(Binding.leakReport)\n"
            ));
        }
        if let Some((_, bytes)) = outputs.iter_mut().find(|(path, _)| *path == loader) {
            let existing = String::from_utf8(bytes.clone()).expect("generated loader utf8");
            let marker = "    return MintRemotes\nend\n\nreturn MintRemotes\n";
            assert!(existing.contains(marker), "remote loader marker");
            *bytes = existing
                .replacen(marker, &format!("{binding_load}{marker}"), 1)
                .into_bytes();
        } else {
            let source = format!(
                "--!strict\n-- [mint] generated binding loader\ntype Loader = {{ loaded: boolean, load: () -> Loader }}\nlocal MintRemotes: Loader = {{ loaded = false, load = nil :: any }}\nfunction MintRemotes.load(): Loader\n    if MintRemotes.loaded then return MintRemotes end\n    MintRemotes.loaded = true\n{binding_load}    return MintRemotes\nend\nreturn MintRemotes\n"
            );
            outputs.push((loader, source.into_bytes()));
        }
        remote_sides.1 = true;
    }
    let mut system_layer_ids = std::collections::BTreeMap::new();
    let mut system_startup = std::collections::BTreeMap::new();
    for side in [crate::config::Side::Server, crate::config::Side::Client] {
        let selected: Vec<_> = parsed
            .iter()
            .enumerate()
            .filter(|(_, class)| {
                class.header.schema.is_system() && side.sees(&class.header.schema.side)
            })
            .map(|(id, _)| id)
            .collect();
        let layers = index.dependency_layers(&selected)?;
        let names = layers
            .iter()
            .map(|layer| {
                layer
                    .iter()
                    .map(|id| {
                        let schema = &parsed[*id].header.schema;
                        schema
                            .class_name
                            .clone()
                            .unwrap_or_else(|| schema.name.clone())
                    })
                    .collect()
            })
            .collect();
        system_startup.insert(side.as_str().to_owned(), names);
        system_layer_ids.insert(side.as_str().to_owned(), layers);
    }
    if config.bootstrap || manual_lifecycle {
        // Whether any class declares a remote, i.e. whether the replication
        // facades (and the `Net` they need) exist in this build. The bootstrap
        // uses it to decide whether it may touch `Net` at all.
        let has_remotes = index.has_remotes_at_least_one();
        let project_path = root.join(&config.project);
        let shared_root =
            if !config.bootstrap && target_kind == BuildTarget::Lune && !project_path.exists() {
                None
            } else {
                crate::rojo::RojoMap::load(&project_path)?
                    .replicated_storage_child_for(&out.join("shared"))
            };
        for side in [crate::config::Side::Server, crate::config::Side::Client] {
            if !config.bootstrap
                && !parsed.iter().enumerate().any(|(id, class)| {
                    side.sees(&class.header.schema.side)
                        && (class.header.schema.is_system()
                            || (side == crate::config::Side::Server
                                && !class.header.schema.is_component()
                                && components_have_shutdown(&index, &parsed, id))
                            || (side == crate::config::Side::Server
                                && class
                                    .header
                                    .schema
                                    .ons
                                    .iter()
                                    .any(|handler| handler.target == "Shutdown")))
                })
            {
                continue;
            }
            let suffix = if side == crate::config::Side::Server {
                "server"
            } else {
                "client"
            };
            let bootstrap = out.join(side.as_str()).join(if config.bootstrap {
                format!("MintBootstrap.{suffix}.luau")
            } else {
                "MintLifecycle.luau".to_owned()
            });
            if !config.bootstrap
                && let Some((id, _)) = parsed
                    .iter()
                    .enumerate()
                    .find(|(id, _)| output_path(*id) == bootstrap)
            {
                return Err(crate::diagnostics::Diagnostic::error(
                    "MINT0101",
                    &inputs[id].0,
                    &inputs[id].1,
                    crate::diagnostics::Span::new(&inputs[id].1, 0, 0),
                    "source output collides with generated MintLifecycle module",
                    "rename this source file",
                )
                .into());
            }
            let rojo = if target_kind == BuildTarget::Roblox {
                Some(crate::rojo::RojoMap::load(&root.join(&config.project))?)
            } else {
                None
            };
            let require_for =
                |target: &Path, target_side: &crate::config::Side| -> Result<String> {
                    if let Some(rojo) = &rojo {
                        rojo.module_require(
                            &bootstrap,
                            target,
                            &side,
                            target_side,
                            config.client_wait_for_child,
                        )
                    } else {
                        Ok(lune_require(&bootstrap, target))
                    }
                };
            let mint = require_for(
                &out.join("shared/Mint/Mint.luau"),
                &crate::config::Side::Shared,
            )?;
            let registry = require_for(
                &out.join(side.as_str())
                    .join(format!("{}.luau", config.registry_name)),
                &side,
            )?;
            let mut contents = if config.bootstrap {
                String::from("--!strict\n-- [mint] generated bootstrap\n")
            } else {
                String::from(
                    "--!strict\n-- [mint] generated manual lifecycle setup\nlocal state = 0\nlocal function setup()\n",
                )
            };
            // The server never blocks on `game.Loaded`: server phase handlers
            // create the world, and a server started before any client joins
            // must not stall waiting for a load event (S07/D046).
            // The client may run before ReplicatedStorage content exists
            // (ReplicatedFirst, early StarterPlayerScripts), so it waits for the
            // mapped shared root first. The wait is generated inline, not through
            // the runtime, because the runtime itself lives under that root. It is
            // bounded: a missing root warns and then fails loudly on the first
            // require instead of suspending the bootstrap forever.
            if side == crate::config::Side::Client
                && let Some(root_name) = shared_root.clone()
            {
                let root = serde_json::to_string(&root_name).unwrap();
                contents.push_str(&format!(
                    "local __mint_replicated = game:GetService(\"ReplicatedStorage\")\n\
                     if not __mint_replicated:FindFirstChild({root}) then\n\
                     \x20   warn(\"Mint bootstrap: waiting up to {wait}s for ReplicatedStorage.\" .. {root})\n\
                     \x20   if not __mint_replicated:WaitForChild({root}, {wait}) then warn(\"Mint bootstrap: ReplicatedStorage.\" .. {root} .. \" missing after {wait}s; client modules will fail to load\") end\n\
                     end\n",
                    wait = CLIENT_WAIT_SECONDS,
                ));
            }
            contents.push_str(&format!("local Mint = {mint}\n"));
            if !replicated.is_empty() {
                let replication = require_for(
                    &out.join("shared/Mint/Replication.luau"),
                    &crate::config::Side::Shared,
                )?;
                contents.push_str(&format!("local Replication = {replication}\n"));
                if config.mode == crate::config::Mode::Debug {
                    contents.push_str("Replication.setDebug(true)\n");
                }
            }
            // Net's debug flag gates everything a developer needs in Studio and
            // nothing a player should pay for: client-side validation that raises
            // at the call site (so the traceback names the .mint line), the
            // `[mint net]` handler-error warning with its traceback, and the
            // violation warn. It defaults to false, and until this line existed
            // nothing in generated code ever turned it on -- so a debug build
            // behaved exactly like release no matter what `mode` said (BUG I, J).
            // It must be set before the remotes load, so the very first call is
            // already covered.
            // Only when `Net` is actually in the build. It joins the runtime
            // closure when a facade needs it, and a project with no remotes must
            // not pay for it -- so requiring it here unconditionally would write a
            // require for a file that was never emitted, and the project would
            // fail at start-up. `has_remotes` is the same condition that put it in
            // the closure.
            if config.mode == crate::config::Mode::Debug && has_remotes {
                let net = require_for(
                    &out.join("shared/Mint/Net.luau"),
                    &crate::config::Side::Shared,
                )?;
                contents.push_str(&format!("{net}.setDebug(true)\n"));
            }
            // Remote handlers must exist before any phase runs, because a phase
            // handler may fire one immediately. `load()` is idempotent.
            let has_loader = if side == crate::config::Side::Server {
                remote_sides.0
            } else {
                remote_sides.1
            };
            if has_loader {
                let loads = out.join(side.as_str()).join("MintRemotes.luau");
                let require = require_for(&loads, &side)?;
                contents.push_str(&format!(
                    "local MintRemotes = {require}\nMintRemotes.load()\n"
                ));
            }
            contents.push_str(&format!("local _ = {registry}\n"));
            let system_ids: Vec<usize> = parsed
                .iter()
                .enumerate()
                .filter(|(_, class)| {
                    class.header.schema.is_system() && side.sees(&class.header.schema.side)
                })
                .map(|(id, _)| id)
                .collect();
            let system_layers = &system_layer_ids[side.as_str()];
            let shutdown_ids: Vec<usize> = parsed
                .iter()
                .enumerate()
                .filter(|(id, class)| {
                    side.sees(&class.header.schema.side)
                        && !class.header.schema.is_component()
                        && (class.header.schema.is_system()
                            || (side == crate::config::Side::Server
                                && components_have_shutdown(&index, &parsed, *id))
                            || (side == crate::config::Side::Server
                                && class
                                    .header
                                    .schema
                                    .ons
                                    .iter()
                                    .any(|handler| handler.target == "Shutdown")))
                })
                .map(|(id, _)| id)
                .collect();
            let shutdown_layers = index.dependency_layers(&shutdown_ids)?;
            for (id, class) in parsed
                .iter()
                .enumerate()
                .filter(|(_, class)| side.sees(&class.header.schema.side))
            {
                let require = require_for(&output_path(id), &class.header.schema.side)?;
                if class.header.schema.is_system() {
                    contents.push_str(&format!("local __mint_system_{id} = ({require} :: any)\n"));
                } else {
                    contents.push_str(&format!("local _ = {require}\n"));
                }
            }
            if !system_ids.is_empty() || !shutdown_ids.is_empty() {
                if uses_phase.iter().any(|used| *used) || uses_scheduler.iter().any(|used| *used) {
                    let schedule = require_for(
                        &out.join("shared/Mint/MintSchedule.luau"),
                        &crate::config::Side::Shared,
                    )?;
                    contents.push_str(&format!("local __mint_schedule = {schedule}\nMint.configure(__mint_schedule :: any)\n"));
                }
                if system_ids.iter().any(|id| uses_scheduler[*id]) {
                    let scheduler = require_for(
                        &out.join("shared/Mint/Scheduler.luau"),
                        &crate::config::Side::Shared,
                    )?;
                    contents.push_str(&format!("local __mint_scheduler = {scheduler}\n__mint_scheduler.configure(__mint_schedule :: any)\n"));
                }
                for id in &system_ids {
                    let schema = &parsed[*id].header.schema;
                    let identity =
                        serde_json::to_string(schema.class_name.as_deref().unwrap_or(&schema.name))
                            .unwrap();
                    for phase in ["PreStartup", "PostStartup"] {
                        contents.push_str(&format!("if __mint_system_{id}.__mint_phase_{phase} then Mint.registerPhase(\"{phase}\", {identity}, __mint_system_{id}.__mint_phase_{phase}) end\n"));
                    }
                    if uses_scheduler[*id] {
                        contents.push_str(&format!("for _, entry in __mint_system_{id}.__mint_static_handlers do __mint_scheduler.registerStatic(entry.event, 0, entry.run, {}, {identity}) end\n", config.mode == crate::config::Mode::Debug));
                    }
                }
                let needs_shutdown = (side == crate::config::Side::Server
                    && !shutdown_ids.is_empty())
                    || (side == crate::config::Side::Client
                        && system_ids
                            .iter()
                            .any(|id| parsed[*id].header.schema.uses_maid));
                for (phase, local_name) in [
                    ("Startup", "__mint_startup_layers"),
                    ("Shutdown", "__mint_shutdown_layers"),
                ] {
                    if (phase == "Startup" && system_ids.is_empty())
                        || (phase == "Shutdown" && !needs_shutdown)
                    {
                        continue;
                    }
                    contents.push_str(&format!("local {local_name} = {{\n"));
                    let layers = if phase == "Startup" {
                        system_layers
                    } else {
                        &shutdown_layers
                    };
                    for layer in layers {
                        contents.push_str("    { ");
                        for id in layer {
                            let schema = &parsed[*id].header.schema;
                            let identity = serde_json::to_string(
                                schema.class_name.as_deref().unwrap_or(&schema.name),
                            )
                            .unwrap();
                            let callback = if schema.is_system() {
                                format!("__mint_system_{id}.__mint_phase_{phase}")
                            } else {
                                format!("Mint.shutdownHandler({identity})")
                            };
                            contents.push_str(&format!(
                                "{{ name = {identity}, run = {callback} or function() end }}, "
                            ));
                        }
                        contents.push_str("},\n");
                    }
                    contents.push_str("}\n");
                }
                if side == crate::config::Side::Server && !shutdown_ids.is_empty() {
                    contents.push_str(&format!("game:BindToClose(function() Mint.runSystemShutdown(__mint_shutdown_layers, {}) end)\n", config.shutdown_timeout));
                } else if side == crate::config::Side::Client
                    && system_ids
                        .iter()
                        .any(|id| parsed[*id].header.schema.uses_maid)
                {
                    contents.push_str(&format!("script.Destroying:Connect(function() Mint.runSystemShutdown(__mint_shutdown_layers, {}) end)\n", config.shutdown_timeout));
                }
            }
            // Debug builds trace every phase/handler so a Studio startup stall
            // is visible in Output without a debugger (S07). Release stays quiet.
            if config.mode == crate::config::Mode::Debug {
                contents.push_str("Mint.setStartupTrace(true)\n");
            }
            // Replication starts after the phases, so a client's `onEach` and
            // `Added` connections made in a Startup handler are in place before
            // the first snapshot chunk arrives (3.7.1).
            let mut replication_start = None;
            if !replicated.is_empty() && config.bootstrap {
                // Every replicated class's client facade, loaded *before* the runtime
                // starts. The facade is what calls `describe`, and `describe` is what
                // makes a class key resolvable -- so a client that only required the
                // facades its own `.mint` files happen to reference could not resolve
                // the key of a class none of them reference, and the first Create for
                // it dropped the rest of the batch (D088). Eager loading here makes
                // the client's set of known keys the *project's* set, generated from
                // the IR, instead of a property of which files import which.
                //
                // Server-side builds skip this: the server describes its classes in
                // the compiled class body, and the facade is a client view.
                if side == crate::config::Side::Client {
                    for class in &replicated.replicated_classes {
                        if class.fields.is_empty() {
                            continue;
                        }
                        let name = class.qualified_name.clone();
                        let relative = Path::new(&class.file);
                        let below = relative
                            .strip_prefix(&src)
                            .ok()
                            .and_then(|path| path.parent())
                            .map(|parent| parent.to_string_lossy().replace('\\', "/"))
                            .unwrap_or_default();
                        let below = below.trim_matches('/').to_owned();
                        let facade = if below.is_empty() {
                            out.join("shared").join(format!("{name}Replica.luau"))
                        } else {
                            out.join("shared")
                                .join(&below)
                                .join(format!("{name}Replica.luau"))
                        };
                        let require = require_for(&facade, &crate::config::Side::Shared)?;
                        contents.push_str(&format!("local _ = {require}\n"));
                    }
                }
                // Snapshot chunks use the project-wide budget; class-level
                // chunk options are retained in IR but currently warned/ignored.
                let report = if config.mode == crate::config::Mode::Debug
                    && config.replication_report > 0.0
                {
                    format!(", report = {}", config.replication_report)
                } else {
                    String::new()
                };
                replication_start = Some(format!(
                    "Replication.start({{ folder = \"{folder}\", chunk = {chunk}, \
                     rate = {rate}, maxBatchValues = {max_values}, audit = {audit}{report} }})\n",
                    folder = remote_config.folder,
                    chunk = config.replication_snapshot_chunk,
                    rate = config.replication_rate,
                    max_values = config.replication_max_batch_values,
                    audit = config.replication_audit,
                ));
            }
            if config.bootstrap {
                contents.push_str(&format!(
                    "Mint.runPhases({}{})\n",
                    config.startup_warn_seconds,
                    if system_ids.is_empty() {
                        ""
                    } else {
                        ", __mint_startup_layers"
                    }
                ));
                if let Some(start) = replication_start {
                    contents.push_str(&start);
                }
            } else {
                if !system_ids.is_empty() {
                    contents.push_str("Mint.setSystemLayers(__mint_startup_layers)\n");
                }
                contents.push_str("end\nlocal function load()\nif state == 2 then return end\nif state ~= 0 then error(\"Mint lifecycle setup already running or failed; do not retry\", 2) end\nstate = 1\nlocal ok, message = (pcall :: any)(setup)\nif not ok then state = -1; error(message, 0) end\nstate = 2\nend\nreturn { load = load }\n");
            }

            outputs.push((bootstrap, contents.into_bytes()));
        }
        // One build-identity module, generated from the same `config.mode` the
        // bootstrap used. Studio has no other way to answer "which build am I
        // running": `out/` carries no stamp, the Rojo project does not name a mode,
        // and a probe that derives the answer from a runtime flag only proves the
        // flag's value, not that the files on disk are the ones it built (D089).
        //
        // A stale `out/` and a mixed debug/release build are the two ways a session
        // prints `build=release debug=true`; both are visible against this module
        // because it is regenerated on every build *and* depends on nothing else.
        let stamp_path = out.join("shared").join("MintBuildInfo.luau");
        let stamp = format!(
            "--!strict\n\
             -- Generated by Mint on every build; do not edit.\n\
             -- Which build these files are. The probe prints it so a stale `out/` or a\n\
             -- mixed debug/release pair is visible instead of inferred.\n\
             return {{\n\
             \x20   mode = \"{mode}\",\n\
             \x20   debug = {debug},\n\
             \x20   mintVersion = \"{version}\",\n\
             \x20   startupWarnSeconds = {warn},\n\
             }}\n",
            mode = if config.mode == crate::config::Mode::Debug {
                "debug"
            } else {
                "release"
            },
            debug = config.mode == crate::config::Mode::Debug,
            version = env!("CARGO_PKG_VERSION"),
            warn = config.startup_warn_seconds,
        );
        outputs.push((stamp_path, stamp.into_bytes()));
    }
    // A client cannot require a `@server` class module, so the replica API lives
    // in its own shared file, exactly as `<Class>Remotes.luau` does. This is what
    // makes `Enemy.onEach(...)` resolve in client code (D077).
    if !replicated.replicated_classes.is_empty() {
        let shared = crate::rojo::RojoMap::load(&root.join(&config.project))?
            .replicated_storage_child_for(&out.join("shared"))
            .unwrap_or_else(|| "Shared".into());
        for class in &replicated.replicated_classes {
            if class.fields.is_empty() {
                continue;
            }
            // `<Folder>/<Class>Replica.luau`, mirroring the source layout the same
            // way `facade_output_path` does for remotes.
            let relative = Path::new(&class.file);
            let below = relative
                .strip_prefix(&src)
                .ok()
                .and_then(|path| path.parent())
                .map(|parent| parent.to_string_lossy().replace('\\', "/"))
                .unwrap_or_default();
            let below = below.trim_matches('/').to_owned();
            // `qualified_name` is already the bare class name: `collect` builds
            // it with `qualified()`, which is `class_name` or the file stem.
            let name = class.qualified_name.clone();
            let target = if below.is_empty() {
                out.join("shared").join(format!("{name}Replica.luau"))
            } else {
                out.join("shared")
                    .join(&below)
                    .join(format!("{name}Replica.luau"))
            };
            let contents = if class.singleton {
                let source_class = parsed
                    .iter()
                    .find(|candidate| {
                        candidate
                            .header
                            .schema
                            .class_name
                            .as_deref()
                            .unwrap_or(&candidate.header.schema.name)
                            == name
                            && candidate.header.schema.is_system()
                    })
                    .expect("singleton source class");
                let enums = parsed
                    .iter()
                    .enumerate()
                    .filter(|(_, candidate)| candidate.header.kind == crate::parser::FileKind::Enum)
                    .map(|(i, _)| {
                        crate::data_file::parse(&inputs[i].0, &inputs[i].1).map(|data| {
                            (
                                data.name,
                                data.members.into_iter().map(|member| member.name).collect(),
                            )
                        })
                    })
                    .collect::<Result<Vec<_>>>()?;
                let defaults = source_class
                    .fields
                    .iter()
                    .filter_map(|field| {
                        let value = field.initializer.as_ref()?;
                        (class
                            .fields
                            .iter()
                            .any(|replicated| replicated.name == field.name)
                            && crate::codegen::constant_initializer(value, &enums))
                        .then(|| (field.name.clone(), value.clone()))
                    })
                    .collect::<Vec<_>>();
                crate::replication::render_singleton_facade(
                    &name,
                    class,
                    &shared,
                    &defaults,
                    config.mode == crate::config::Mode::Debug,
                )
            } else {
                crate::replication::render_replica_facade(&name, class, &shared)
            };
            outputs.push((target, contents.into_bytes()));
        }
    }
    // A Linux checkout can contain output paths Windows cannot represent. Reject
    // case-only collisions before persistence instead of silently overwriting.
    let mut folded_outputs = std::collections::BTreeMap::<String, &Path>::new();
    for (path, _) in &outputs {
        let relative = path.strip_prefix(&out).expect("output under root");
        let folded = crate::paths::display_path(relative).to_lowercase();
        if let Some(previous) = folded_outputs.insert(folded, relative)
            && previous != relative
        {
            return Err(io_error(
                path,
                format!(
                    "output path conflicts by case with '{}'",
                    crate::paths::display_path(previous)
                ),
            ));
        }
    }
    let output_paths = outputs.iter().map(|(path, _)| path.clone()).collect();
    let mut files = outputs;
    files.extend(maps);
    files.extend(artifacts);
    let written = crate::storage::persist(&root, &out, &cache, &files, &system_startup)?;
    Ok(BuildReport {
        files: output_paths,
        warnings,
        compiled: compiled_count,
        reused: reused_count,
        written,
        system_startup,
    })
}
