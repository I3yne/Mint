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

/// Category of a compiler-inferred inlay hint on a `.mint` declaration.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum DeclHintKind {
    /// Type hint on a class/system/component `var` or `has` field (`fieldTypes`).
    FieldType,
    /// Fallback type hint on a top-level `local`/`const` table binding (`variableTypes`).
    VariableType,
    /// Type hint on an untyped `on` handler parameter (`parameterTypes`).
    ParameterType,
    /// `: ()` return-type hint on a void `func` (`functionReturnTypes`).
    FunctionReturnType,
    /// `<param>:` call-site parameter-name hint inside a `var`/`has` initializer (`parameterNames`).
    ParameterName { literal_arg: bool },
}

/// Compiler-inferred declaration hint on a `.mint` declaration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeclHint {
    /// 1-based line in the `.mint` source.
    pub line: usize,
    /// 0-based UTF-8 byte offset within `line` where the hint attaches.
    pub byte_col: usize,
    /// Display label (e.g. `": number"`, `": ()"`, `"capacity:"`).
    pub label: String,
    /// Category of the hint for per-kind switches and LSP `InlayHintKind`.
    pub kind: DeclHintKind,
}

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
    /// Compiler-backed inlay hints on unannotated `var` and void `func` declarations.
    pub decl_hints: Vec<DeclHint>,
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
    /// Every readable `.mint` input discovered under `src` (including overlays),
    /// populated even when `index_project` fails on a syntax error.
    pub inputs: Vec<(PathBuf, String)>,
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
            let project_classes: Vec<&str> = ctx
                .index
                .classes()
                .iter()
                .filter_map(|entry| entry.schema.class_name.as_deref())
                .collect();
            let all_enums: Vec<(crate::config::Side, String, Vec<String>)> = ctx
                .parsed
                .iter()
                .enumerate()
                .filter(|(_, c)| c.header.kind == crate::parser::FileKind::Enum)
                .filter_map(|(eid, c)| {
                    let (data, _) =
                        crate::data_file::parse_recovering(&ctx.inputs[eid].0, &ctx.inputs[eid].1)
                            .ok()?;
                    (data.kind == crate::data_file::DataKind::Enum && !data.name.is_empty()).then(
                        || {
                            (
                                c.header.schema.side,
                                data.name,
                                data.members.into_iter().map(|m| m.name).collect(),
                            )
                        },
                    )
                })
                .collect();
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
                    let decl_hints = compute_decl_hints(id, &ctx, &project_classes, &all_enums);
                    let mut schema = ctx.index.classes()[id].schema.clone();
                    match ctx.parsed[id].header.kind {
                        crate::parser::FileKind::Interface => {
                            schema.file_kind = Some("interface".into());
                        }
                        crate::parser::FileKind::Struct => {
                            schema.file_kind = Some("struct".into());
                            if let Ok((data, _)) = crate::data_file::parse_recovering(
                                &ctx.inputs[id].0,
                                &ctx.inputs[id].1,
                            ) {
                                for member in data.members {
                                    schema.fields.push(crate::schema::Field {
                                        name: member.name,
                                        type_name: member.type_name,
                                        private: false,
                                        is_static: false,
                                        reactive: false,
                                        ready: false,
                                        annotations: vec![],
                                        annotation_args: Default::default(),
                                        line: member.span.line,
                                        replication_index: None,
                                        inferred_type: None,
                                    });
                                }
                            }
                        }
                        crate::parser::FileKind::Enum => {
                            schema.file_kind = Some("enum".into());
                            if let Ok((data, _)) = crate::data_file::parse_recovering(
                                &ctx.inputs[id].0,
                                &ctx.inputs[id].1,
                            ) {
                                for member in data.members {
                                    schema.fields.push(crate::schema::Field {
                                        name: member.name,
                                        type_name: None,
                                        private: false,
                                        is_static: true,
                                        reactive: false,
                                        ready: false,
                                        annotations: vec![],
                                        annotation_args: Default::default(),
                                        line: member.span.line,
                                        replication_index: None,
                                        inferred_type: None,
                                    });
                                }
                            }
                        }
                        crate::parser::FileKind::Class => {}
                    }
                    Source {
                        path: ctx.inputs[id].0.clone(),
                        text: ctx.inputs[id].1.clone(),
                        output: ctx.output_path(id),
                        schema,
                        decl_hints,
                        depends_on,
                    }
                })
                .collect();
        }
        check.inputs = std::mem::take(&mut ctx.inputs);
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

