//! `mint.config`: line-oriented key/value format (not TOML).
use crate::diagnostics::*;
use serde::Serialize;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Server,
    Client,
    Shared,
}
impl Side {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Server => "server",
            Self::Client => "client",
            Self::Shared => "shared",
        }
    }
    pub fn sees(&self, other: &Self) -> bool {
        *self == *other || *other == Self::Shared
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Debug,
    Release,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Registry {
    Eager,
    Lazy,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    pub src: PathBuf,
    pub out: PathBuf,
    pub project: PathBuf,
    pub cache: PathBuf,
    pub mode: Mode,
    pub default_side: Option<Side>,
    pub registry: Registry,
    pub registry_name: String,
    pub bootstrap: bool,
    pub client_wait_for_child: bool,
    /// Emit Luau's `read` property modifier. **Leave false**: Studio's analyzer
    /// rejects it with "read keyword is illegal here"; only luau-lsp's new solver
    /// accepts it (D019/D048). Kept so the emission stays tested.
    pub use_read_modifier: bool,
    pub tags_strict: bool,
    /// Emit `--!native` at the top of the generated Scheduler module. **Off by
    /// default**: Studio measured ~17-26% (release) and ~13% (debug) on S04's
    /// dispatch benchmark, which is real but modest and machine-dependent, and
    /// native code compiles per-platform with a longer first-run cost. Opt in
    /// where dispatch is hot (D051).
    pub native_scheduler: bool,
    pub tags: Vec<String>,
    pub startup_warn_seconds: f64,
    /// Shared wall-clock shutdown budget in seconds (Roblox permits about 30s).
    pub shutdown_timeout: f64,
    pub analyzer: PathBuf,
    /// The `rojo` program used by `mint check` to build the sourcemap for
    /// luau-lsp, or `"internal"` (the default) to build it inside Mint.
    pub rojo: String,
    pub definitions: PathBuf,
    pub plugins: Vec<String>,
    pub allow_fake_vendor: bool,
    /// Replication (D056). `remoteevent` is the only implemented backend; the
    /// value `buffer` is rejected as not implemented yet, not as unknown, so the
    /// roadmap stays legible in the config file.
    pub remote_backend: String,
    pub remote_folder: String,
    pub remote_rate: f64,
    pub remote_window: f64,
    pub remote_max_string: usize,
    pub remote_max_array: usize,
    pub remote_timeout: f64,
    /// `@replicated` state: how often a class is flushed, how many objects one
    /// snapshot message carries, how many values one batch may carry before it
    /// is split, and how often (in debug) the desync auditor runs.
    pub replication_rate: f64,
    pub replication_snapshot_chunk: usize,
    pub replication_max_batch_values: usize,
    pub replication_audit: f64,
    pub replication_report: f64,
    /// Lint levels (`lints = <preset>`, `lint.<name or category> = <level>`).
    /// Not serialized: the levels of compile-time lints decide what is
    /// reported, never what is generated, so changing them must not
    /// invalidate the build cache. The levels of runtime lints are written
    /// into debug output; the build adds those to the cache key itself.
    #[serde(skip)]
    pub lints: crate::lints::Settings,
    /// Luau FFlags passed to `luau-lsp analyze` as `--flag:NAME=VALUE`, in the
    /// order written. Mint does not type-check Luau; this only forwards
    /// settings to the tool that does (D123). Not serialized: it changes what
    /// `mint check` reports, not what is generated.
    #[serde(skip)]
    pub analyzer_flags: Vec<(String, String)>,
    /// `typeStrict = true`: luau-lsp is given a base `.luaurc` that says
    /// `languageMode = strict`, so a generated file without a mode comment of
    /// its own is checked in strict mode (D161). A file's own `--!nonstrict`
    /// or `--!nocheck` still wins; that is luau-lsp's rule, not Mint's. Not
    /// serialized: it changes what is reported, not what is generated.
    #[serde(skip)]
    pub type_strict: bool,
    /// Per-project syntax customisation from `mint.toml` (keyword renames and
    /// the block style). Serialized: it changes generated Luau, so it is part
    /// of the build cache key.
    pub syntax: crate::syntax::SyntaxConfig,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            src: "src".into(),
            out: "out".into(),
            project: "default.project.json".into(),
            cache: ".mint".into(),
            mode: Mode::Debug,
            default_side: Some(Side::Shared),
            registry: Registry::Eager,
            registry_name: "Classes".into(),
            bootstrap: true,
            client_wait_for_child: false,
            use_read_modifier: false,
            tags_strict: false,
            native_scheduler: false,
            tags: vec![],
            startup_warn_seconds: 10.0,
            shutdown_timeout: 25.0,
            analyzer: "tools/luau-lsp".into(),
            rojo: "internal".into(),
            definitions: "spikes/analyze/globalTypes.d.luau".into(),
            plugins: vec![],
            allow_fake_vendor: false,
            remote_backend: "remoteevent".into(),
            remote_folder: "MintRemotes".into(),
            remote_rate: 30.0,
            remote_window: 1.0,
            remote_max_string: 200,
            remote_max_array: 64,
            remote_timeout: 10.0,
            replication_rate: 20.0,
            replication_snapshot_chunk: 50,
            replication_max_batch_values: 2000,
            replication_audit: 5.0,
            replication_report: 0.0,
            lints: crate::lints::Settings::default(),
            analyzer_flags: Vec::new(),
            type_strict: false,
            syntax: crate::syntax::SyntaxConfig::default(),
        }
    }
}
pub const DEFAULT_CONFIG: &str = include_str!("../../../data/default.config");
impl Config {
    pub fn load(root: &Path) -> Result<(Self, Diagnostics)> {
        let path = root.join("mint.config");
        let text = crate::paths::read_text(&path).map_err(|e| {
            Diagnostics::from(Diagnostic::error(
                "MINT0002",
                &path,
                "",
                Span::new("", 0, 0),
                format!("cannot read config: {e}"),
                "run mint init or select a project containing mint.config",
            ))
        })?;
        let (mut config, diagnostics) = Self::parse(&path, &text)?;
        config.syntax = crate::syntax::SyntaxConfig::load(root)?;
        Ok((config, diagnostics))
    }
    pub fn parse(path: &Path, text: &str) -> Result<(Self, Diagnostics)> {
        let mut c = Self::default();
        let mut ds = Diagnostics::default();
        let mut seen = BTreeMap::new();
        for (i, line) in text.lines().enumerate() {
            let line = strip_comment(line).trim();
            if line.is_empty() {
                continue;
            }
            let at = Span::line(text, i + 1);
            if !balanced_quotes(line) {
                ds.push(Diagnostic::error(
                    "MINT0001",
                    path,
                    text,
                    at,
                    "unterminated quoted value",
                    "close the quote on the same line",
                ));
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                ds.push(Diagnostic::error(
                    "MINT0001",
                    path,
                    text,
                    at,
                    "expected key = value",
                    "write one setting per line, for example mode = debug",
                ));
                continue;
            };
            let key = key.trim();
            let raw_value = value.trim();
            let value_owned = if key == "tags" || key == "plugins" || key == "analyzerFlags" {
                raw_value.to_owned()
            } else {
                unquote(raw_value)
            };
            let value = value_owned.as_str();
            if seen.insert(key, i + 1).is_some() {
                ds.push(Diagnostic::error(
                    "MINT0001",
                    path,
                    text,
                    at,
                    format!("duplicate key '{key}'"),
                    "keep one declaration of each key",
                ));
                continue;
            }
            if key == "lints" || key.starts_with("lint.") {
                if let Err((code, message, fix)) = c.lints.set(key, value) {
                    ds.push(Diagnostic::error(code, path, text, at, message, fix));
                }
                continue;
            }
            let mut bad = |message: String, fix: &str| {
                ds.push(Diagnostic::error(
                    "MINT0001",
                    path,
                    text,
                    at.clone(),
                    message,
                    fix,
                ))
            };
            macro_rules! boolean {
                ($field:ident) => {
                    match value {
                        "true" => c.$field = true,
                        "false" => c.$field = false,
                        _ => bad(
                            format!("'{key}' must be true or false"),
                            "use true or false",
                        ),
                    }
                };
            }
            match key {
                "src" => c.src = value.into(),
                "out" => c.out = value.into(),
                "project" => c.project = value.into(),
                "cache" => c.cache = value.into(),
                "mode" => match value {
                    "debug" => c.mode = Mode::Debug,
                    "release" => c.mode = Mode::Release,
                    _ => bad("unknown mode".into(), "use debug or release"),
                },
                "defaultSide" => match value {
                    "shared" => c.default_side = Some(Side::Shared),
                    "none" => c.default_side = None,
                    _ => bad("unknown defaultSide".into(), "use shared or none"),
                },
                "registry" => match value {
                    "eager" => c.registry = Registry::Eager,
                    "lazy" => c.registry = Registry::Lazy,
                    _ => bad("unknown registry".into(), "use eager or lazy"),
                },
                "registryName" => c.registry_name = value.into(),
                "bootstrap" => boolean!(bootstrap),
                "clientWaitForChild" => boolean!(client_wait_for_child),
                "useReadModifier" => boolean!(use_read_modifier),
                "tagsStrict" => boolean!(tags_strict),
                "typeStrict" => boolean!(type_strict),
                "nativeScheduler" => boolean!(native_scheduler),
                "tags" => c.tags = split_list(value.trim()),
                "plugins" => c.plugins = split_list(value.trim()),
                "startupWarnSeconds" => match value.parse::<f64>() {
                    Ok(n) if n.is_finite() && n > 0.0 => c.startup_warn_seconds = n,
                    _ => bad(
                        "startupWarnSeconds must be positive".into(),
                        "use a positive number of seconds",
                    ),
                },
                "shutdownTimeout" => match value.parse::<f64>() {
                    Ok(n) if n.is_finite() && n > 0.0 => c.shutdown_timeout = n,
                    _ => bad(
                        "shutdownTimeout must be positive".into(),
                        "use a positive number of seconds; Roblox limits shutdown to about 30 seconds",
                    ),
                },
                "analyzer" => c.analyzer = value.into(),
                "rojo" => {
                    if value.is_empty() {
                        bad(
                            "rojo must not be empty".into(),
                            "use internal, or the rojo program name or path",
                        );
                    } else {
                        c.rojo = value.into();
                    }
                }
                "analyzerFlags" => {
                    for item in split_list(value.trim()) {
                        let flag = item.split_once('=').filter(|(name, value)| {
                            valid_identifier(name)
                                && (matches!(*value, "true" | "false")
                                    || (!value.is_empty()
                                        && value.bytes().all(|byte| byte.is_ascii_digit())))
                        });
                        match flag {
                            Some((name, value)) => {
                                c.analyzer_flags.push((name.to_owned(), value.to_owned()))
                            }
                            None => bad(
                                format!("analyzerFlags entry '{item}' is not NAME=VALUE"),
                                "write Luau flags as a comma-separated list such as LuauSolverV2=true; a value is true, false or a whole number",
                            ),
                        }
                    }
                }
                "definitions" => c.definitions = value.into(),
                "allowFakeVendor" => boolean!(allow_fake_vendor),
                "remoteBackend" => match value {
                    "remoteevent" => c.remote_backend = "remoteevent".into(),
                    "buffer" => {
                        ds.push(Diagnostic::error(
                            "MINT0001",
                            path,
                            text,
                            at.clone(),
                            "the buffer remote backend is not implemented yet",
                            "use remoteBackend = remoteevent until the buffer backend ships",
                        ));
                        continue;
                    }
                    _ => bad(
                        "unknown remoteBackend".into(),
                        "use remoteevent (buffer is reserved but not implemented)",
                    ),
                },
                "remoteFolder" => {
                    if !valid_identifier(value) {
                        bad(
                            "remoteFolder must be a valid instance name".into(),
                            "use letters, digits and underscores, starting with a letter",
                        );
                        continue;
                    }
                    c.remote_folder = value.into();
                }
                "remoteRate" => match value.parse::<f64>() {
                    Ok(n) if n.is_finite() && n > 0.0 => c.remote_rate = n,
                    _ => bad(
                        "remoteRate must be positive".into(),
                        "use a positive number of calls per window",
                    ),
                },
                "remoteWindow" => match value.parse::<f64>() {
                    Ok(n) if n.is_finite() && n > 0.0 => c.remote_window = n,
                    _ => bad(
                        "remoteWindow must be positive".into(),
                        "use a positive number of seconds",
                    ),
                },
                "remoteMaxString" => match value.parse::<usize>() {
                    Ok(n) if n > 0 => c.remote_max_string = n,
                    _ => bad(
                        "remoteMaxString must be positive".into(),
                        "use a positive character count",
                    ),
                },
                "remoteMaxArray" => match value.parse::<usize>() {
                    Ok(n) if n > 0 => c.remote_max_array = n,
                    _ => bad(
                        "remoteMaxArray must be positive".into(),
                        "use a positive element count",
                    ),
                },
                "remoteTimeout" => match value.parse::<f64>() {
                    Ok(n) if n.is_finite() && n > 0.0 => c.remote_timeout = n,
                    _ => bad(
                        "remoteTimeout must be positive".into(),
                        "use a positive number of seconds",
                    ),
                },
                "replicationRate" => match value.parse::<f64>() {
                    Ok(n) if n.is_finite() && n > 0.0 && n <= 120.0 => c.replication_rate = n,
                    _ => bad(
                        "replicationRate must be between 1 and 120".into(),
                        "use a rate in Hz, for example 20",
                    ),
                },
                "replicationSnapshotChunk" => match value.parse::<usize>() {
                    Ok(n) if n > 0 => c.replication_snapshot_chunk = n,
                    _ => bad(
                        "replicationSnapshotChunk must be positive".into(),
                        "use a positive object count per snapshot message",
                    ),
                },
                "replicationMaxBatchValues" => match value.parse::<usize>() {
                    Ok(n) if n > 0 => c.replication_max_batch_values = n,
                    _ => bad(
                        "replicationMaxBatchValues must be positive".into(),
                        "use a positive value count",
                    ),
                },
                "replicationReport" => match value.parse::<f64>() {
                    Ok(n) if n.is_finite() && n >= 0.0 => c.replication_report = n,
                    _ => bad(
                        "replicationReport must be zero or positive".into(),
                        "use seconds, or 0 to disable reporting",
                    ),
                },
                "replicationAudit" => match value.parse::<f64>() {
                    // 0 disables the auditor, which is a legitimate choice for a
                    // debug build that wants the cost measurement without it.
                    Ok(n) if n.is_finite() && n >= 0.0 => c.replication_audit = n,
                    _ => bad(
                        "replicationAudit must be zero or positive".into(),
                        "use seconds, or 0 to disable the auditor",
                    ),
                },
                _ => {
                    let suggestion = did_you_mean(
                        key,
                        DEFAULT_CONFIG
                            .lines()
                            .filter_map(|l| strip_comment(l).split_once('='))
                            .map(|(k, _)| k.trim())
                            .collect::<Vec<_>>(),
                    );
                    bad(
                        format!("unknown config key '{key}'"),
                        &suggestion
                            .map(|s| format!("did you mean '{s}'?"))
                            .unwrap_or_else(|| {
                                "remove this key or see docs/GETTING_STARTED.md".into()
                            }),
                    );
                }
            }
        }
        for (name, p) in [("src", &c.src), ("out", &c.out), ("cache", &c.cache)] {
            if p.as_os_str().is_empty()
                || p.is_absolute()
                || p.components().any(|x| x == std::path::Component::ParentDir)
            {
                ds.push(Diagnostic::error(
                    "MINT0001",
                    path,
                    text,
                    Span::line(text, 1),
                    format!("'{name}' must be a nonempty relative path inside the project"),
                    "use a relative path without '..'",
                ));
            }
        }
        if !valid_identifier(&c.registry_name) {
            ds.push(Diagnostic::error(
                "MINT0001",
                path,
                text,
                Span::line(text, 1),
                "registryName must be a valid identifier",
                "use a name such as Classes",
            ));
        }
        for (key, message) in c.lints.forbid_conflicts() {
            let line = seen.get(key.as_str()).copied().unwrap_or(1);
            ds.push(Diagnostic::error(
                "MINT0007",
                path,
                text,
                Span::line(text, line),
                message,
                "remove this line, or lower the category from forbid to deny",
            ));
        }
        ds.clone().finish()?;
        Ok((c, ds))
    }
}
pub fn strip_comment(line: &str) -> &str {
    let mut quote = None;
    let bytes = line.as_bytes();
    for i in 0..bytes.len() {
        let b = bytes[i];
        if quote.is_some() {
            if Some(b) == quote && (i == 0 || bytes[i - 1] != b'\\') {
                quote = None;
            }
        } else if b == b'"' || b == b'\'' {
            quote = Some(b);
        } else if b == b'-' && bytes.get(i + 1) == Some(&b'-') {
            return &line[..i];
        }
    }
    line
}
fn balanced_quotes(line: &str) -> bool {
    let mut quote = None;
    let mut escaped = false;
    for ch in line.chars() {
        if escaped {
            escaped = false;
            continue;
        }
        if quote.is_some() && ch == '\\' {
            escaped = true;
            continue;
        }
        if Some(ch) == quote {
            quote = None;
        } else if quote.is_none() && (ch == '\'' || ch == '"') {
            quote = Some(ch);
        }
    }
    quote.is_none()
}
fn unquote(s: &str) -> String {
    if s.len() >= 2
        && ((s.starts_with('"') && s.ends_with('"')) || (s.starts_with('\'') && s.ends_with('\'')))
    {
        s[1..s.len() - 1].to_owned()
    } else {
        s.to_owned()
    }
}
fn split_list(s: &str) -> Vec<String> {
    let mut values = Vec::new();
    let mut quote = None;
    let mut start = 0;
    let mut escaped = false;
    for (i, ch) in s.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if quote.is_some() && ch == '\\' {
            escaped = true;
            continue;
        }
        if Some(ch) == quote {
            quote = None;
        } else if quote.is_none() && (ch == '\'' || ch == '"') {
            quote = Some(ch);
        } else if quote.is_none() && ch == ',' {
            let item = s[start..i].trim();
            if !item.is_empty() {
                values.push(unquote(item));
            }
            start = i + ch.len_utf8();
        }
    }
    let item = s[start..].trim();
    if !item.is_empty() {
        values.push(unquote(item));
    }
    values
}

