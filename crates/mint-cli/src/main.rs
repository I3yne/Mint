#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]
mod check;
mod cli;
mod doctor;
mod explain;
mod lints;
mod lsp;
mod packages;
mod rojo_edit;
mod scaffold;
mod setup;
mod tools;
mod watch;
use mint_core::{build, config::Side, skeleton};
use std::{env, path::Path, process::ExitCode};

struct CliError {
    code: u8,
    message: String,
}
impl std::fmt::Display for CliError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.message)
    }
}
impl From<String> for CliError {
    fn from(message: String) -> Self {
        Self { code: 2, message }
    }
}
impl From<&str> for CliError {
    fn from(message: &str) -> Self {
        message.to_owned().into()
    }
}
impl CliError {
    fn diagnostic(message: String) -> Self {
        Self { code: 1, message }
    }
    /// An empty message at the usage-error code: the caller has already
    /// printed (or deliberately suppresses) the output.
    fn usage() -> Self {
        Self {
            code: 2,
            message: String::new(),
        }
    }
}

/// Whether diagnostics are coloured: stderr is a terminal and `NO_COLOR` is
/// not set (`CLICOLOR_FORCE` forces colour on).
pub(crate) fn color() -> bool {
    use std::io::IsTerminal;
    mint_core::render::use_color(std::io::stderr().is_terminal(), |name| {
        std::env::var(name).ok()
    })
}

/// The text of a file as the compiler saw it. Spans are offsets into the
/// normalised text (BOM stripped, LF line endings), so the snippet has to be
/// cut from the same text; a CRLF file read raw would shift the underline.
pub(crate) fn read_source(file: &str) -> Option<String> {
    mint_core::paths::read_text(Path::new(file)).ok()
}

fn format_diagnostic(diagnostic: &mint_core::diagnostics::Diagnostic) -> String {
    format_diagnostic_with(diagnostic, None)
}

/// Render a diagnostic, preferring an in-memory source (stdin) over the file on disk.
fn format_diagnostic_with(
    diagnostic: &mint_core::diagnostics::Diagnostic,
    memory: Option<&str>,
) -> String {
    let source = match memory {
        Some(source) => Some(source.to_owned()),
        None => read_source(&diagnostic.file),
    };
    let mut view = diagnostic.view(source.as_deref());
    mint_core::render::attach_related(&mut view, read_source);
    mint_core::render::render(&view, color())
}

fn format_diagnostics(diagnostics: &mint_core::diagnostics::Diagnostics) -> String {
    format_diagnostics_with(diagnostics, None)
}

/// Every diagnostic, a blank line between them, then one line with the count.
fn format_diagnostics_with(
    diagnostics: &mint_core::diagnostics::Diagnostics,
    memory: Option<&str>,
) -> String {
    let mut output = diagnostics
        .0
        .iter()
        .map(|diagnostic| format_diagnostic_with(diagnostic, memory))
        .collect::<Vec<_>>()
        .join("\n");
    let warnings = diagnostics
        .0
        .iter()
        .filter(|d| d.severity == mint_core::diagnostics::Severity::Warning)
        .count();
    let summary = mint_core::render::summary(diagnostics.0.len() - warnings, warnings, color());
    if !summary.is_empty() {
        output.push('\n');
        output.push_str(&summary);
    }
    output
}

/// The line a build prints when it had to write `<out>/.luaurc` (D177).
fn strict_luaurc_note(report: &build::BuildReport) -> Option<String> {
    report.strict_luaurc.as_ref().map(|path| {
        format!(
            "note: wrote {} (strict mode for luau-lsp); it was missing and mint.config says typeStrict = true",
            mint_core::paths::display_path(path)
        )
    })
}

fn build_once(
    root: &Path,
    target: build::BuildTarget,
    deny_warnings: bool,
    mode: Option<mint_core::config::Mode>,
    verbose: bool,
) -> std::result::Result<(), CliError> {
    let report = build::build_report_with_mode(root, target, mode)
        .map_err(|e| CliError::diagnostic(format_diagnostics(&e)))?;
    println!(
        "Compiled {} class(es); reused {} cached class(es); wrote {} file(s).",
        report.compiled, report.reused, report.written
    );
    if let Some(note) = strict_luaurc_note(&report) {
        eprintln!("{note}");
    }
    if verbose {
        for (side, layers) in &report.system_startup {
            println!("System startup ({side}):");
            if layers.is_empty() {
                println!("  (none)");
            }
            for (index, layer) in layers.iter().enumerate() {
                println!("  layer {}: {}", index + 1, layer.join(", "));
            }
        }
    }
    let warnings = report
        .warnings
        .iter()
        .filter(|warning| warning.severity == mint_core::diagnostics::Severity::Warning)
        .count();
    let has_warnings = warnings != 0;
    for warning in &report.warnings {
        eprintln!("{}", format_diagnostic(warning));
    }
    if has_warnings {
        eprintln!("{}", mint_core::render::summary(0, warnings, color()));
    }
    for file in &report.files {
        println!("{}", mint_core::paths::display_path(file));
    }
    println!("Built {} file(s).", report.files.len());
    if deny_warnings && has_warnings {
        return Err(CliError::diagnostic(String::new()));
    }
    Ok(())
}