fn byte_offset_to_line_col(text: &str, offset: usize) -> (usize, usize) {
    let before = &text[..offset.min(text.len())];
    let line = 1 + before.bytes().filter(|&b| b == b'\n').count();
    let line_start = before.rfind('\n').map_or(0, |idx| idx + 1);
    (line, before.len() - line_start)
}

fn block_has_value_return(block: &full_moon::ast::Block) -> bool {
    use full_moon::ast::{LastStmt, Stmt};
    if let Some(LastStmt::Return(ret)) = block.last_stmt()
        && !ret.returns().is_empty()
    {
        return true;
    }
    for stmt in block.stmts() {
        let found = match stmt {
            Stmt::Do(s) => block_has_value_return(s.block()),
            Stmt::While(s) => block_has_value_return(s.block()),
            Stmt::Repeat(s) => block_has_value_return(s.block()),
            Stmt::NumericFor(s) => block_has_value_return(s.block()),
            Stmt::GenericFor(s) => block_has_value_return(s.block()),
            Stmt::If(s) => {
                block_has_value_return(s.block())
                    || s.else_if().is_some_and(|list| {
                        list.iter()
                            .any(|branch| block_has_value_return(branch.block()))
                    })
                    || s.else_block().is_some_and(block_has_value_return)
            }
            // Nested functions own their own return statements.
            Stmt::FunctionDeclaration(_) | Stmt::LocalFunction(_) => false,
            _ => false,
        };
        if found {
            return true;
        }
    }
    false
}

fn find_field_name_end(decl_slice: &str, field_name: &str) -> Option<usize> {
    // Locate `var <field_name>` as whole identifier tokens inside `decl_slice`.
    let bytes = decl_slice.as_bytes();
    let mut i = 0usize;
    let mut saw_var = false;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'-' && bytes.get(i + 1) == Some(&b'-') {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if b == b'"' || b == b'\'' || b == b'`' {
            let quote = b;
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' {
                    i = (i + 2).min(bytes.len());
                    continue;
                }
                if bytes[i] == quote {
                    i += 1;
                    break;
                }
                i += 1;
            }
            continue;
        }
        if b.is_ascii_alphabetic() || b == b'_' {
            let from = i;
            i += 1;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let word = &decl_slice[from..i];
            if !saw_var {
                if word == "var" || word == "has" {
                    saw_var = true;
                }
            } else if word == field_name {
                return Some(i);
            }
            continue;
        }
        let step = decl_slice[i..].chars().next().map_or(1, char::len_utf8);
        i += step;
    }
    None
}

fn find_signature_close_paren(header_slice: &str) -> Option<usize> {
    let bytes = header_slice.as_bytes();
    let mut i = 0usize;
    let mut depth = 0i32;
    let mut opened = false;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'-' && bytes.get(i + 1) == Some(&b'-') {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if b == b'"' || b == b'\'' || b == b'`' {
            let quote = b;
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' {
                    i = (i + 2).min(bytes.len());
                    continue;
                }
                if bytes[i] == quote {
                    i += 1;
                    break;
                }
                i += 1;
            }
            continue;
        }
        if b == b'(' {
            depth += 1;
            opened = true;
        } else if b == b')' && opened {
            depth -= 1;
            if depth == 0 {
                return Some(i + 1);
            }
        }
        i += 1;
    }
    None
}

fn pascal_changed_signal_name(field_name: &str) -> String {
    let mut chars = field_name.chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    format!("{}{}Changed", first.to_ascii_uppercase(), chars.as_str())
}

