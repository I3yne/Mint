//! The command-line table and the help renderer.
//!
//! One table describes every command (section 3 of `docs/MINT_ROUND11_PLAN.md`);
//! the overview, per-command help, the usage-error text and the site's CLI
//! reference page are all driven by it, so they cannot drift.
//!
//! Rules from the plan that shape this file:
//! - help and usage errors never carry ANSI escapes (NO_COLOR is then a
//!   no-op for them);
//! - a usage error names the offending word and points at `mint --help`;
//! - no accepted syntax is renamed in this round; argument names and flag
//!   spellings are the ones the parser accepts;
//! - exit `3` (an internal compiler error) is never produced here.
//!
//! Nothing in this file may panic: the clippy deny lives in `main.rs` for
//! non-test code, and the panic allowlist gate reads every `.invariant`.

/// What a command takes on the command line: a positional argument.
pub struct ArgSpec {
    /// The name as it appears in the usage text, e.g. `[directory]` or
    /// `<file.mint>`; `|` is not used.
    pub name: &'static str,
    /// The one-line description.
    pub description: &'static str,
}

/// What a command accepts as a flag.
pub struct OptionSpec {
    /// The flag exactly as accepted, e.g. `--message-format`.
    pub flag: &'static str,
    /// `None` for a boolean flag, `Some("human|json")` for a flag that takes
    /// a value; the alternatives are `|`-separated.
    pub value: Option<&'static str>,
    /// The one-line description.
    pub description: &'static str,
}

/// One command of the `mint` program.
pub struct CommandSpec {
    /// The command word, e.g. `build`.
    pub name: &'static str,
    /// The group in the overview, e.g. `Project`.
    pub group: &'static str,
    /// The one line the overview shows.
    pub summary: &'static str,
    /// The usage line, e.g. `mint build [project-directory] [--target roblox|lune]`.
    pub usage: &'static str,
    /// Positional arguments, in order; at most one may be optional.
    pub arguments: &'static [ArgSpec],
    /// Accepted flags; `-h`/`--help` is added by the renderer.
    pub options: &'static [OptionSpec],
    /// At least two real examples.
    pub examples: &'static [&'static str],
    /// Exit codes this command can produce and when, in ascending order.
    pub exit_codes: &'static [(u8, &'static str)],
}

const INTERNAL: &str = "an internal compiler error: a bug in Mint, never in your project";
const USAGE: &str = "wrong usage, or a problem that is not a diagnostic of the project";

