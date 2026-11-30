# CLI behaviour before Round 11 (working note)

Temporary note for Round 11. Its facts move to `docs/DECISIONS.md` (D180) at the end of the round; this file may be removed then. Two kinds of statements appear below:

- **read**: taken from `crates/mint-cli/src/` and `crates/mint-core/src/render.rs` without running anything.
- **observed**: run in a `mktemp -d` directory with the compiler built from this tree (`cargo build -p mint-cli --locked`). Nothing was run in the repository or the home directory.

## Commands and their interfaces (read)

Everything lowers to `ExitCode` in `main`: `0` success; `1` a project diagnostic was reported (or warnings with `--deny-warnings`); `2` a usage error or a non-diagnostic problem (an unreadable file, a missing tool); `3` an internal compiler error (a panic; the hook prints "mint: internal compiler error: …" and the location).

`mint <command> …` — argument parsing lives in `main.rs` per command; `From<String> for CliError` yields code 2, `CliError::diagnostic` yields code 1, `CliError::diagnostic(String::new())` (the deny-warnings path) prints nothing and yields code 1.

| Command | Positional(s) | Flags | With nothing | Exit codes | stdout vs stderr |
|---|---|---|---|---|---|
| `init [path]` | `[path]` (default `.`) | none | nothing; default path used | 0 ok; 2 usage (extra arg) or write failure | creates files; prints `Initialized Mint project in <path>` on stdout; problems on stderr |
| `doctor [project-directory]` | `[project-directory]` (default `.`) | none | canonicalise `.`, load `mint.config`, print tool versions | 0 all ready; 2 config/canonicalise failure, tool missing/mismatched version (message lists all problems) | tool lines and final line on stdout; config warnings on stderr |
| `check [project-directory] [--message-format human\|json] [--deny-warnings]` | `[project-directory]` (default `.`) | `--message-format human\|json` (default human; anything else is a usage error), `--deny-warnings` | check `.` | 0 no findings; 1 build errors or analyzer errors/warnings with deny (build errors render the diagnostics then `Err(String::new())`, so exit 1 with nothing extra printed by main); 2 config/tool failure (rojo missing/failed, config unreadable — message printed) | diagnostics render human (stderr, colored when stderr is a terminal) or JSON (stdout); `note:` for missing strict `.luaurc` on stderr |
| `build [project-directory] [--target roblox\|lune] [--mode debug\|release] [--deny-warnings] [--verbose] [--watch]` | `[project-directory]` (default `.`) | `--target` (roblox default), `--mode` (overrides `mint.config` `mode`), `--deny-warnings`, `--verbose`, `--watch` | build `.` | 0 ok; 1 build errors or deny-warnings; 2 usage (`--target`/`--mode` value wrong, unknown flag, extra positional) | `Compiled …`, per-file paths and `Built N file(s).` on stdout; diagnostics/warnings and the strict-luaurc `note:` on stderr |
| `map <out-file>:<line>[:<col>]` | one argument `<out-file>:<line>[:<col>]` | none | `usage:` error | 0 ok; 2 wrong locating format, unparseable line/column, unreadable/missing source map, output outside `out/`, version ≠ 1, location outside the generated file | prints `<source>:<line>:<column>` on stdout |
| `schema <file.mint> [--stdin] [--tolerant]` | one file | `--stdin`, `--tolerant` | `usage:` error | 0 ok; 1 project diagnostics (rendered); 2 non-diagnostic problems (not UTF-8, stdin unreadable, path has no file name, config/plugin load error without tolerant, unknown code) | prints JSON on stdout; nothing else |
| `lints [project-directory] [--message-format human\|json]` | `[project-directory]` (default `.`) | `--message-format human\|json` (default human) | lints of `.` | 0 ok; 2 unknown flag/extra arg/config failure | `human` text or JSON on stdout |
| `explain <code>` | one code | none | `usage:` error | 0 ok; 2 unknown code (`unknown diagnostic code '<code>'; see docs/ERRORS.md`) | the catalog entry on stdout |
| `lsp [--stdio]` | none | `--stdio` (accepted, ignored: stdio is the only transport) | starts the server | 0 clean shutdown; 1 protocol/internal failure at start (message on stderr); 2 any other argument | stdout carries protocol bytes only |
| `--version`, `-V` | none | none | prints `Mint <version>` | 0 | `Mint <version>` on stdout |
| (none) / unknown command | — | — | the long `usage: …` line on stderr | 2 | stderr only |