fn find_signal_on_class(
    start_id: usize,
    sig_name: &str,
    ctx: &BuildContext,
) -> Option<Vec<Option<String>>> {
    let mut cur = Some(start_id);
    let mut visited = std::collections::BTreeSet::new();
    while let Some(cid) = cur {
        if !visited.insert(cid) {
            break;
        }
        let parsed_cls = ctx.parsed.get(cid)?;
        if let Some(sig) = parsed_cls
            .header
            .schema
            .signals
            .iter()
            .find(|s| s.name == sig_name)
        {
            return Some(sig.params.iter().map(|p| p.type_name.clone()).collect());
        }
        for comp_id in ctx.index.components_from(cid) {
            if let Some(comp_cls) = ctx.parsed.get(comp_id)
                && let Some(sig) = comp_cls
                    .header
                    .schema
                    .signals
                    .iter()
                    .find(|s| s.name == sig_name)
            {
                return Some(sig.params.iter().map(|p| p.type_name.clone()).collect());
            }
        }
        cur = ctx.parents.get(cid).copied().flatten();
    }
    None
}

fn find_replicated_changed_on_class(
    start_id: usize,
    sig_name: &str,
    ctx: &BuildContext,
) -> Option<Vec<Option<String>>> {
    let mut cur = Some(start_id);
    let mut visited = std::collections::BTreeSet::new();
    while let Some(cid) = cur {
        if !visited.insert(cid) {
            break;
        }
        let parsed_cls = ctx.parsed.get(cid)?;
        for f in &parsed_cls.header.schema.fields {
            if f.annotations.iter().any(|a| a == "replicated")
                && pascal_changed_signal_name(&f.name) == sig_name
            {
                let ty = f.type_name.clone().or_else(|| f.inferred_type.clone());
                return Some(vec![ty.clone(), ty]);
            }
        }
        cur = ctx.parents.get(cid).copied().flatten();
    }
    None
}

fn find_field_type_on_class(
    start_id: usize,
    field_name: &str,
    ctx: &BuildContext,
) -> Option<String> {
    let mut cur = Some(start_id);
    let mut visited = std::collections::BTreeSet::new();
    while let Some(cid) = cur {
        if !visited.insert(cid) {
            break;
        }
        let parsed_cls = ctx.parsed.get(cid)?;
        if let Some(f) = parsed_cls
            .header
            .schema
            .fields
            .iter()
            .find(|f| f.name == field_name)
        {
            return f.type_name.clone().or_else(|| f.inferred_type.clone());
        }
        if let Some(req) = parsed_cls
            .header
            .schema
            .requirements
            .iter()
            .find(|r| r.kind == crate::schema::RequirementKind::Var && r.name == field_name)
        {
            return req.type_name.clone();
        }
        for comp_id in ctx.index.components_from(cid) {
            if let Some(comp_cls) = ctx.parsed.get(comp_id)
                && let Some(f) = comp_cls
                    .header
                    .schema
                    .fields
                    .iter()
                    .find(|f| f.name == field_name)
            {
                return f.type_name.clone().or_else(|| f.inferred_type.clone());
            }
        }
        cur = ctx.parents.get(cid).copied().flatten();
    }
    None
}

