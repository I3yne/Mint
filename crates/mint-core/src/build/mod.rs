//! Project build pipeline, split into stages (Round 5 M1).
//!
//! `build_report_with_mode` is a short orchestration sequence: each stage is a
//! function that takes `&mut BuildContext`, reads what it needs, writes its
//! outputs into the context, and returns diagnostics on error. The stage order
//! and the data dependencies are documented in docs/PROGRESS.md
//! ("Stage-continue table", M0.3).
//!
//! Stage order:
//! 1. `validate::paths` — canonical paths, overlap and symlink checks.
//! 2. `discover::run` — find + read sources, parse and index the project.
//! 3. `remote_ir::run` — `@remote` IR, facades, loaders.
//! 4. `replication_ir::collect` — `@replicated` IR.
//! 5. `validate::replicated_writes` — external writes to replicated fields.
//! 6. `replication_ir::commit` — annotate schemas, write the IR file.
//! 7. `validate::project` — tags, parents, component init.
//! 8. `emit_classes::run` — schedule, runtime assets, per-class emission.
//! 9. `emit_project::run` — registry, binding loader, bootstrap, facades.
//! 10. `persist::run` — write everything to disk.
use crate::invariant::Invariant;
mod discover;
mod emit_classes;
mod emit_project;
mod persist;
mod remote_ir;
mod replication_ir;
mod validate;

use crate::{
    config::Config,
    diagnostics::{Diagnostic, Diagnostics, Result, Span},
};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