/// `mint help [command]`: the overview, or the help of one command.
fn run_help(args: &[String]) -> std::result::Result<(), CliError> {
    fn help_error(what: String) -> CliError {
        CliError::from(format!(
            "error: {what}\nusage: mint help [command]\nSee `mint --help` for the list of commands."
        ))
    }
    match args {
        [] => {
            print!("{}", cli::overview());
            Ok(())
        }
        [name] if name.starts_with('-') => Err(help_error(format!(
            "`mint help` takes a command name, not `{name}`"
        ))),
        [name] => match cli::spec(name) {
            Some(spec) => {
                print!("{}", cli::command_help(spec));
                Ok(())
            }
            None => Err(CliError::from(cli::unknown_command(name))),
        },
        // Two-word commands have their own table entries (`packages sync`);
        // the joined name is looked up as-is. A known command followed by a
        // stray word is still an "unexpected argument" error, not an unknown
        // command.
        [first, second] => match cli::spec(&format!("{first} {second}")) {
            Some(spec) => {
                print!("{}", cli::command_help(spec));
                Ok(())
            }
            None if cli::spec(first).is_some() => Err(help_error(format!(
                "unexpected argument `{second}` for `mint help`"
            ))),
            None => Err(CliError::from(cli::unknown_command(&format!(
                "{first} {second}"
            )))),
        },
        [_, _, extra, ..] => Err(help_error(format!(
            "unexpected argument `{extra}` for `mint help`"
        ))),
    }
}