fn resolve_on_handler_param_types(
    id: usize,
    class: &crate::skeleton::ParsedClass,
    target: &str,
    ctx: &BuildContext,
) -> Option<Vec<Option<String>>> {
    let side = class.header.schema.side;
    if !target.contains('.') {
        if let Some(sig_types) = find_signal_on_class(id, target, ctx) {
            return Some(sig_types);
        }
        if crate::schedule::event_kind(target) == Some(crate::schedule::EventKind::RunService) {
            return Some(
                crate::schedule::event_parameter_types(target)
                    .into_iter()
                    .map(Some)
                    .collect(),
            );
        }
        return None;
    }
    let (lhs, rhs) = target.split_once('.')?;
    if rhs.contains('.') {
        return None;
    }
    // 1. `@bind(Target)` -> `on target.<SignalOrChanged>(...)`
    if lhs == "target"
        && class.header.schema.annotations.iter().any(|a| a == "bind")
        && let Some(bind_target) = class.header.schema.annotation_args.get("bind")
    {
        let bind_name = bind_target.trim();
        let target_id = ctx
            .index
            .resolve(bind_name, &crate::config::Side::Server)
            .or_else(|| ctx.index.resolve(bind_name, &side))?;
        if let Some(sig_types) = find_replicated_changed_on_class(target_id, rhs, ctx) {
            return Some(sig_types);
        }
        if let Some(sig_types) = find_signal_on_class(target_id, rhs, ctx) {
            return Some(sig_types);
        }
    }
    // 2. Own/inherited/component field or `has` owned field: `on bag.Emitted(...)`
    if let Some(field_ty) = find_field_type_on_class(id, lhs, ctx) {
        let clean_ty = field_ty.split('.').next().unwrap_or(field_ty.trim()).trim();
        if let Some(target_id) = ctx.index.resolve(clean_ty, &side)
            && let Some(sig_types) = find_signal_on_class(target_id, rhs, ctx)
        {
            return Some(sig_types);
        }
    }
    // 3. Visible System or replicated class static signal: `on Announcer.Broadcast(...)`
    if let Some(target_id) = ctx
        .index
        .resolve(lhs, &side)
        .or_else(|| ctx.index.resolve(lhs, &crate::config::Side::Server))
    {
        if let Some(sig_types) = find_signal_on_class(target_id, rhs, ctx) {
            return Some(sig_types);
        }
        if let Some(mut sig_types) = find_replicated_changed_on_class(target_id, rhs, ctx) {
            // Replicated class-level `<Class>.<Field>Changed` passes `(new, old, replica)`.
            if !ctx.parsed[target_id].header.schema.is_system() {
                sig_types.push(Some(format!("{lhs}Replica")));
            }
            return Some(sig_types);
        }
    }
    None
}

fn find_param_name_ends(header_slice: &str) -> Vec<usize> {
    let Ok(tokens) = crate::lexer::tokenize(Path::new(""), header_slice) else {
        return Vec::new();
    };
    let non_trivia: Vec<_> = tokens.iter().filter(|t| !t.trivia).collect();
    let Some(kw_pos) = non_trivia
        .iter()
        .position(|t| matches!(t.text, "func" | "on"))
    else {
        return Vec::new();
    };
    let Some(open_rel) = non_trivia[kw_pos + 1..].iter().position(|t| t.text == "(") else {
        return Vec::new();
    };
    let open_idx = kw_pos + 1 + open_rel;
    let mut ends = Vec::new();
    let mut depth = 1i32;
    let mut expecting_param = true;
    for tok in &non_trivia[open_idx + 1..] {
        match tok.text {
            "(" | "[" | "{" | "<" => {
                depth += 1;
                expecting_param = false;
            }
            ")" if depth == 1 => break,
            ")" | "]" | "}" | ">" => {
                depth = (depth - 1).max(1);
                expecting_param = false;
            }
            "," if depth == 1 => {
                expecting_param = true;
            }
            _ => {
                if depth == 1 && expecting_param {
                    ends.push(tok.span.end);
                    expecting_param = false;
                }
            }
        }
    }
    ends
}

fn constructor_param_names(target_id: usize, ctx: &BuildContext) -> Vec<String> {
    let mut names = Vec::new();
    if let Some(cls) = ctx.parsed.get(target_id)
        && cls.header.schema.annotations.iter().any(|a| a == "bind")
    {
        names.push("target".to_owned());
    }
    let mut cur = Some(target_id);
    let mut visited = std::collections::BTreeSet::new();
    while let Some(cid) = cur {
        if !visited.insert(cid) {
            break;
        }
        if let Some(cls) = ctx.parsed.get(cid)
            && let Some(init_m) = cls.header.schema.methods.iter().find(|m| m.name == "_init")
        {
            names.extend(init_m.params.iter().map(|p| p.name.clone()));
            break;
        }
        cur = ctx.parents.get(cid).copied().flatten();
    }
    names
}