/// Every command, in the order the overview shows them.
pub const COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        name: "init",
        group: "Project",
        summary: "create a new project",
        usage: "mint init [directory] [--packages none|wally] [--manual-packages] [--no-prompt]",
        arguments: &[ArgSpec {
            name: "[directory]",
            description: "where the project is created; default: the current directory",
        }],
        options: &[
            OptionSpec {
                flag: "--packages",
                value: Some("none|wally"),
                description: "set up the package manager; skips the manager question",
            },
            OptionSpec {
                flag: "--manual-packages",
                value: None,
                description: "create and map a ManualPackages folder (hand-made packages); requires --packages",
            },
            OptionSpec {
                flag: "--no-prompt",
                value: None,
                description: "ask no questions; unanswered questions take their defaults",
            },
        ],
        examples: &[
            "mint init",
            "mint init my-game",
            "mint init my-game --packages wally",
            "mint init my-game --packages wally --manual-packages",
            "mint init --no-prompt",
            "mint init -- --strange-name  # a directory whose name starts with `-`",
        ],
        exit_codes: &[
            (0, "the project was created"),
            (2, "wrong usage, a file exists, or a write failed"),
            (3, INTERNAL),
        ],
    },
    CommandSpec {
        name: "doctor",
        group: "Project",
        summary: "check the project and the tools Mint needs",
        usage: "mint doctor [project-directory]",
        arguments: &[ArgSpec {
            name: "[project-directory]",
            description: "the project root; default: the current directory",
        }],
        options: &[],
        examples: &["mint doctor", "mint doctor my-game"],
        exit_codes: &[
            (0, "the project and every tool check out"),
            (
                2,
                "wrong usage, or a tool is missing or a different version than pinned",
            ),
            (3, INTERNAL),
        ],
    },
    CommandSpec {
        name: "setup",
        group: "Project",
        summary: "check the tools Mint needs, read-only",
        usage: "mint setup [--message-format human|json]",
        arguments: &[],
        options: &[OptionSpec {
            flag: "--message-format",
            value: Some("human|json"),
            description: "the output format; default: human",
        }],
        examples: &["mint setup", "mint setup --message-format json"],
        exit_codes: &[
            (0, "every required tool was found"),
            (
                1,
                "a required tool is missing or unusable (the findings code)",
            ),
            (2, USAGE),
            (3, INTERNAL),
        ],
    },
    CommandSpec {
        name: "build",
        group: "Project",
        summary: "compile src/ to out/",
        usage: "mint build [project-directory] [--target roblox|lune] [--mode debug|release] [--deny-warnings] [--verbose] [--watch]",
        arguments: &[ArgSpec {
            name: "[project-directory]",
            description: "the project root; default: the current directory",
        }],
        options: &[
            OptionSpec {
                flag: "--target",
                value: Some("roblox|lune"),
                description: "where the code runs; default: roblox",
            },
            OptionSpec {
                flag: "--mode",
                value: Some("debug|release"),
                description: "the build mode; default: the `mode` key in mint.config",
            },
            OptionSpec {
                flag: "--deny-warnings",
                value: None,
                description: "warnings make the build fail",
            },
            OptionSpec {
                flag: "--verbose",
                value: None,
                description: "also print the start-up layers of the project's Systems, per side",
            },
            OptionSpec {
                flag: "--watch",
                value: None,
                description: "keep running and rebuild when a source file changes",
            },
        ],
        examples: &[
            "mint build",
            "mint build .",
            "mint build my-game --mode release",
            "mint build --watch",
        ],
        exit_codes: &[
            (0, "the build succeeded"),
            (
                1,
                "the build reported errors, or warnings with --deny-warnings",
            ),
            (2, USAGE),
            (3, INTERNAL),
        ],
    },
    CommandSpec {
        name: "check",
        group: "Project",
        summary: "build, then analyze with luau-lsp",
        usage: "mint check [project-directory] [--message-format human|json] [--deny-warnings]",
        arguments: &[ArgSpec {
            name: "[project-directory]",
            description: "the project root; default: the current directory",
        }],
        options: &[
            OptionSpec {
                flag: "--message-format",
                value: Some("human|json"),
                description: "the diagnostics format; default: human",
            },
            OptionSpec {
                flag: "--deny-warnings",
                value: None,
                description: "warnings make the command fail",
            },
        ],
        examples: &[
            "mint check",
            "mint check .",
            "mint check my-game --message-format json",
            "mint check --deny-warnings",
        ],
        exit_codes: &[
            (0, "no findings"),
            (
                1,
                "findings were reported (errors, or warnings with --deny-warnings)",
            ),
            (2, USAGE),
            (3, INTERNAL),
        ],
    },
    CommandSpec {
        name: "packages",
        group: "Project",
        summary: "list the packages in mint-packages.json",
        usage: "mint packages [project-directory]",
        arguments: &[ArgSpec {
            name: "[project-directory]",
            description: "the project root; default: the current directory",
        }],
        options: &[],
        examples: &["mint packages", "mint packages my-game"],
        exit_codes: &[
            (0, "the mapping file is valid, or absent (nothing to list)"),
            (1, "the mapping file has problems; they were printed"),
            (2, USAGE),
            (3, INTERNAL),
        ],
    },
    CommandSpec {
        name: "packages sync",
        group: "Project",
        summary: "write mint-packages.json from the manager",
        usage: "mint packages sync [project-directory] [--check] [--remove-stale] [--no-install]",
        arguments: &[ArgSpec {
            name: "[project-directory]",
            description: "the project root; default: the current directory",
        }],
        options: &[
            OptionSpec {
                flag: "--check",
                value: None,
                description: "scan and print what would change without prompting, installing, or writing; exit 1 if behind",
            },
            OptionSpec {
                flag: "--remove-stale",
                value: None,
                description: "remove entries whose source dependency is gone",
            },
            OptionSpec {
                flag: "--no-install",
                value: None,
                description: "skip running `wally install` (by default sync scans Wally folders and runs `wally install` before writing mint-packages.json; Wally deletes and recreates Packages/, ServerPackages/ and DevPackages/ on every run)",
            },
        ],
        examples: &[
            "mint packages sync",
            "mint packages sync --check",
            "mint packages sync --remove-stale",
            "mint packages sync --no-install",
        ],
        exit_codes: &[
            (0, "the mapping file is up to date (or was updated)"),
            (
                1,
                "the file is behind (--check), has problems, or holds a conflict",
            ),
            (2, USAGE),
            (3, INTERNAL),
        ],
    },
    CommandSpec {
        name: "lints",
        group: "Understand",
        summary: "list the lints and their levels",
        usage: "mint lints [project-directory] [--message-format human|json]",
        arguments: &[ArgSpec {
            name: "[project-directory]",
            description: "the project root; default: the current directory",
        }],
        options: &[OptionSpec {
            flag: "--message-format",
            value: Some("human|json"),
            description: "the output format; default: human",
        }],
        examples: &["mint lints", "mint lints --message-format json"],
        exit_codes: &[
            (0, "the listing was printed"),
            (2, "wrong usage, or the config could not be loaded"),
            (3, INTERNAL),
        ],
    },
    CommandSpec {
        name: "explain",
        group: "Understand",
        summary: "print the catalog entry of a code",
        usage: "mint explain <code>",
        arguments: &[ArgSpec {
            name: "<code>",
            description: "a code like MINT0311 or MINT2101",
        }],
        options: &[],
        examples: &["mint explain MINT0311", "mint explain MINT2101"],
        exit_codes: &[
            (0, "the entry was printed"),
            (2, "wrong usage, or the code is not in the catalog"),
            (3, INTERNAL),
        ],
    },
    CommandSpec {
        name: "map",
        group: "Understand",
        summary: "map a generated position back to source",
        usage: "mint map <out-file>:<line>[:<col>]",
        arguments: &[ArgSpec {
            name: "<out-file>:<line>[:<col>]",
            description: "where the error or traceback points; <col> defaults to 1",
        }],
        options: &[],
        examples: &[
            "mint map out/server/Enemy.luau:120:5",
            "mint map out/server/Enemy.luau:120",
        ],
        exit_codes: &[
            (0, "the position was mapped"),
            (
                2,
                "wrong usage, or the location is not in a file Mint generated",
            ),
            (3, INTERNAL),
        ],
    },
    CommandSpec {
        name: "schema",
        group: "Editors and scripts",
        summary: "print what the compiler knows about one file",
        usage: "mint schema <file.mint> [--stdin] [--tolerant]",
        arguments: &[ArgSpec {
            name: "<file.mint>",
            description: "the file to describe; with --stdin it names the file but is not read",
        }],
        options: &[
            OptionSpec {
                flag: "--stdin",
                value: None,
                description: "read the source text from standard input",
            },
            OptionSpec {
                flag: "--tolerant",
                value: None,
                description: "answer for text that does not parse completely",
            },
        ],
        examples: &[
            "mint schema src/Enemy.mint",
            "mint schema src/Enemy.mint --stdin < src/Enemy.mint",
            "mint schema src/Enemy.mint --tolerant",
        ],
        exit_codes: &[
            (0, "the schema was printed"),
            (1, "Mint reported diagnostics for the file"),
            (2, USAGE),
            (3, INTERNAL),
        ],
    },
    CommandSpec {
        name: "lsp",
        group: "Editors and scripts",
        summary: "start the language server on standard in/out",
        usage: "mint lsp [--stdio]",
        arguments: &[],
        options: &[OptionSpec {
            flag: "--stdio",
            value: None,
            description: "what editors pass by convention; stdin and stdout are used either way",
        }],
        examples: &["mint lsp", "mint lsp --stdio"],
        exit_codes: &[
            (0, "the session ended after `shutdown` then `exit`"),
            (1, "the server failed to start, or no clean shutdown"),
            (2, "wrong usage (an argument other than --stdio)"),
            (3, INTERNAL),
        ],
    },
];

