//! A project that stays loaded: the entry point for anything that checks the
//! same project more than once (the language server, `mint build --watch`).
//!
//! A `Session` owns three things a one-shot build throws away:
//!
//! * editor buffers that stand in for files on disk (`set_overlay`);
//! * the hash of the running compiler, which a one-shot build recomputes by
//!   reading its own executable;
//! * a memo of pure per-file work (see `crate::memo`): the parse of every file
//!   whose text did not change, and the compiled output of every class whose
//!   cache key did not change. So a check after one edit parses one file and
//!   compiles that class plus the classes whose key includes it (its
//!   dependents); the cross-file passes run in full.
//!
//! `check` runs every stage and writes nothing; `build` is the batch path and
//! is exactly what `mint build` does. Both go through `run_stages`, so there
//! is one pipeline.
use super::{BuildContext, BuildReport, BuildTarget};
use crate::config::Config;
use crate::diagnostics::{Diagnostic, Diagnostics, Result, Span};
use crate::memo::{self, Cancelled};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

/// One `.mint` file as the last check saw it.
#[derive(Clone, Debug)]
pub struct Source {
    /// Absolute path of the `.mint` file.
    pub path: PathBuf,
    /// The text that was checked (the editor buffer when there was one).
    pub text: String,
    /// Absolute path of the module generated for it.
    pub output: PathBuf,
    /// The resolved schema: name, side, members and their lines.
    pub schema: crate::schema::ClassSchema,
    /// Positions in `Check::sources` of the files this one refers to
    /// (parent, imports, components).
    pub depends_on: Vec<usize>,
}

/// The result of checking a project without writing anything.
#[derive(Debug, Default)]
pub struct Check {
    /// What `mint check` reports from Mint itself: every error when the
    /// project does not compile, otherwise the warnings.
    pub diagnostics: Vec<Diagnostic>,
    /// Whether the project failed to compile. `outputs` is empty then.
    pub failed: bool,
    /// Every file a build would write under `out`, in build order.
    pub outputs: Vec<(PathBuf, Vec<u8>)>,
    /// Source maps (JSON) by the path of the generated file they describe.
    pub maps: BTreeMap<PathBuf, Vec<u8>>,
    /// The `.mint` files, when the project indexed. Empty when a file could
    /// not be read or parsed far enough to index the project.
    pub sources: Vec<Source>,
    /// `out` and `cache`, absolute.
    pub out: PathBuf,
    pub cache: PathBuf,
    /// The loaded configuration, when it could be read.
    pub config: Option<Config>,
    /// Classes compiled and classes reused from the memo or the disk cache.
    pub compiled: usize,
    pub reused: usize,
    /// Wall time per stage, in pipeline order.
    pub stages: Vec<(&'static str, Duration)>,
}

impl Check {
    /// The generated text for an output path.
    pub fn output(&self, path: &Path) -> Option<&[u8]> {
        self.outputs
            .iter()
            .find(|(found, _)| found == path)
            .map(|(_, bytes)| bytes.as_slice())
    }

    /// The source map of a generated file.
    pub fn map(&self, output: &Path) -> Option<crate::sourcemap::SourceMap> {
        serde_json::from_slice(self.maps.get(output)?).ok()
    }

    /// The position in `sources` of a `.mint` file.
    pub fn source(&self, path: &Path) -> Option<usize> {
        self.sources.iter().position(|source| source.path == path)
    }