fn expr_is_luau_literal(expr: &full_moon::ast::Expression) -> bool {
    use full_moon::ast::{Expression, UnOp};
    match expr {
        Expression::Number(_) | Expression::String(_) => true,
        Expression::Symbol(s) => matches!(s.token().to_string().trim(), "true" | "false" | "nil"),
        Expression::UnaryOperator {
            unop: UnOp::Minus(_),
            expression,
        } => {
            matches!(expression.as_ref(), Expression::Number(_))
        }
        _ => false,
    }
}

fn expr_matching_arg_name(expr: &full_moon::ast::Expression) -> Option<String> {
    use full_moon::ast::{Expression, Index, Prefix, Suffix, Var};
    match expr {
        Expression::Var(Var::Name(tok)) => Some(tok.token().to_string().trim().to_owned()),
        Expression::Var(Var::Expression(ve)) => {
            let suffixes: Vec<_> = ve.suffixes().collect();
            if let Some(Suffix::Index(Index::Dot { name, .. })) = suffixes.last() {
                Some(name.token().to_string().trim().to_owned())
            } else if suffixes.is_empty()
                && let Prefix::Name(tok) = ve.prefix()
            {
                Some(tok.token().to_string().trim().to_owned())
            } else {
                None
            }
        }
        _ => None,
    }
}