/// The command with this name, if any.
pub fn spec(name: &str) -> Option<&'static CommandSpec> {
    COMMANDS.iter().find(|command| command.name == name)
}

/// The names of the commands, in overview order.
pub fn command_names() -> impl Iterator<Item = &'static str> {
    COMMANDS.iter().map(|command| command.name)
}

/// The overview `mint --help` prints. With no arguments, the same text is
/// printed to standard error and exits with the usage-error code (D180).
pub fn overview() -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "Mint {} — a Luau superset for Roblox: Godot-style classes, one binary.\n\n",
        env!("CARGO_PKG_VERSION")
    ));
    out.push_str("Usage: mint <command> [arguments]\n");
    let mut group = "";
    for command in COMMANDS {
        if command.group != group {
            group = command.group;
            out.push('\n');
            out.push_str(group);
            out.push_str(":\n");
        }
        out.push_str(&format!(
            "  {:<31} {}\n",
            overview_form(command),
            command.summary
        ));
    }
    out.push_str(
        "\nWith no arguments, `mint` prints this overview to standard error and\n\
         exits with the usage-error code (2). For help with one command run\n\
         `mint help <command>` (or `mint <command> --help`).\n",
    );
    out
}

/// The short form the overview shows: the command and its positional
/// arguments, never the flags.
fn overview_form(command: &CommandSpec) -> String {
    let arguments = command
        .arguments
        .iter()
        .map(|argument| argument.name)
        .collect::<Vec<_>>()
        .join(" ");
    if arguments.is_empty() {
        command.name.to_owned()
    } else {
        format!("{} {arguments}", command.name)
    }
}