`-V` exists already (`Some("--version" | "-V")`), so no alias is added for it.

`--help` / `-h` are **not** recognised by any command today: every `--help` is parsed as either a positional (`init`, `doctor`, `map` — where `--help` becomes the path/location) or an unknown flag (`check`, `build`, `lints`, `schema`, `explain`, `lsp`), or as an unknown command (`mint --help` at the top level). `mint help` likewise falls into the unknown-command arm.

## Argument parsing per command (read)

- `init`: `root = args.next().unwrap_or(".")`; a second argument (including any `--flag`, e.g. `--help`, `--nope`) is *not* what creates the bug — the first argument is taken verbatim as the path, so `--help` and `--nope` become directory names created in the current directory. An extra argument yields the `usage:` error. Validation (refuse to overwrite) happens only after `create_dir_all`, and only against what would be written; nothing validates that `path` looks like a directory name before creating it.
- `check` / `build`: `--message-format`, `--deny-warnings` (check); `--watch`, `--verbose`, `--deny-warnings`, `--mode`, `--target` (build); one positional at most (a second positional or any `-`-prefixed argument is the `usage:` error). `--mode`/`--target` with a missing or unknown value are usage errors that name the flag.
- `schema`: first argument is the file, *including* when it starts with `-`; `--stdin` and `--tolerant` are the only accepted flags and are only recognised *after* the file argument. Any other later argument is the `usage:` error.
- `map`: exactly one argument, `rsplit_once(':')` split; a missing line/column segment is a usage error naming what is expected.
- `lints`: same shape as `check` (one positional, `--message-format`).
- `explain`: exactly one argument, the code.
- `lsp`: `args.any(|arg| arg != "--stdio")` — any argument other than `--stdio` (including `--help`) is the usage error; `--stdio` changes nothing.
- top level: anything unknown — including `--help`, `-h`, `help`, `--definitely-not-a-command` — falls into the final arm, which is one long pipe-separated `usage:` line on stderr, exit 2.

## What the environment changes (read)

`mint_core::render::use_color(is_terminal, env)` (used by diagnostics and by `summary`):
`NO_COLOR` set and non-empty forces colour off; `CLICOLOR_FORCE` set to a non-`0` value forces colour on; otherwise colour only when stderr is a terminal and (`TERM` unset or ≠ `dumb`). Diagnostics are printed on stderr; `mint lints`/`mint explain`/`mint schema` JSON and other stdout payloads never carry ANSI escapes from these paths. Help text does not exist today.

## Observations to confirm with the built binary (in a temp dir)

All of the following are source-read but will be observed once `target/debug/mint` exists; results land in D180 as the exit-code table:

1. `mint` with no arguments → exit 2, the long `usage:` line on stderr, nothing on stdout, nothing created.
2. `mint --definitely-not-a-command` → same line, exit 2.
3. `mint help` → same (unknown command arm), exit 2.
4. `mint init --help` (in a temp dir) → creates and fills a directory named `--help`, exit 0.
5. `mint init --nope` (in a temp dir) → same, a directory named `--nope`.
6. `mint doctor --help` → canonicalise fails on a path named `--help`; message `--help: …` on stderr, exit 2, nothing created.
7. `mint check --help` → `usage:` error, exit 2.
8. `mint build --help` → `usage:` error, exit 2.
9. `mint schema --help` → tries to read a file named `--help`; `--help: No such file or directory` (or similar) on stderr, exit 2.
10. `mint explain --help` → `unknown diagnostic code '--help'; see docs/ERRORS.md` on stderr, exit 2.
11. `mint lints --help` → `usage:` error, exit 2.
12. `mint map --help` → `expected <out-file>:<line>[:<col>]`, exit 2.
13. `mint lsp --help` → `usage: mint lsp [--stdio]`, exit 2.
14. `mint --version` and `mint -V` → `Mint 0.1.0` on stdout, exit 0.
15. `NO_COLOR=1` is honoured by diagnostics output when stderr is not a terminal (verification: colour only ever appears when `is_terminal` is true and `NO_COLOR`/`TERM` allow it).