fn collect_initializer_call_hints(
    expr: &full_moon::ast::Expression,
    text: &str,
    init_start: usize,
    prefix_len: usize,
    side: crate::config::Side,
    ctx: &BuildContext,
    out: &mut Vec<DeclHint>,
) {
    use full_moon::ast::{Call, Expression, Field, FunctionArgs, Index, Prefix, Suffix, Var};
    use full_moon::node::Node;

    match expr {
        Expression::Parentheses { expression, .. }
        | Expression::UnaryOperator { expression, .. }
        | Expression::TypeAssertion { expression, .. } => {
            collect_initializer_call_hints(
                expression, text, init_start, prefix_len, side, ctx, out,
            );
        }
        Expression::BinaryOperator { lhs, rhs, .. } => {
            collect_initializer_call_hints(lhs, text, init_start, prefix_len, side, ctx, out);
            collect_initializer_call_hints(rhs, text, init_start, prefix_len, side, ctx, out);
        }
        Expression::IfExpression(if_expr) => {
            collect_initializer_call_hints(
                if_expr.condition(),
                text,
                init_start,
                prefix_len,
                side,
                ctx,
                out,
            );
            collect_initializer_call_hints(
                if_expr.if_expression(),
                text,
                init_start,
                prefix_len,
                side,
                ctx,
                out,
            );
            if let Some(else_ifs) = if_expr.else_if_expressions() {
                for branch in else_ifs {
                    collect_initializer_call_hints(
                        branch.condition(),
                        text,
                        init_start,
                        prefix_len,
                        side,
                        ctx,
                        out,
                    );
                    collect_initializer_call_hints(
                        branch.expression(),
                        text,
                        init_start,
                        prefix_len,
                        side,
                        ctx,
                        out,
                    );
                }
            }
            collect_initializer_call_hints(
                if_expr.else_expression(),
                text,
                init_start,
                prefix_len,
                side,
                ctx,
                out,
            );
        }
        Expression::TableConstructor(tbl) => {
            for f in tbl.fields() {
                match f {
                    Field::NoKey(v) => {
                        collect_initializer_call_hints(
                            v, text, init_start, prefix_len, side, ctx, out,
                        );
                    }
                    Field::NameKey { value: v, .. } => {
                        collect_initializer_call_hints(
                            v, text, init_start, prefix_len, side, ctx, out,
                        );
                    }
                    Field::ExpressionKey { key, value, .. } => {
                        collect_initializer_call_hints(
                            key, text, init_start, prefix_len, side, ctx, out,
                        );
                        collect_initializer_call_hints(
                            value, text, init_start, prefix_len, side, ctx, out,
                        );
                    }
                    _ => {}
                }
            }
        }
        Expression::Var(Var::Expression(ve)) => {
            if let Prefix::Expression(inner) = ve.prefix() {
                collect_initializer_call_hints(inner, text, init_start, prefix_len, side, ctx, out);
            }
            for s in ve.suffixes() {
                if let Suffix::Index(Index::Brackets { expression, .. }) = s {
                    collect_initializer_call_hints(
                        expression, text, init_start, prefix_len, side, ctx, out,
                    );
                }
            }
        }
        Expression::FunctionCall(call) => {
            if let Prefix::Expression(inner) = call.prefix() {
                collect_initializer_call_hints(inner, text, init_start, prefix_len, side, ctx, out);
            }
            let suffixes: Vec<_> = call.suffixes().collect();
            if let [
                Suffix::Index(Index::Dot {
                    name: method_tok, ..
                }),
                Suffix::Call(Call::AnonymousCall(args)),
            ] = suffixes.as_slice()
                && let FunctionArgs::Parentheses { arguments, .. } = args.as_ref()
                && let Prefix::Name(root_tok) = call.prefix()
                && method_tok.token().to_string().trim() == "new"
            {
                let class_name = root_tok.token().to_string().trim().to_owned();
                if let Some(target_id) = ctx.index.resolve(&class_name, &side)
                    && let Some(target_cls) = ctx.parsed.get(target_id)
                    && target_cls.header.kind == crate::parser::FileKind::Class
                    && !target_cls.header.schema.is_system()
                    && !target_cls.header.schema.is_component()
                {
                    let param_names = constructor_param_names(target_id, ctx);
                    for (arg_expr, param_name) in arguments.iter().zip(&param_names) {
                        if param_name.is_empty() || param_name == "_" || param_name == "..." {
                            continue;
                        }
                        let literal_arg = expr_is_luau_literal(arg_expr);
                        if !literal_arg
                            && expr_matching_arg_name(arg_expr)
                                .is_some_and(|n| n.eq_ignore_ascii_case(param_name))
                        {
                            continue;
                        }
                        if let Some(first_tok) = arg_expr.tokens().next()
                            && let Some(rel_byte) = first_tok
                                .token()
                                .start_position()
                                .bytes()
                                .checked_sub(prefix_len)
                        {
                            let (line, byte_col) =
                                byte_offset_to_line_col(text, init_start + rel_byte);
                            out.push(DeclHint {
                                line,
                                byte_col,
                                label: format!("{param_name}:"),
                                kind: DeclHintKind::ParameterName { literal_arg },
                            });
                        }
                    }
                }
            }
            for s in suffixes {
                match s {
                    Suffix::Call(Call::AnonymousCall(args)) => {
                        if let FunctionArgs::Parentheses { arguments, .. } = args.as_ref() {
                            for arg in arguments {
                                collect_initializer_call_hints(
                                    arg, text, init_start, prefix_len, side, ctx, out,
                                );
                            }
                        }
                    }
                    Suffix::Call(Call::MethodCall(mc)) => {
                        if let FunctionArgs::Parentheses { arguments, .. } = mc.args() {
                            for arg in arguments {
                                collect_initializer_call_hints(
                                    arg, text, init_start, prefix_len, side, ctx, out,
                                );
                            }
                        }
                    }
                    Suffix::Index(Index::Brackets { expression, .. }) => {
                        collect_initializer_call_hints(
                            expression, text, init_start, prefix_len, side, ctx, out,
                        );
                    }
                    _ => {}
                }
            }
        }
        _ => {}
    }
}

struct PassthroughScope<'a> {
    range_start: usize,
    text: &'a str,
    project_classes: &'a [&'a str],
    local_type_aliases: &'a [String],
    visible_enums: &'a [(String, Vec<String>)],
}