/// The help `mint help <command>` and `mint <command> --help` print.
pub fn command_help(command: &CommandSpec) -> String {
    let mut out = String::new();
    out.push_str(&format!("mint {} — {}\n\n", command.name, command.summary));
    push_wrapped(&mut out, "Usage: ", command.usage);
    out.push('\n');
    if !command.arguments.is_empty() {
        out.push_str("Arguments:\n");
        for argument in command.arguments {
            push_wrapped(
                &mut out,
                &format!("  {:<10} ", argument.name),
                argument.description,
            );
        }
        out.push('\n');
    }
    out.push_str("Options:\n");
    for option in command.options {
        match option.value {
            Some(choices) => push_wrapped(
                &mut out,
                &format!("  {:<28} ", format!("{} {}", option.flag, choices)),
                option.description,
            ),
            None => push_wrapped(
                &mut out,
                &format!("  {:<28} ", option.flag),
                option.description,
            ),
        }
    }
    push_wrapped(
        &mut out,
        &format!("  {:<28} ", "-h, --help"),
        "show this help",
    );
    out.push('\n');
    out.push_str("Examples:\n");
    for example in command.examples {
        out.push_str(&format!("  {example}\n"));
    }
    out.push('\n');
    out.push_str("Exit codes:\n");
    for (code, meaning) in command.exit_codes {
        push_wrapped(&mut out, &format!("  {code:<3} "), meaning);
    }
    out.push_str("\nRun `mint --help` for the list of commands.\n");
    out
}

/// Append `text` word-wrapped after `prefix` (which should end with a space):
/// the first line is the prefix and as many words as fit in 80 columns;
/// continuation lines align under the first word.
fn push_wrapped(out: &mut String, prefix: &str, text: &str) {
    const WIDTH: usize = 80;
    let indent = " ".repeat(prefix.chars().count());
    let mut line = prefix.to_owned();
    let mut placed = false;
    for word in text.split_whitespace() {
        let candidate = line.chars().count() + 1 + word.chars().count();
        if candidate > WIDTH && placed {
            out.push_str(line.trim_end());
            out.push('\n');
            line = format!("{indent}{word}");
            placed = true;
            continue;
        }
        if !line.ends_with(' ') {
            line.push(' ');
        }
        line.push_str(word);
        placed = true;
    }
    out.push_str(line.trim_end());
    out.push('\n');
}

/// `usage` with the alternatives of a value option spelled out, for messages.
fn describe_choices(choices: &str) -> String {
    choices.split('|').collect::<Vec<_>>().join(" or ")
}

/// The three lines every usage error prints: what is wrong, the usage of the
/// command, and where the help is. Exit code is always the usage-error code.
pub fn command_error(command: &CommandSpec, what: impl AsRef<str>) -> String {
    format!(
        "error: {}\nusage: {}\nSee `mint {} --help` for help.",
        what.as_ref(),
        command.usage,
        command.name
    )
}