    /// The files that refer to `path`, directly or through other files: what
    /// has to be looked at again when `path` changes.
    pub fn dependents(&self, path: &Path) -> Vec<&Path> {
        let Some(start) = self.source(path) else {
            return Vec::new();
        };
        let mut reached = vec![false; self.sources.len()];
        let mut queue = vec![start];
        reached[start] = true;
        while let Some(current) = queue.pop() {
            for (id, source) in self.sources.iter().enumerate() {
                if !reached[id] && source.depends_on.contains(&current) {
                    reached[id] = true;
                    queue.push(id);
                }
            }
        }
        reached[start] = false;
        self.sources
            .iter()
            .zip(reached)
            .filter(|(_, reached)| *reached)
            .map(|(source, _)| source.path.as_path())
            .collect()
    }
}

/// See the module documentation.
pub struct Session {
    root: PathBuf,
    target: BuildTarget,
    mode: Option<crate::config::Mode>,
    overlays: BTreeMap<PathBuf, String>,
    /// `None` until first needed; the inner `None` means the executable could
    /// not be read, which disables the disk cache exactly as in a build.
    compiler_hash: Option<Option<String>>,
    memo: memo::Shared,
    /// The configuration and plugins the memo was filled under.
    settings: Option<String>,
    /// A one-shot session does not keep compiled classes in memory.
    keep: bool,
}

impl Session {
    /// A session for the project at `root`. Nothing is read until the first
    /// `check` or `build`, and the configuration is read again on each: it is
    /// two small files, and it can change under a running server.
    pub fn new(root: &Path, target: BuildTarget, mode: Option<crate::config::Mode>) -> Self {
        Self {
            root: crate::paths::canonical(root).unwrap_or_else(|_| root.to_owned()),
            target,
            mode,
            overlays: BTreeMap::new(),
            compiler_hash: None,
            memo: memo::Shared::default(),
            settings: None,
            keep: true,
        }
    }

    fn one_shot(root: &Path, target: BuildTarget, mode: Option<crate::config::Mode>) -> Self {
        Self {
            // The build canonicalises and reports the error itself.
            root: root.to_owned(),
            keep: false,
            ..Self::new(Path::new(""), target, mode)
        }
    }

    /// The project directory (canonical when it exists).
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Use `text` instead of the file at `path` until `clear_overlay`. The
    /// text is normalised the way a file is when it is read (no BOM, `\n`
    /// line ends), so positions agree with a saved copy of the same buffer.
    pub fn set_overlay(&mut self, path: &Path, text: &str) {
        self.overlays
            .insert(path.to_owned(), crate::paths::normalise_text(text));
    }

    /// Go back to the file on disk for `path`.
    pub fn clear_overlay(&mut self, path: &Path) {
        self.overlays.remove(path);
    }

    /// The buffer standing in for `path`, if any.
    pub fn overlay(&self, path: &Path) -> Option<&str> {
        self.overlays.get(path).map(String::as_str)
    }

    /// How many parses, compiled classes and file texts the memo holds.
    pub fn memo_sizes(&self) -> (usize, usize, usize) {
        memo::lock(&self.memo).sizes()
    }

    fn compiler_hash(&mut self) -> Option<String> {
        self.compiler_hash
            .get_or_insert_with(|| {
                std::env::current_exe()
                    .ok()
                    .and_then(|path| std::fs::read(path).ok())
                    .map(|bytes| crate::storage::hash(&bytes))
            })
            .clone()
    }

    /// Load the configuration and plugins and set up a context: everything
    /// `build_report_with_mode` did before the first stage.
    fn context(&mut self, write: bool) -> Result<BuildContext> {
        let (mut config, config_diagnostics) = Config::load(&self.root)?;
        if let Some(mode) = self.mode {
            config.mode = mode;
        }
        let plugins = crate::plugins::PluginSet::load(&self.root, &config.plugins)?;
        // A parse depends on the plugins and the default side, a compiled
        // class on the whole configuration; the memo is only valid under the
        // settings it was filled with.
        let settings = serde_json::to_string(&(&config, &plugins)).ok();
        if settings != self.settings {
            memo::lock(&self.memo).clear_derived();
            self.settings = settings;
        }
        let hash = self.compiler_hash();
        let mut ctx = BuildContext::with_hash(
            &self.root,
            config,
            plugins,
            self.target,
            config_diagnostics.0,
            hash,
        )?;
        ctx.write = write;
        if !write {
            ctx.overlays = self.overlays.clone();
        }
        if self.target == BuildTarget::Lune && ctx.config.registry == crate::config::Registry::Lazy
        {
            ctx.warnings.push(
                Diagnostic::error(
                    "MINT0603",
                    self.root.join("mint.config"),
                    "",
                    Span::new("", 0, 0),
                    "Lune may not allow uncached require inside a lazy registry metamethod",
                    "use registry = eager or preload modules before accessing a lazy registry",
                )
                .warning(),
            );
        }
        Ok(ctx)
    }