fn push_passthrough_table_hints<'a, I, S>(
    scope: &PassthroughScope<'_>,
    names: I,
    specs: S,
    exprs: &full_moon::ast::punctuated::Punctuated<full_moon::ast::Expression>,
    hints: &mut Vec<DeclHint>,
) where
    I: Iterator<Item = &'a full_moon::tokenizer::TokenReference>,
    S: Iterator<Item = Option<&'a full_moon::ast::luau::TypeSpecifier>>,
{
    use full_moon::ast::Expression;
    let mut specs_vec: Vec<Option<&full_moon::ast::luau::TypeSpecifier>> = specs.collect();
    for (idx, name_tok) in names.enumerate() {
        if specs_vec.get_mut(idx).and_then(|s| s.take()).is_some() {
            continue;
        }
        let var_name = name_tok.token().to_string().trim().to_owned();
        if var_name.is_empty() || var_name == "_" {
            continue;
        }
        let Some(rhs) = exprs.iter().nth(idx) else {
            continue;
        };
        let mut inner = rhs;
        while let Expression::Parentheses { expression, .. } = inner {
            inner = expression.as_ref();
        }
        if !matches!(inner, Expression::TableConstructor(_)) {
            continue;
        }
        let Some(ty) = crate::codegen::infer_type_expr(
            rhs,
            scope.project_classes,
            scope.local_type_aliases,
            scope.visible_enums,
            0,
        ) else {
            continue;
        };
        if ty.is_empty() || ty == "any" || ty == "unknown" || ty.eq_ignore_ascii_case(&var_name) {
            continue;
        }
        let name_end_byte =
            scope.range_start + name_tok.token().start_position().bytes() + var_name.len();
        let (line, byte_col) = byte_offset_to_line_col(scope.text, name_end_byte);
        hints.push(DeclHint {
            line,
            byte_col,
            label: format!(": {ty}"),
            kind: DeclHintKind::VariableType,
        });
    }
}