/// What the argument parser produced.
#[derive(Debug)]
pub enum Parsed {
    /// `-h`/`--help` before a literal `--`: print the command's help.
    Help,
    /// A correctly formed command line, ready for the command's logic.
    Run {
        /// Positional arguments, in the order given (after a `--` they are taken literally).
        positionals: Vec<String>,
        /// Flags as (`--flag`, `value for a value-taking flag, else `None`).
        flags: Vec<(String, Option<String>)>,
    },
}

impl Parsed {
    /// The `index`-th positional, if any.
    pub fn positional(&self, index: usize) -> Option<&str> {
        match self {
            Parsed::Help => None,
            Parsed::Run { positionals, .. } => positionals.get(index).map(String::as_str),
        }
    }
    /// Whether a boolean flag was given.
    pub fn has_flag(&self, flag: &str) -> bool {
        match self {
            Parsed::Help => false,
            Parsed::Run { flags, .. } => flags
                .iter()
                .any(|(name, value)| name == flag && value.is_none()),
        }
    }
    /// The value of a value-taking flag, if given.
    pub fn flag_value(&self, flag: &str) -> Option<&str> {
        match self {
            Parsed::Help => None,
            Parsed::Run { flags, .. } => flags
                .iter()
                .find(|(name, _)| name == flag)
                .and_then(|(_, value)| value.as_deref()),
        }
    }
}

/// Parse the arguments of one command (`args` is everything after the command
/// word). Errors are the three-line usage errors; the exit code is the
/// usage-error code, decided by the caller.
pub fn parse(command: &CommandSpec, args: &[String]) -> Result<Parsed, String> {
    let mut positionals: Vec<String> = Vec::new();
    let mut flags: Vec<(String, Option<String>)> = Vec::new();
    let mut after_ddash = false;
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        if !after_ddash {
            if arg == "--" {
                after_ddash = true;
                index += 1;
                continue;
            }
            if arg == "-h" || arg == "--help" {
                return Ok(Parsed::Help);
            }
            if arg.starts_with('-') && arg != "-" {
                match command.options.iter().find(|option| option.flag == arg) {
                    Some(option) => match option.value {
                        Some(choices) => {
                            let alternatives: Vec<&str> = choices.split('|').collect();
                            let Some(value) = args.get(index + 1) else {
                                return Err(command_error(
                                    command,
                                    format!(
                                        "option `{arg}` needs a value ({})",
                                        describe_choices(choices)
                                    ),
                                ));
                            };
                            if value.starts_with('-') && !alternatives.contains(&value.as_str()) {
                                return Err(command_error(
                                    command,
                                    format!(
                                        "option `{arg}` needs a value ({})",
                                        describe_choices(choices)
                                    ),
                                ));
                            }
                            if !alternatives.contains(&value.as_str()) {
                                return Err(command_error(
                                    command,
                                    format!(
                                        "option `{arg}` must be one of: {}",
                                        describe_choices(choices)
                                    ),
                                ));
                            }
                            flags.push((arg.clone(), Some(value.clone())));
                            index += 2;
                            continue;
                        }
                        None => {
                            flags.push((arg.clone(), None));
                            index += 1;
                            continue;
                        }
                    },
                    None => {
                        return Err(command_error(
                            command,
                            format!("unknown option `{arg}` for `mint {}`", command.name),
                        ));
                    }
                }
            }
        }
        if positionals.len() >= command.arguments.len() {
            return Err(command_error(
                command,
                format!("unexpected argument `{arg}` for `mint {}`", command.name),
            ));
        }
        positionals.push(arg.clone());
        index += 1;
    }
    Ok(Parsed::Run { positionals, flags })
}

/// A missing positional argument, in the command's terms.
pub fn missing_argument(command: &CommandSpec) -> String {
    let Some(argument) = command
        .arguments
        .iter()
        .find(|argument| argument.name.starts_with('<'))
    else {
        return command_error(
            command,
            format!("`mint {}` takes an argument", command.name),
        );
    };
    command_error(
        command,
        format!(
            "`mint {}` needs one argument `{}`",
            command.name, argument.name
        ),
    )
}