fn run() -> std::result::Result<(), CliError> {
    let args: Vec<String> = env::args().skip(1).collect();
    let (spec, rest): (&'static cli::CommandSpec, &[String]) = match args.first() {
        // D180: with no arguments the overview goes to standard error and the
        // exit code is the usage-error code.
        None => {
            eprint!("{}", cli::overview());
            return Err(CliError::usage());
        }
        Some(first) => match first.as_str() {
            "--version" | "-V" => {
                println!("Mint {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            "-h" | "--help" => {
                print!("{}", cli::overview());
                return Ok(());
            }
            "help" => return run_help(&args[1..]),
            // `mint packages sync` is a two-word command of its own table
            // entry; `mint packages` is the list. The word `sync` after
            // `packages` is the subcommand; a project directory literally
            // named `sync` is reachable as `mint packages ./sync`.
            "packages" if args.get(1).map(String::as_str) == Some("sync") => {
                match cli::spec("packages sync") {
                    Some(spec) => (spec, &args[2..]),
                    None => return Err(CliError::usage()),
                }
            }
            "packages" => match cli::spec("packages") {
                Some(spec) => (spec, &args[1..]),
                None => return Err(CliError::usage()),
            },
            _ => match cli::spec(first) {
                Some(spec) => (spec, &args[1..]),
                None => return Err(CliError::from(cli::unknown_command(first))),
            },
        },
    };
    // The parse step decides the usage errors (and `-h`/`--help` anywhere
    // before a literal `--`); the command logic below never sees a flag it
    // did not declare in the table.
    let parsed = match cli::parse(spec, rest)? {
        cli::Parsed::Help => {
            print!("{}", cli::command_help(spec));
            return Ok(());
        }
        parsed => parsed,
    };
    match spec.name {
        "init" => {
            use std::io::IsTerminal;
            let root = parsed.positional(0).unwrap_or(".");
            // `--manual-packages` without an explicit manager is a usage
            // error, rejected before anything is created (D195).
            if parsed.has_flag("--manual-packages") && parsed.flag_value("--packages").is_none() {
                return Err(CliError::from(cli::command_error(
                    spec,
                    "option `--manual-packages` requires `--packages` (none or wally)",
                )));
            }
            let flags = scaffold::InitFlags {
                packages: parsed.flag_value("--packages").map(str::to_owned),
                manual_packages: parsed.has_flag("--manual-packages"),
                no_prompt: parsed.has_flag("--no-prompt"),
            };
            // D195: a terminal is both streams; anything else takes the
            // non-interactive path (byte-for-byte with no flags).
            let interactive = std::io::stdin().is_terminal() && std::io::stdout().is_terminal();
            let mut input = std::io::stdin().lock();
            let mut out = std::io::stdout().lock();
            let mut err = std::io::stderr().lock();
            scaffold::init_with_flags(
                Path::new(root),
                &flags,
                interactive && !flags.no_prompt,
                &mut input,
                &mut out,
                &mut err,
                "wally",
            )
            .map_err(Into::into)
        }
        "check" => {
            let root = parsed.positional(0).unwrap_or(".");
            let json = parsed.flag_value("--message-format") == Some("json");
            let deny_warnings = parsed.has_flag("--deny-warnings");
            check::run(Path::new(root), json, deny_warnings).map_err(|message| {
                if message.is_empty() {
                    CliError::diagnostic(message)
                } else {
                    message.into()
                }
            })
        }
        "doctor" => {
            let root = parsed.positional(0).unwrap_or(".");
            doctor::run(Path::new(root)).map_err(Into::into)
        }
        "setup" => {
            let json = parsed.flag_value("--message-format") == Some("json");
            setup::run(json).map_err(|message| {
                if message.is_empty() {
                    CliError::diagnostic(message)
                } else {
                    message.into()
                }
            })
        }
        "build" => {
            let root = parsed.positional(0).unwrap_or(".");
            let target = match parsed.flag_value("--target") {
                Some("lune") => build::BuildTarget::Lune,
                _ => build::BuildTarget::Roblox,
            };
            let mode = match parsed.flag_value("--mode") {
                Some("release") => Some(mint_core::config::Mode::Release),
                Some("debug") => Some(mint_core::config::Mode::Debug),
                _ => None,
            };
            let deny_warnings = parsed.has_flag("--deny-warnings");
            let verbose = parsed.has_flag("--verbose");
            if parsed.has_flag("--watch") {
                watch::run(Path::new(root), target, deny_warnings, mode, verbose)
                    .map_err(Into::into)
            } else {
                build_once(Path::new(root), target, deny_warnings, mode, verbose)
            }
        }
        "lints" => {
            let root = parsed.positional(0).unwrap_or(".");
            let json_format = parsed.flag_value("--message-format") == Some("json");
            lints::run(Path::new(root), json_format).map_err(CliError::diagnostic)
        }
        "packages" => {
            let root = parsed.positional(0).unwrap_or(".");
            packages::run_list(Path::new(root)).map_err(|message| {
                if message.is_empty() {
                    CliError::diagnostic(message)
                } else {
                    message.into()
                }
            })
        }
        "packages sync" => {
            let root = parsed.positional(0).unwrap_or(".");
            let check_only = parsed.has_flag("--check");
            let remove_stale = parsed.has_flag("--remove-stale");
            let no_install = parsed.has_flag("--no-install");
            packages::run_sync(Path::new(root), check_only, remove_stale, no_install).map_err(
                |message| {
                    if message.is_empty() {
                        CliError::diagnostic(message)
                    } else {
                        message.into()
                    }
                },
            )
        }
        "lsp" => match lsp::run() {
            0 => Ok(()),
            _ => Err(CliError::diagnostic(String::new())),
        },
        "map" => {
            let location = match parsed.positional(0) {
                Some(location) => location,
                None => return Err(CliError::from(cli::missing_argument(spec))),
            };
            let (prefix, last) = location
                .rsplit_once(':')
                .ok_or("expected <out-file>:<line>[:<col>]")?;
            let last: usize = last
                .parse()
                .map_err(|_| "line or column is not a positive integer")?;
            let (file, line, column) = match prefix
                .rsplit_once(':')
                .and_then(|(file, maybe_line)| Some((file, maybe_line.parse::<usize>().ok()?)))
            {
                Some((file, line)) => (file, line, last),
                None => (prefix, last, 1),
            };
            let output =
                mint_core::paths::canonical(Path::new(file)).map_err(|e| format!("{file}: {e}"))?;
            let root = output
                .ancestors()
                .find(|p| p.join("mint.config").is_file())
                .ok_or("cannot find mint.config above output file")?;
            let (config, _) = mint_core::config::Config::load(root).map_err(|e| e.to_string())?;
            let out =
                mint_core::paths::canonical(&root.join(&config.out)).map_err(|e| e.to_string())?;
            let relative = output
                .strip_prefix(&out)
                .map_err(|_| "output file is outside configured out directory")?;
            let mut map_path = root.join(&config.cache).join("maps").join(relative);
            map_path.set_extension("mintmap");
            let map: mint_core::sourcemap::SourceMap = serde_json::from_slice(
                &std::fs::read(&map_path).map_err(|e| format!("{}: {e}", map_path.display()))?,
            )
            .map_err(|e| format!("{}: {e}", map_path.display()))?;
            if map.version != 1 {
                return Err(format!("unsupported source map version {}", map.version).into());
            }
            let (mapped_line, mapped_column) = map
                .lookup(line, column)
                .ok_or("location is outside the generated file")?;
            println!(
                "{}:{mapped_line}:{mapped_column}",
                mint_core::paths::display_path(&root.join(map.source))
            );
            Ok(())
        }
        "schema" => {
            let file = match parsed.positional(0) {
                Some(file) => file,
                None => return Err(CliError::from(cli::missing_argument(spec))),
            };
            // `--stdin` lets editors analyze unsaved buffers: the path still drives
            // configuration/side resolution, but the source text comes from stdin.
            // `--tolerant` never fails: it answers with the members it could index,
            // for a buffer that is still being typed.
            let from_stdin = parsed.has_flag("--stdin");
            let tolerant = parsed.has_flag("--tolerant");
            let path = Path::new(file);
            let text = if from_stdin {
                let mut text = String::new();
                std::io::Read::read_to_string(&mut std::io::stdin(), &mut text)
                    .map_err(|e| format!("stdin: {e}"))?;
                // An editor may hand us a buffer with CRLF, or with a BOM pasted in
                // at the front; the parser must see what it would see on disk.
                mint_core::paths::normalise_text(&text)
            } else {
                match mint_core::paths::read_text(path) {
                    Ok(text) => text,
                    // Not UTF-8: the same MINT0003 the build reports, with the
                    // position of the first bad byte.
                    Err(error) if error.kind() == std::io::ErrorKind::InvalidData => {
                        return match build::read_source(path) {
                            Err(found) => Err(CliError::diagnostic(format_diagnostics(&found))),
                            Ok(_) => Err(format!("{}: {error}", path.display()).into()),
                        };
                    }
                    Err(error) => return Err(format!("{}: {error}", path.display()).into()),
                }
            };
            // An unsaved buffer may have no file on disk yet; resolve its parent instead so
            // config lookup still works (a relative path against the current directory).
            let absolute = mint_core::paths::canonical(path).or_else(|_| {
                let parent = path
                    .parent()
                    .filter(|p| !p.as_os_str().is_empty())
                    .unwrap_or(Path::new("."));
                let name = path
                    .file_name()
                    .ok_or("schema path has no file name".to_string())?;
                mint_core::paths::canonical(parent)
                    .map(|dir| dir.join(name))
                    .map_err(|e| format!("{}: {e}", path.display()))
            })?;
            // Diagnostics for unsaved buffers must render against the buffer we received.
            let memory = if from_stdin {
                Some(text.as_str())
            } else {
                None
            };
            let report = |e: &mint_core::diagnostics::Diagnostics| {
                CliError::diagnostic(format_diagnostics_with(e, memory))
            };
            let project = absolute
                .ancestors()
                .find(|ancestor| ancestor.join("mint.config").is_file());
            let (side, plugins) = if let Some(root) = project {
                // A broken config must not blind the editor: fall back to plain
                // shared-side indexing, which is right for the vast majority of
                // files, instead of refusing to answer at all.
                match mint_core::config::Config::load(root) {
                    Ok((config, _)) => {
                        match mint_core::plugins::PluginSet::load(root, &config.plugins) {
                            Ok(plugins) => (config.default_side, plugins),
                            Err(_) if tolerant => (
                                config.default_side,
                                mint_core::plugins::PluginSet::default(),
                            ),
                            Err(e) => return Err(report(&e)),
                        }
                    }
                    Err(_) if tolerant => {
                        (Some(Side::Shared), mint_core::plugins::PluginSet::default())
                    }
                    Err(e) => return Err(report(&e)),
                }
            } else {
                (Some(Side::Shared), mint_core::plugins::PluginSet::default())
            };
            let strict = || -> std::result::Result<mint_core::schema::ClassSchema, mint_core::diagnostics::Diagnostics> {
                let header = mint_core::parser::parse_header_with_plugins(path, &text, side, &plugins)?;
                if header.kind == mint_core::parser::FileKind::Class {
                    let mut class = skeleton::parse_class_with_plugins(path, &text, side, &plugins)?;
                    plugins.apply_fields(path, &text, &mut class)?;
                    Ok(class.header.schema)
                } else if header.kind == mint_core::parser::FileKind::Interface {
                    let interface = mint_core::interface_file::parse(path, &text)?;
                    let mut schema = header.schema;
                    schema.name = interface.name.clone();
                    schema.class_name = Some(interface.name);
                    schema.file_kind = Some("interface".into());
                    for member in interface.members {
                        if member.signal {
                            schema.signals.push(mint_core::schema::Signal { name: member.name, params: member.params, line: member.span.line });
                        } else {
                            schema.methods.push(mint_core::schema::Method { name: member.name, kind: mint_core::schema::MethodKind::Public, params: member.params, returns: member.returns, annotations: vec![], annotation_args: Default::default(), line: member.span.line, remote: None });
                        }
                    }
                    Ok(schema)
                } else {
                    let data = mint_core::data_file::parse(path, &text)?;
                    let mut schema = header.schema;
                    schema.name = data.name.clone();
                    schema.class_name = Some(data.name);
                    Ok(schema)
                }
            };
            let mut schema = match strict() {
                Ok(schema) => schema,
                // An editor buffer is incomplete almost by definition; recover what
                // it can index instead of hiding every member while the user types.
                Err(_) if tolerant => {
                    mint_core::salvage::parse_schema(&text, file, side.unwrap_or(Side::Shared))
                }
                Err(e) => return Err(report(&e)),
            };
            // A method carrying `@remote` is reported as such even though this
            // command sees one file and cannot build the project's IR: the
            // editor needs the annotation to offer remote names after `Class.`.
            annotate_remotes(&mut schema);
            println!(
                "{}",
                serde_json::to_string_pretty(&schema).map_err(|e| e.to_string())?
            );
            Ok(())
        }
        "explain" => {
            let code = match parsed.positional(0) {
                Some(code) => code,
                None => return Err(CliError::from(cli::missing_argument(spec))),
            };
            explain::run(code).map_err(Into::into)
        }
        // The command names come from the table; anything else cannot occur.
        _ => Err(CliError::usage()),
    }
}

/// Stack for the compiler thread. The parser and the AST walks are recursive;
/// `MINT0004` bounds nesting, and this gives that bound a wide margin on every
/// platform (the main thread's stack is 1 MB on Windows). The memory is only
/// reserved, not committed.
const COMPILER_STACK: usize = 256 * 1024 * 1024;

/// Exit code for an internal compiler error, distinct from a diagnostic (1)
/// and a usage error (2).
const INTERNAL_ERROR: u8 = 3;

fn main() -> ExitCode {
    // A panic is a bug in Mint, never in the project. Say so, name the
    // invariant, and keep the location so the report is actionable.
    std::panic::set_hook(Box::new(|info| {
        let message = info
            .payload()
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| info.payload().downcast_ref::<&str>().copied())
            .unwrap_or("unknown panic");
        let location = info
            .location()
            .map(|location| format!(" at {}:{}", location.file(), location.line()))
            .unwrap_or_default();
        eprintln!(
            "mint: internal compiler error: {message}{location}\nThis is a bug in Mint, not in your project. Please report it with the input that caused it."
        );
    }));
    let outcome = std::thread::Builder::new()
        .name("mint".to_owned())
        .stack_size(COMPILER_STACK)
        .spawn(run)
        .map(std::thread::JoinHandle::join);
    match outcome {
        Ok(Ok(Ok(()))) => ExitCode::SUCCESS,
        Ok(Ok(Err(error))) => {
            if !error.message.is_empty() {
                eprintln!("{}", error.message);
            }
            ExitCode::from(error.code)
        }
        // The hook already printed the report.
        Ok(Err(_)) => ExitCode::from(INTERNAL_ERROR),
        Err(error) => {
            eprintln!("mint: cannot start the compiler thread: {error}");
            ExitCode::from(INTERNAL_ERROR)
        }
    }
}

/// Marks `@remote` methods in a single-file schema.
///
/// `mint schema` parses one file, so it cannot collect the project's IR. The
/// annotation alone identifies a remote, and the direction follows the class
/// side, which is all the editor features need.
fn annotate_remotes(schema: &mut mint_core::schema::ClassSchema) {
    let class = schema
        .class_name
        .clone()
        .unwrap_or_else(|| schema.name.clone());
    let direction = match schema.side {
        Side::Server => "clientToServer",
        Side::Client => "serverToClient",
        Side::Shared => return,
    };
    for method in schema.methods.iter_mut() {
        if !method.annotations.iter().any(|name| name == "remote") {
            continue;
        }
        method.remote = Some(mint_core::schema::RemoteInfo {
            qualified_name: format!("{class}.{}", method.name),
            direction: direction.to_owned(),
            kind: None,
            target: None,
        });
    }
}