fn compute_decl_hints(
    id: usize,
    ctx: &BuildContext,
    project_classes: &[&str],
    all_enums: &[(crate::config::Side, String, Vec<String>)],
) -> Vec<DeclHint> {
    let text = &ctx.inputs[id].1;
    let class = &ctx.parsed[id];
    let side = class.header.schema.side;
    let visible_enums: Vec<(String, Vec<String>)> = all_enums
        .iter()
        .filter(|(eside, _, _)| side.sees(eside))
        .map(|(_, ename, members)| (ename.clone(), members.clone()))
        .collect();
    let local_type_aliases = crate::codegen::file_type_aliases(class, text);

    let mut hints = Vec::new();

    // 1. Top-level passthrough `local` / `const` table initializers (`VariableType`).
    for range in &class.passthrough {
        let Some(slice) = text.get(range.clone()) else {
            continue;
        };
        let Ok(ast) = full_moon::parse(slice) else {
            continue;
        };
        if ast.nodes().stmts().count() != 1 || ast.nodes().last_stmt().is_some() {
            continue;
        }
        let scope = PassthroughScope {
            range_start: range.start,
            text,
            project_classes,
            local_type_aliases: &local_type_aliases,
            visible_enums: &visible_enums,
        };
        match ast.nodes().stmts().next() {
            Some(full_moon::ast::Stmt::LocalAssignment(assign)) => {
                push_passthrough_table_hints(
                    &scope,
                    assign.names().iter(),
                    assign.type_specifiers(),
                    assign.expressions(),
                    &mut hints,
                );
            }
            Some(full_moon::ast::Stmt::ConstAssignment(assign)) => {
                push_passthrough_table_hints(
                    &scope,
                    assign.names().iter(),
                    assign.type_specifiers(),
                    assign.expressions(),
                    &mut hints,
                );
            }
            _ => {}
        }
    }

    if class.header.kind != crate::parser::FileKind::Class {
        hints.sort_by_key(|h| (h.line, h.byte_col, h.kind));
        return hints;
    }

    // 2. Unannotated `var` & `has` field types (`FieldType`) and initializer
    //    `<VisibleClass>.new(...)` call-site parameter names (`ParameterName`).
    const WRAP_PREFIX: &str = "local _ = ";
    for field in &class.fields {
        if field.synthetic {
            continue;
        }
        if field.type_range.is_none() && field.name != "_" {
            let schema_ty = class
                .header
                .schema
                .fields
                .iter()
                .find(|sf| sf.name == field.name)
                .and_then(|sf| sf.type_name.clone().or_else(|| sf.inferred_type.clone()));
            let ty = schema_ty.or_else(|| {
                field.initializer.as_deref().and_then(|expr| {
                    crate::codegen::infer_type_with_enums(
                        expr,
                        project_classes,
                        &local_type_aliases,
                        &visible_enums,
                    )
                })
            });
            if let Some(ty) = ty
                && !ty.is_empty()
                && ty != "any"
                && ty != "unknown"
                && let Some(decl_slice) = text.get(field.range.clone())
                && let Some(rel_end) = find_field_name_end(decl_slice, &field.name)
            {
                let (line, byte_col) = byte_offset_to_line_col(text, field.range.start + rel_end);
                hints.push(DeclHint {
                    line,
                    byte_col,
                    label: format!(": {ty}"),
                    kind: DeclHintKind::FieldType,
                });
            }
        }
        if let Some(init_range) = &field.init_range
            && let Some(init_slice) = text.get(init_range.clone())
        {
            let wrapped = format!("{WRAP_PREFIX}{init_slice}");
            if let Ok(ast) = full_moon::parse(&wrapped)
                && let Some(full_moon::ast::Stmt::LocalAssignment(assign)) =
                    ast.nodes().stmts().next()
                && let Some(expr) = assign.expressions().iter().next()
            {
                collect_initializer_call_hints(
                    expr,
                    text,
                    init_range.start,
                    WRAP_PREFIX.len(),
                    side,
                    ctx,
                    &mut hints,
                );
            }
        }
    }

    // 3. Untyped `on` handler parameters (`ParameterType`) & void `func` `: ()` (`FunctionReturnType`).
    let dummy = Path::new("");
    for func in &class.functions {
        if func.handler {
            if !func.params.is_empty()
                && let Some(sig_types) = resolve_on_handler_param_types(id, class, &func.name, ctx)
                && let Some(header_slice) = text.get(func.header.clone())
            {
                let param_ends = find_param_name_ends(header_slice);
                for (pidx, param) in func.params.iter().enumerate() {
                    if param.type_name.is_some()
                        || func
                            .param_spans
                            .get(pidx)
                            .and_then(|s| s.type_range.as_ref())
                            .is_some()
                        || param.name.is_empty()
                        || param.name == "_"
                        || param.name == "..."
                    {
                        continue;
                    }
                    let Some(Some(ty)) = sig_types.get(pidx) else {
                        continue;
                    };
                    if ty.is_empty() || ty == "any" || ty == "unknown" {
                        continue;
                    }
                    let Some(&rel_end) = param_ends.get(pidx) else {
                        continue;
                    };
                    let (line, byte_col) =
                        byte_offset_to_line_col(text, func.header.start + rel_end);
                    hints.push(DeclHint {
                        line,
                        byte_col,
                        label: format!(": {ty}"),
                        kind: DeclHintKind::ParameterType,
                    });
                }
            }
            continue;
        }
        if func.returns.is_some()
            || func.return_range.is_some()
            || matches!(func.name.as_str(), "_init" | "_ready" | "_destroy")
        {
            continue;
        }
        let Some(body) = text.get(func.body.clone()) else {
            continue;
        };
        let Ok(lowered) = crate::body::prepass::transform(dummy, body, text, func.body.start)
        else {
            continue;
        };
        let Ok(ast) = full_moon::parse(&lowered.text) else {
            continue;
        };
        if block_has_value_return(ast.nodes()) {
            continue;
        }
        let Some(header_slice) = text.get(func.header.clone()) else {
            continue;
        };
        let Some(rel_close) = find_signature_close_paren(header_slice) else {
            continue;
        };
        let (line, byte_col) = byte_offset_to_line_col(text, func.header.start + rel_close);
        hints.push(DeclHint {
            line,
            byte_col,
            label: ": ()".to_owned(),
            kind: DeclHintKind::FunctionReturnType,
        });
    }

    hints.sort_by_key(|h| (h.line, h.byte_col, h.kind));
    hints
}