pub(crate) fn io_error(path: &Path, error: impl std::fmt::Display) -> Diagnostics {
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

fn lune_require(from: &Path, to: &Path) -> String {
    let from_dir = from.parent().invariant("output parent");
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
    format!(
        "require({})",
        serde_json::to_string(&path).invariant("a string always serializes to JSON")
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuildTarget {
    Roblox,
    Lune,
}
#[derive(Debug)]
pub struct BuildReport {
    pub files: Vec<PathBuf>,
    pub warnings: Vec<Diagnostic>,
    pub compiled: usize,
    pub reused: usize,
    pub written: usize,
    pub system_startup: BTreeMap<String, Vec<Vec<String>>>,
}

/// Read one `.mint` source the way the build does: normalised line endings,
/// and `MINT0003` (not an I/O error) when the file is not UTF-8.
pub fn read_source(path: &Path) -> Result<String> {
    discover::read_source(path)
}

pub fn build(root: &Path) -> Result<Vec<PathBuf>> {
    build_target(root, BuildTarget::Roblox)
}

pub fn build_target(root: &Path, target_kind: BuildTarget) -> Result<Vec<PathBuf>> {
    build_report(root, target_kind).map(|report| report.files)
}

pub fn build_report(root: &Path, target_kind: BuildTarget) -> Result<BuildReport> {
    build_report_with_mode(root, target_kind, None)
}

/// Orchestration only: load config, then call each stage in order. All the
/// work lives in the stage modules; this function contains no logic of its
/// own beyond sequencing and the Lune/lazy-registry warning.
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
    let mut ctx = BuildContext::new(root, config, plugins, target_kind, config_diagnostics.0)?;
    if target_kind == BuildTarget::Lune && ctx.config.registry == crate::config::Registry::Lazy {
        ctx.warnings.push(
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
    run_stages(&mut ctx).map_err(Diagnostics::normalized)?;
    Ok(ctx.report())
}

/// The stage sequence. Every independent error is collected before the build
/// stops (Round 5 M3); which stages continue after which is the
/// "Stage-continue table" in docs/PROGRESS.md:
///
/// * `discover` reports every unreadable file, every file that fails on its
///   own, and every class that fails a cross-file check. Nothing after it runs
///   if it reports an error, because everything after it reads the index.
/// * The three IR/validation groups are independent given a complete index, so
///   all three run and their errors are reported together.
/// * `emit_classes` compiles every class and reports all of their errors.
/// * `emit_project` and `persist` run only when there is no error at all, so
///   nothing is written on a failed build.
fn run_stages(ctx: &mut BuildContext) -> Result<()> {
    validate::paths(ctx)?;
    discover::run(ctx)?;
    let mut errors = Diagnostics::default();
    if let Err(found) = remote_ir::run(ctx) {
        errors.extend(found);
    }
    // Three calls, in this order: the external-write scan needs the collected
    // IR, and the IR file is written only when the scan is clean.
    let replication = replication_ir::collect(ctx)
        .and_then(|()| validate::replicated_writes(ctx))
        .and_then(|()| replication_ir::commit(ctx));
    if let Err(found) = replication {
        errors.extend(found);
    }
    if let Err(found) = validate::project(ctx) {
        errors.extend(found);
    }
    if !errors.0.is_empty() {
        // Code generation will not run, and it is the stage that reports Luau
        // syntax errors in bodies. They do not depend on anything above.
        for ((path, source), class) in ctx.inputs.iter().zip(&ctx.parsed) {
            errors.0.extend(crate::project_loader::body_syntax_errors(
                path, source, class,
            ));
        }
        errors.extend(apply_lint_levels(ctx));
        return Err(errors);
    }
    if let Err(mut found) = emit_classes::run(ctx) {
        // Code generation stops at the first failing function of a class; the
        // syntax errors in its other functions are independent of that one.
        for ((path, source), class) in ctx.inputs.iter().zip(&ctx.parsed) {
            found.0.extend(crate::project_loader::body_syntax_errors(
                path, source, class,
            ));
        }
        found.extend(apply_lint_levels(ctx));
        return Err(found);
    }
    // Every lint has been collected by now, and nothing has been written:
    // a lint at `deny` or `forbid` stops the build like any other error.
    let denied = apply_lint_levels(ctx);
    if !denied.0.is_empty() {
        return Err(denied);
    }
    emit_project::run(ctx)?;
    persist::run(ctx)?;
    Ok(())
}

/// Apply the project's lint levels (`crate::lints`) to the warnings collected
/// so far: drop the allowed ones, keep the warnings, and return the lints at
/// `deny` or `forbid` (and mistakes in inline `mint:allow` comments) as errors.
fn apply_lint_levels(ctx: &mut BuildContext) -> Diagnostics {
    let warnings = std::mem::take(&mut ctx.warnings);
    let (kept, errors) = crate::lints::apply(&ctx.config.lints, &ctx.inputs, &ctx.parsed, warnings);
    ctx.warnings = kept;
    errors
}

/// Everything a stage reads or writes. Fields are grouped by the stage that
/// produces them; each stage's doc comment states which fields it reads and
/// which it writes.
pub(crate) struct BuildContext {
    // Orchestration inputs (set by `BuildContext::new`).
    pub root: PathBuf,
    pub src: PathBuf,
    pub out: PathBuf,
    pub cache: PathBuf,
    pub config: Config,
    pub plugins: crate::plugins::PluginSet,
    pub target_kind: BuildTarget,
    pub compiler_hash: Option<String>,
    // `discover` outputs.
    pub inputs: Vec<(PathBuf, String)>,
    pub index: crate::project::ProjectIndex,
    pub parsed: Vec<crate::skeleton::ParsedClass>,
    // `remote_ir` outputs.
    pub data_shapes: Vec<crate::remote::DataShape>,
    pub remotes: crate::remote::RemoteManifest,
    pub remote_sides: (bool, bool),
    // `replication_ir` outputs.
    pub replicated: crate::replication::ReplicationManifest,
    // `validate::project` outputs.
    pub parents: Vec<Option<usize>>,
    // `emit_classes` outputs.
    pub outputs: Vec<(PathBuf, Vec<u8>)>,
    pub maps: Vec<(PathBuf, Vec<u8>)>,
    pub artifacts: Vec<(PathBuf, Vec<u8>)>,
    pub warnings: Vec<Diagnostic>,
    pub compiled_count: usize,
    pub reused_count: usize,
    pub uses_runtime: Vec<bool>,
    pub uses_maid: Vec<bool>,
    pub uses_scheduler: Vec<bool>,
    pub uses_phase: Vec<bool>,
    pub uses_mint: Vec<bool>,
    pub uses_signal: Vec<bool>,
    pub manual_lifecycle: bool,
    // `emit_project` outputs.
    pub system_layer_ids: BTreeMap<String, Vec<Vec<usize>>>,
    pub system_startup: BTreeMap<String, Vec<Vec<String>>>,
    pub output_paths: Vec<PathBuf>,
    // `persist` outputs.
    pub written: usize,
}

impl BuildContext {
    pub(crate) fn new(
        root: &Path,
        config: Config,
        plugins: crate::plugins::PluginSet,
        target_kind: BuildTarget,
        warnings: Vec<Diagnostic>,
    ) -> Result<Self> {
        // `paths::canonical`, not `fs::canonicalize`: on Windows the latter returns a
        // `\\?\` verbatim path, and `src`/`out`/`cache` below all derive from this one,
        // so the prefix would reach every diagnostic, source map, IR and schema path.
        let root = crate::paths::canonical(root).map_err(|e| io_error(root, e))?;
        let src = root.join(&config.src);
        let out = root.join(&config.out);
        let cache = root.join(&config.cache);
        let compiler_hash = std::env::current_exe()
            .ok()
            .and_then(|path| std::fs::read(path).ok())
            .map(|bytes| crate::storage::hash(&bytes));
        Ok(Self {
            root,
            src,
            out,
            cache,
            config,
            plugins,
            target_kind,
            compiler_hash,
            inputs: Vec::new(),
            index: crate::project::ProjectIndex::default(),
            parsed: Vec::new(),
            data_shapes: Vec::new(),
            remotes: crate::remote::RemoteManifest::empty(),
            remote_sides: (false, false),
            replicated: crate::replication::ReplicationManifest::empty(),
            parents: Vec::new(),
            outputs: Vec::new(),
            maps: Vec::new(),
            artifacts: Vec::new(),
            warnings,
            compiled_count: 0,
            reused_count: 0,
            uses_runtime: Vec::new(),
            uses_maid: Vec::new(),
            uses_scheduler: Vec::new(),
            uses_phase: Vec::new(),
            uses_mint: Vec::new(),
            uses_signal: Vec::new(),
            manual_lifecycle: false,
            system_layer_ids: BTreeMap::new(),
            system_startup: BTreeMap::new(),
            output_paths: Vec::new(),
            written: 0,
        })
    }

    pub(crate) fn report(self) -> BuildReport {
        BuildReport {
            files: self.output_paths,
            warnings: self.warnings,
            compiled: self.compiled_count,
            reused: self.reused_count,
            written: self.written,
            system_startup: self.system_startup,
        }
    }

    /// Where a class's compiled module lands in `out`.
    pub(crate) fn output_path(&self, id: usize) -> PathBuf {
        let rel = self.inputs[id]
            .0
            .strip_prefix(&self.src)
            .invariant("source under project src");
        let mut target = self
            .out
            .join(self.parsed[id].header.schema.side.as_str())
            .join(rel);
        target.set_extension("luau");
        target
    }

    /// Where a class's remotes facade lives in `out`. Mirrors the class's
    /// folder below `src`, exactly as the backend places it.
    pub(crate) fn facade_output_path(&self, schema: &crate::schema::ClassSchema) -> PathBuf {
        let class = schema
            .class_name
            .clone()
            .unwrap_or_else(|| schema.name.clone());
        let relative = Path::new(&schema.file);
        let below = relative
            .strip_prefix(&self.src)
            .ok()
            .and_then(|path| path.parent())
            .map(|parent| parent.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default();
        let below = below.trim_matches('/');
        if below.is_empty() {
            self.out.join("shared").join(format!("{class}Remotes.luau"))
        } else {
            self.out
                .join("shared")
                .join(below)
                .join(format!("{class}Remotes.luau"))
        }
    }

    /// `<Folder>/<Class>Replica.luau`, mirroring the source layout the way
    /// `facade_output_path` does for remotes.
    pub(crate) fn replica_facade_output_path(
        &self,
        schema: &crate::schema::ClassSchema,
    ) -> PathBuf {
        let class = schema
            .class_name
            .clone()
            .unwrap_or_else(|| schema.name.clone());
        let below = Path::new(&schema.file)
            .strip_prefix(&self.src)
            .ok()
            .and_then(|path| path.parent())
            .map(|parent| parent.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default();
        let below = below.trim_matches('/');
        if below.is_empty() {
            self.out.join("shared").join(format!("{class}Replica.luau"))
        } else {
            self.out
                .join("shared")
                .join(below)
                .join(format!("{class}Replica.luau"))
        }
    }

    /// A class on the opposite side is reachable only through a generated module:
    /// `<Class>Remotes.luau` if it owns remotes, else `<Class>Replica.luau` if it
    /// replicates. `None` means the class module itself is the right target.
    pub(crate) fn opposite_module(
        &self,
        other: usize,
        caller: crate::config::Side,
    ) -> Option<PathBuf> {
        if caller.sees(&self.parsed[other].header.schema.side) {
            return None;
        }
        if self.index.has_remotes(other) {
            return Some(self.facade_output_path(&self.parsed[other].header.schema));
        }
        let qualified = self.parsed[other]
            .header
            .schema
            .class_name
            .clone()
            .unwrap_or_else(|| self.parsed[other].header.schema.name.clone());
        self.replicated
            .for_class(&qualified)
            .map(|_| self.replica_facade_output_path(&self.parsed[other].header.schema))
    }

    /// Whether a cross-side import of `other` lands on `<Class>Replica.luau`, which
    /// is what decides if the emitted module needs a `type X = X.XReplica` alias.
    /// A remotes facade exports stubs and gets no alias; a replica facade needs one
    /// or `Enemy?` is an unknown type in client code.
    ///
    /// This must agree with `opposite_module`: a class visible to the caller is
    /// imported directly, so it keeps its own class type and must NOT be aliased to
    /// a replica (a server importing its own replicated class is the common case).
    pub(crate) fn replica_facade_target(&self, other: usize, caller: crate::config::Side) -> bool {
        if caller.sees(&self.parsed[other].header.schema.side) {
            return false;
        }
        if self.index.has_remotes(other) {
            return false;
        }
        let qualified = self.parsed[other]
            .header
            .schema
            .class_name
            .clone()
            .unwrap_or_else(|| self.parsed[other].header.schema.name.clone());
        self.replicated.for_class(&qualified).is_some()
    }
}

/// One require resolver for a whole emission site (Round 5 M1.2). Replaces the
/// repeated `if let Some(rojo) = &rojo { ... } else { lune_require(...) }`
/// blocks: the Rojo map is loaded once per site (when the target is Roblox and
/// the site needs requires), and every require goes through `require`.
pub(crate) struct RequireResolver {
    rojo: Option<crate::rojo::RojoMap>,
    client_wait_for_child: bool,
}

impl RequireResolver {
    pub(crate) fn new(
        root: &Path,
        config: &Config,
        target_kind: BuildTarget,
        needs: bool,
    ) -> Result<Self> {
        let rojo = if target_kind == BuildTarget::Roblox && needs {
            Some(crate::rojo::RojoMap::load(&root.join(&config.project))?)
        } else {
            None
        };
        Ok(Self {
            rojo,
            client_wait_for_child: config.client_wait_for_child,
        })
    }

    pub(crate) fn require(
        &self,
        from: &Path,
        to: &Path,
        from_side: &crate::config::Side,
        to_side: &crate::config::Side,
    ) -> Result<String> {
        if let Some(rojo) = &self.rojo {
            rojo.module_require(from, to, from_side, to_side, self.client_wait_for_child)
        } else {
            Ok(lune_require(from, to))
        }
    }
}

pub(crate) fn has_composition(
    index: &crate::project::ProjectIndex,
    parents: &[Option<usize>],
    id: usize,
) -> bool {
    index.components_from(id).next().is_some()
        || parents[id].is_some_and(|parent| has_composition(index, parents, parent))
}

pub(crate) fn components_need_maid(
    index: &crate::project::ProjectIndex,
    parsed: &[crate::skeleton::ParsedClass],
    id: usize,
) -> bool {
    index.components_from(id).any(|component| {
        parsed[component].header.schema.uses_maid || components_need_maid(index, parsed, component)
    })
}

pub(crate) fn components_have_event(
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

pub(crate) fn components_have_shutdown(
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

pub(crate) fn flattened_components<'a>(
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

/// Shared fixtures for the per-stage unit tests: a throwaway project on disk
/// and helpers that run the pipeline up to (not including) a given stage.
#[cfg(test)]
pub(crate) mod test_support {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    pub(crate) const CONFIG: &str = "src = src\nout = out\nproject = default.project.json\ncache = .mint\nplugins = replication\n";
    const PROJECT: &str = r#"{
  "name": "StageTest",
  "tree": {
    "$className": "DataModel",
    "ReplicatedStorage": { "Shared": { "$path": "out/shared" } },
    "ServerScriptService": { "Server": { "$path": "out/server" } },
    "StarterPlayer": { "StarterPlayerScripts": { "Client": { "$path": "out/client" } } }
  }
}
"#;
    static NEXT: AtomicUsize = AtomicUsize::new(0);

    /// A temporary project that is removed when dropped.
    pub(crate) struct TempProject(pub PathBuf);

    impl Drop for TempProject {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    pub(crate) fn project(config: &str, files: &[(&str, &str)]) -> TempProject {
        let root = crate::paths::canonical(&std::env::temp_dir())
            .unwrap()
            .join(format!(
                "mint-build-stage-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(root.join("mint.config"), config).unwrap();
        std::fs::write(root.join("default.project.json"), PROJECT).unwrap();
        for (rel, text) in files {
            let path = root.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        TempProject(root)
    }

    pub(crate) fn context(project: &TempProject) -> BuildContext {
        let (config, _) = Config::load(&project.0).unwrap();
        let plugins = crate::plugins::PluginSet::load(&project.0, &config.plugins).unwrap();
        BuildContext::new(&project.0, config, plugins, BuildTarget::Roblox, Vec::new()).unwrap()
    }

    /// The stages in pipeline order, so a test can run everything before the
    /// stage it exercises.
    type Stage = fn(&mut BuildContext) -> Result<()>;
    pub(crate) const STAGES: [(&str, Stage); 9] = [
        ("discover", discover::run),
        ("remote_ir", remote_ir::run),
        ("replication_collect", replication_ir::collect),
        ("replicated_writes", validate::replicated_writes),
        ("replication_commit", replication_ir::commit),
        ("validate_project", validate::project),
        ("emit_classes", emit_classes::run),
        ("emit_project", emit_project::run),
        ("persist", persist::run),
    ];

    /// Run every stage before `stage` (path validation included).
    pub(crate) fn run_until(ctx: &mut BuildContext, stage: &str) {
        validate::paths(ctx).unwrap();
        for (name, run) in STAGES {
            if name == stage {
                return;
            }
            run(ctx).unwrap_or_else(|error| panic!("stage {name} failed: {error:?}"));
        }
        panic!("unknown stage {stage}");
    }
}
