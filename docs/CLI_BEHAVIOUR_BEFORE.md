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

## Observations (built binary, temp dir; 2026-11-30; `Mint 0.1.0`)

Run in a `mktemp -d` directory, never in the repository (the binary is `target/debug/mint` of this tree; `NO_COLOR` set where piped):

| # | Command | Observed |
|---|---|---|
| 1 | `mint` (nothing) | exit 2, the long pipe-separated `usage:` line on stderr, nothing on stdout, nothing created |
| 2 | `mint --definitely-not-a-command` | exit 2, the same line on stderr |
| 3 | `mint help` | exit 2, the same line (unknown command) |
| 4 | `mint init --help` (temp dir) | exit 0, `Initialized Mint project in --help`; a directory `--help` with the project files is created |
| 5 | `mint init --nope` (temp dir) | exit 0, same shape; a directory `--nope` is created |
| 6 | `mint doctor --help` | exit 2, `--help: No such file or directory (os error 2)` on stderr, nothing created (doctor does not write) |
| 7 | `mint check --help` | exit 2, `usage: mint check [project-directory] [--message-format human|json] [--deny-warnings]` |
| 8 | `mint build --help` | exit 2, `usage: mint build [project-directory] [--target roblox|lune] [--mode debug|release] [--deny-warnings] [--verbose]` (as printed; no truncation by the program) |
| 9 | `mint schema --help` | exit 2, `--help: No such file or directory (os error 2)` |
| 10 | `mint explain --help` | exit 2, `unknown diagnostic code '--help'; see docs/ERRORS.md` |
| 11 | `mint lints --help` | exit 2, `usage: mint lints [project-directory] [--message-format human|json]` |
| 12 | `mint map --help` | exit 2, `expected <out-file>:<line>[:<col>]` |
| 13 | `mint lsp --help` | exit 2, `usage: mint lsp [--stdio]` |
| 14 | `mint --version`, `mint -V` | `Mint 0.1.0` on stdout, exit 0 |
| 15 | diagnostics piped | no ANSI escapes (neither with nor without `NO_COLOR=1`); `CLICOLOR_FORCE=1` makes them coloured; matches `use_color` as read |
| 16 | `mint explain --nope` | exit 2, `unknown diagnostic code '--nope'; see docs/ERRORS.md` |
| 17 | `mint build --mode bogus` | exit 2, `--mode must be debug or release` |
| 18 | `mint build --definitely-not-a-dir` | exit 2, the `usage: mint build …` line (a `-`-prefixed word is never a path) |
| 19 | `mint -h` | exit 2, the long `usage:` line (top level) |

## Callers and the compatibility contract (S3)

From reading `scripts/`, `.github/workflows/`, the two editors, the site, the README and the examples. "Parses" names what each caller depends on.

1. **Zed** (`zed/src/logic.rs`): starts `mint lsp` with arguments `["lsp"]` (`default_arguments`), resolved from `lsp.mint-lsp.binary.path` on PATH otherwise; the user's `binary.arguments` replace that default. Never passes help flags. Relies on: stdio is the only transport; stdout carries protocol bytes and nothing else, ever.
2. **Legacy VS Code** (`extension/src/extension.ts`):
   - `mint schema <file>` (and `--stdin --tolerant` for unsaved buffers, buffer text on stdin) → completions/definition index. Reads stdout as JSON. Exit `0` = use it; any other exit = the feature silently turns off (`undefined`).
   - `mint check <root> --message-format json` → diagnostics. Parses stdout as JSON. Exit `0` or `1` = continue; exit `> 1` = throws (`mint check exited <code>`).
   - `mint build <root> [--watch]` → a VS Code task (`ProcessExecution`); output is shown to the user; nothing is parsed.
3. **Cargo tests** (`crates/mint-cli/tests/lsp_session.rs`): `mint lsp --bogus` → exit `2`, stdout empty, stderr contains `usage: mint lsp`. All `lsp_*` tests spawn `env!("CARGO_BIN_EXE_mint")` with `lsp` and speak stdio JSON-RPC.
4. **`crates/mint-cli/tests/lints_cli.rs`**: `mint lints --bogus`, `mint lints . extra`, `mint lints --message-format xml` → exit `2`, stderr contains `usage: mint lints`. Also pins `mint lints`/`--message-format json` output (codes, levels) as part of that test file.
5. **`scripts/check-r9-lints.sh`**: `mint lints` (human) — every runtime lint (MINT21xx) listed exactly once on one line with its name, `runtime` and its level; `mint lints --message-format json` — JSON whose rows carry `code`, `stage`, `level`, `default`; `mint explain MINT2101..14` — text contains "A release build", "possible causes", "category".
6. **`scripts/check-r9-studio.sh`**: `mint check` — stderr/stdout carries `error[Luau.TypeError]: Value of type 'ProbeTicker?' could be nil`, `src/ProbeTicker.mint:<line>:17`, exactly one `^error\[` line, and no `^warning\[` line. The diagnostics format (line starts with `error[...]`, `file:line:col`) is load-bearing.
7. **`scripts/site_gen.py`** (generated reference/cli page): `mint --definitely-not-a-command` — first stderr line starts with `usage: `; `mint <cmd> --no-such-flag extra` — first stderr line starts with `usage: mint <cmd>`; exit code of that invocation is printed into the page; `mint --version`. **This generator was rewritten in M2** (pulled forward, because the gate runs the site checks on the new binary) to consume the new help output.
8. **`scripts/site_snippets.py` / `site_firstrun.py`**: `mint init <dir>` and `mint build <dir> --mode release|debug` in temp dirs; exit code 0 expected; failure prints the compiler's output.
9. **`scripts/zed_check.py`**: `mint schema <file.mint>` per `.mint` file; exit `0`, or the file is in `COMPILER_REJECTS` with the code text in the output.
10. **`scripts/zed-sitting.py`**: `mint lsp` spawned as a minimal LSP stdio client; `mint build <dir>` exit code reported to the owner.
11. **`scripts/measure-analyzer.sh`**: `mint check`; prints the exit code; no parsing.
12. **README and examples** (documentation): `mint doctor`, `mint init <dir>`, `mint build [.] [--watch] [--mode release]`, `mint check`, `mint map`, `mint explain MINT0311`, `mint lints`, `mint schema --stdin --tolerant`, `mint lsp`. README's "Command line" section lists eight forms.
13. **CI** (`.github/workflows/ci.yml`): `cargo build -p mint-cli` then `cargo test --workspace --lib --bins --tests` (the `lsp_*` sessions run against the fresh binary); the **Docs site** job runs `scripts/check-site.sh`.

Hard contract kept through this round: exit codes `0`/`1`/`2`/`3` and their meanings; `error[…]`/`warning[…]` line format; the JSON of `--message-format json`; `mint lints` and `mint explain` output content; `mint --version` exact text; `mint lsp` stdio-only with no non-protocol bytes on stdout; the two `usage: mint …` substrings that tests 3–4 and the site generator (7) look for (kept as the middle line of the new usage-error message).