pub fn valid_identifier(s: &str) -> bool {
    let mut chars = s.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn defaults_and_comments() {
        let (c, d) = Config::parse(Path::new("mint.config"), DEFAULT_CONFIG).unwrap();
        assert!(!d.has_errors());
        assert_eq!(c.mode, Mode::Debug);
        assert!(!c.use_read_modifier);
        assert!(
            !c.native_scheduler,
            "native code generation must be opt-in (D051)"
        );
    }
    #[test]
    fn system_shutdown_timeout_is_finite_positive_and_defaults_to_25() {
        let (default, _) = Config::parse(Path::new("mint.config"), "").unwrap();
        assert_eq!(default.shutdown_timeout, 25.0);
        let (configured, _) =
            Config::parse(Path::new("mint.config"), "shutdownTimeout = 12.5\n").unwrap();
        assert_eq!(configured.shutdown_timeout, 12.5);
        for value in ["0", "-1", "NaN", "inf"] {
            let errors = Config::parse(
                Path::new("mint.config"),
                &format!("shutdownTimeout = {value}\n"),
            )
            .unwrap_err();
            assert_eq!(errors.0[0].code, "MINT0001");
            assert_eq!((errors.0[0].span.line, errors.0[0].span.column), (1, 1));
        }
    }
    #[test]
    fn replication_report_interval_defaults_off_and_rejects_invalid_values() {
        let path = Path::new("mint.config");
        assert_eq!(Config::parse(path, "").unwrap().0.replication_report, 0.0);
        assert_eq!(
            Config::parse(path, "replicationReport = 2.5\n")
                .unwrap()
                .0
                .replication_report,
            2.5
        );
        for value in ["-1", "NaN", "inf"] {
            let error = Config::parse(path, &format!("replicationReport = {value}\n")).unwrap_err();
            assert_eq!((error.0[0].code, error.0[0].span.line), ("MINT0001", 1));
        }
    }

    #[test]
    fn type_strict_is_a_boolean_that_is_off_by_default() {
        let (plain, _) = Config::parse(Path::new("mint.config"), "").unwrap();
        assert!(!plain.type_strict);
        let (on, _) = Config::parse(Path::new("mint.config"), "typeStrict = true\n").unwrap();
        assert!(on.type_strict);
        let (off, _) = Config::parse(Path::new("mint.config"), "typeStrict = false\n").unwrap();
        assert!(!off.type_strict);
        // It changes what is reported, not what is generated: it is not part
        // of the serialized configuration the build cache is keyed on.
        assert_eq!(
            serde_json::to_string(&on).unwrap(),
            serde_json::to_string(&plain).unwrap()
        );
        assert!(Config::parse(Path::new("mint.config"), "typeStrict = strict\n").is_err());
    }

    #[test]
    fn analyzer_flags_are_a_checked_list_and_lint_settings_are_read() {
        let (c, _) = Config::parse(
            Path::new("mint.config"),
            "analyzerFlags = LuauSolverV2=true, LuauTypeInferRecursionLimit=300\nlints = strict\nlint.network = deny\n",
        )
        .unwrap();
        assert_eq!(
            c.analyzer_flags,
            vec![
                ("LuauSolverV2".to_owned(), "true".to_owned()),
                ("LuauTypeInferRecursionLimit".to_owned(), "300".to_owned())
            ]
        );
        assert_eq!(c.lints.preset, crate::lints::Preset::Strict);
        // Neither setting changes generated code, so neither is in the cache key.
        let plain = Config::parse(Path::new("mint.config"), "mode = debug\n")
            .unwrap()
            .0;
        assert_eq!(
            serde_json::to_string(&c).unwrap(),
            serde_json::to_string(&plain).unwrap()
        );
        let (empty, _) = Config::parse(Path::new("mint.config"), "analyzerFlags =\n").unwrap();
        assert!(empty.analyzer_flags.is_empty());
        for bad in [
            "LuauSolverV2",
            "=true",
            "Luau Solver=true",
            "LuauSolverV2=yes",
            "A=1; rm -rf",
        ] {
            let error = Config::parse(
                Path::new("mint.config"),
                &format!("analyzerFlags = {bad}\n"),
            )
            .unwrap_err();
            assert_eq!(error.0[0].code, "MINT0001", "{bad}");
            assert_eq!((error.0[0].span.line, error.0[0].span.column), (1, 1));
            assert!(error.0[0].message.contains("is not NAME=VALUE"), "{bad}");
        }
    }
    #[test]
    fn native_scheduler_is_opt_in_and_parsed() {
        let (c, d) = Config::parse(Path::new("mint.config"), "nativeScheduler = true\n").unwrap();
        assert!(!d.has_errors());
        assert!(c.native_scheduler);
        let (c, _) = Config::parse(Path::new("mint.config"), "nativeScheduler = false\n").unwrap();
        assert!(!c.native_scheduler);
        // A misspelling is still rejected rather than silently ignored.
        assert!(Config::parse(Path::new("mint.config"), "nativeSchedulr = true\n").is_err());
    }
    #[test]
    fn typo_unknown_duplicate_and_enum() {
        let ds = Config::parse(
            Path::new("mint.config"),
            "mode=fast\nmoed=debug\nbootstrap=yes\n",
        )
        .unwrap_err();
        assert_eq!(ds.0.len(), 3);
        assert!(ds.to_string().contains("did you mean 'mode'"));
    }
    #[test]
    fn rejects_unterminated_quotes() {
        let errors = Config::parse(Path::new("mint.config"), "src = \"missing\n").unwrap_err();
        assert!(errors.0[0].message.contains("unterminated"));
    }
    #[test]
    fn quoted_lists_and_inline_comments() {
        let (c, _) = Config::parse(
            Path::new("mint.config"),
            "tags = Enemy, \"Boss Enemy\" -- comment\nplugins = input\n",
        )
        .unwrap();
        assert_eq!(c.tags, ["Enemy", "Boss Enemy"]);
        assert_eq!(c.plugins, ["input"]);
        let (c, _) = Config::parse(
            Path::new("mint.config"),
            "tags = \"First tag\", \"second, tag\"\n",
        )
        .unwrap();
        assert_eq!(c.tags, ["First tag", "second, tag"]);
    }
}