    /// Build the project from the files on disk and write the result: what
    /// `mint build` does. Editor buffers are not used; a build describes what
    /// is saved.
    pub fn build(&mut self) -> Result<BuildReport> {
        let _installed = memo::install(self.memo.clone(), None, self.keep);
        let mut ctx = self.context(true)?;
        super::run_stages(&mut ctx).map_err(Diagnostics::normalized)?;
        self.forget_removed(&ctx);
        Ok(ctx.report())
    }

    /// Check the project, using the editor buffers where there are any, and
    /// write nothing. `cancel` may be set from another thread at any time; the
    /// check then stops at the next file and returns `Err(Cancelled)`, and the
    /// session stays usable.
    pub fn check(
        &mut self,
        cancel: Option<Arc<AtomicBool>>,
    ) -> std::result::Result<Check, Cancelled> {
        let installed = memo::install(self.memo.clone(), cancel, self.keep);
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.run_check()));
        drop(installed);
        match outcome {
            Ok(check) => Ok(check),
            Err(payload) if payload.is::<Cancelled>() => Err(Cancelled),
            Err(payload) => std::panic::resume_unwind(payload),
        }
    }

    fn run_check(&mut self) -> Check {
        let mut ctx = match self.context(false) {
            Ok(ctx) => ctx,
            Err(errors) => {
                return Check {
                    diagnostics: errors.0,
                    failed: true,
                    ..Check::default()
                };
            }
        };
        let outcome = super::run_stages(&mut ctx).map_err(Diagnostics::normalized);
        self.forget_removed(&ctx);
        let mut check = Check {
            out: ctx.out.clone(),
            cache: ctx.cache.clone(),
            compiled: ctx.compiled_count,
            reused: ctx.reused_count,
            stages: std::mem::take(&mut ctx.stages),
            ..Check::default()
        };
        if !ctx.inputs.is_empty() && ctx.parsed.len() == ctx.inputs.len() {
            let parents = &ctx.parents;
            check.sources = (0..ctx.inputs.len())
                .map(|id| {
                    let mut depends_on: Vec<usize> = ctx
                        .index
                        .imports_from(id)
                        .chain(ctx.index.components_from(id))
                        .chain(parents.get(id).copied().flatten())
                        .collect();
                    depends_on.sort_unstable();
                    depends_on.dedup();
                    Source {
                        path: ctx.inputs[id].0.clone(),
                        text: ctx.inputs[id].1.clone(),
                        output: ctx.output_path(id),
                        schema: ctx.index.classes()[id].schema.clone(),
                        depends_on,
                    }
                })
                .collect();
        }
        match outcome {
            Ok(()) => {
                check.diagnostics = std::mem::take(&mut ctx.warnings);
                // The map of `out/<path>.luau` is `cache/maps/<path>.mintmap`.
                let maps = ctx.cache.join("maps");
                for (path, bytes) in ctx.maps.drain(..).chain(ctx.facade_maps.drain(..)) {
                    if let Ok(relative) = path.strip_prefix(&maps) {
                        let mut output = ctx.out.join(relative);
                        output.set_extension("luau");
                        check.maps.insert(output, bytes);
                    }
                }
                check.outputs = std::mem::take(&mut ctx.outputs);
            }
            Err(errors) => {
                check.failed = true;
                check.diagnostics = errors.0;
            }
        }
        check.config = Some(ctx.config);
        check
    }

    /// Drop memo entries for files that left the project. Only after a run
    /// that indexed the project: when a file fails to parse the context holds
    /// no file list, and that says nothing about which files exist.
    fn forget_removed(&self, ctx: &BuildContext) {
        if !self.keep || ctx.inputs.is_empty() || ctx.parsed.len() != ctx.inputs.len() {
            return;
        }
        let outputs: Vec<PathBuf> = (0..ctx.inputs.len())
            .map(|id| ctx.output_path(id))
            .collect();
        memo::lock(&self.memo).retain(&ctx.inputs, &outputs);
    }
}

/// `mint build`: a session used once.
pub(super) fn build_once(
    root: &Path,
    target: BuildTarget,
    mode: Option<crate::config::Mode>,
) -> Result<BuildReport> {
    Session::one_shot(root, target, mode).build()
}