/// Levenshtein distance, for "did you mean" (bounded: the lengths here are command words).
fn distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (row_index, a_char) in a.iter().enumerate() {
        let mut next = vec![row_index + 1];
        for (column, b_char) in b.iter().enumerate() {
            let substitute = row[column] + usize::from(a_char != b_char);
            let insert = row[column + 1].saturating_add(1);
            let delete = next[column].saturating_add(1);
            next.push(substitute.min(insert).min(delete));
        }
        row = next;
    }
    row[b.len()]
}

/// Up to two command names near `word`, only when the distance is small.
/// Never an instruction: the caller prints them as a possibility.
pub fn similar(word: &str) -> Vec<&'static str> {
    let mut candidates: Vec<(usize, &'static str)> = command_names()
        .map(|name| (distance(word, name), name))
        .filter(|(distance, name)| {
            *distance > 0 && *distance <= usize::from(word.len().min(name.len()) >= 6) + 1
        })
        .filter(|(distance, _)| *distance <= 2)
        .collect();
    candidates.sort_by_key(|(distance, name)| (*distance, *name));
    candidates.truncate(2);
    candidates.into_iter().map(|(_, name)| name).collect()
}

/// The error for an unknown top-level word. Exit code is the usage-error code.
pub fn unknown_command(word: &str) -> String {
    let suggestions = similar(word);
    let mut out = format!("error: unknown command `{word}`\n");
    if !suggestions.is_empty() {
        out.push_str(&format!(
            "a similar command exists: {} (this may not be what you meant)\n",
            suggestions.join(", ")
        ));
    }
    out.push_str("See `mint --help` for the list of commands.");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_overview_fits_in_80_columns_and_names_every_command() {
        let overview = overview();
        for line in overview.lines() {
            assert!(line.chars().count() <= 80, "too long: {line:?}");
        }
        for command in COMMANDS {
            assert!(
                overview.contains(command.name),
                "overview misses {}",
                command.name
            );
        }
        assert!(overview.contains(&format!("Mint {}", env!("CARGO_PKG_VERSION"))));
    }

    #[test]
    fn every_command_has_two_examples_and_help_exit_code() {
        for command in COMMANDS {
            assert!(
                command.examples.len() >= 2,
                "{}: fewer than two examples",
                command.name
            );
            assert!(
                command.exit_codes.iter().any(|(code, _)| *code == 0),
                "{}: no 0",
                command.name
            );
            assert!(
                command.exit_codes.iter().any(|(code, _)| *code == 3),
                "{}: no 3",
                command.name
            );
        }
    }

    #[test]
    fn every_command_help_fits_in_80_columns() {
        for command in COMMANDS {
            for line in command_help(command).lines() {
                assert!(
                    line.chars().count() <= 80,
                    "{}: too long: {line:?}",
                    command.name
                );
            }
        }
    }

    #[test]
    fn levenshtein_knows_chek_is_check() {
        assert_eq!(distance("chek", "check"), 1);
        assert_eq!(distance("frobnicate", "build"), 8);
        assert_eq!(similar("chek"), vec!["check"]);
        assert!(similar("frobnicate").is_empty());
    }

    #[test]
    fn a_dash_dash_makes_the_next_word_literal() {
        let command = spec("init").expect("init exists");
        let parsed = parse(command, &["--".to_owned(), "-name".to_owned()]).expect("parses");
        assert_eq!(parsed.positional(0), Some("-name"));
    }

    #[test]
    fn a_dash_word_is_an_unknown_option_not_a_path() {
        let command = spec("init").expect("init exists");
        let error = parse(command, &["--nope".to_owned()]).expect_err("not a path");
        assert!(error.contains("unknown option `--nope`"), "{error}");
        assert!(error.contains("usage: mint init"), "{error}");
    }

    #[test]
    fn a_help_flag_before_dash_dash_asks_for_help() {
        let command = spec("build").expect("build exists");
        let parsed = parse(
            command,
            &["--mode".to_owned(), "debug".to_owned(), "--help".to_owned()],
        );
        assert!(matches!(parsed, Ok(Parsed::Help)));
    }

    #[test]
    fn a_bad_value_names_the_flag_and_the_choices() {
        let command = spec("build").expect("build exists");
        let error =
            parse(command, &["--mode".to_owned(), "bogus".to_owned()]).expect_err("bogus mode");
        assert!(error.contains("--mode"), "{error}");
        assert!(error.contains("debug or release"), "{error}");
    }
}
