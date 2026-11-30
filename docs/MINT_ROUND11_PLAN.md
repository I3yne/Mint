# Round 11 plan: CLI help standard, `mint init` flag fix, AI-authorship notice, small backlog items

Short round. It fixes how the `mint` command line talks to people, and adds one visible notice. No new language features, no runtime changes.

Read first (you have no memory of earlier work): `docs/MINT_IMPLEMENTATION_PLAN.md` section 0 (operating rules), `docs/MINT_ROUND3_PLAN.md` section 0.2 (test conventions), the top of `docs/PROGRESS.md`, and `docs/MINT_DOCS_SITE_PLAN.md` (Decision 3: generated reference pages stay English in both locales).

Honesty rule applies to everything Mint prints and every doc you write: say what is known, label what is possible, never state a cause or a fix as fact when it is not.

## 0. Why

- `mint --help` prints one long usage line. It does not say what each command does.
- `mint init --help` reads `--help` as the project path and creates a directory named `--help`. Any unknown flag given to `init` may do the same.
- The owner wants the repository and the docs site to say plainly that the code was written by AI.

## 1. Spike first (before any design is fixed)

**S1. Can the sandbox install a CLI parser library?**
Try to add and build `clap` (or the smallest alternative) in a scratch copy, not in the real workspace. Earlier rounds could not reach crates.io from the sandbox. Record the exact result (command, error) in `docs/DECISIONS.md`. Also note `Cargo.lock` already lacks three optional packages (`borsh`, `bytes`, `cfg_aliases`), so CI runs without `--locked`; adding a dependency must not make that worse. If the library cannot be installed, or if it would change the output format of existing commands, write the parser by hand. A hand-written parser is acceptable only with tests for every case in section 3.

**S2. Inventory by reading source, not by running.**
Do not run `mint init` or any command with unknown arguments inside the repository or the home directory. Read `crates/mint-cli` and list, per command: accepted positionals, accepted flags, what the command does when given nothing, every exit code it can return and when, what it writes to stdout vs stderr, whether it reads `NO_COLOR`. Where behaviour must be observed, run it only inside `(mktemp -d)` and delete it afterwards. Write the result to `docs/CLI_BEHAVIOUR_BEFORE.md` (temporary working note, may be removed at the end of the round; its facts go into DECISIONS).

**S3. Who calls `mint`?**
Find every caller and what it depends on: `scripts/`, `.github/workflows/`, the Zed extension (`zed/`, how it starts `mint lsp`, with which arguments), the legacy VS Code extension (`extension/`), the docs site (generation scripts, `--check` modes, code samples in guides, both locales), README, `examples/`. For each, record the exact invocation and whether it parses output or exit codes. These are the compatibility contract for this round.

If S2 or S3 shows that something below would break a caller, change the design, not the caller, and log it.

## 2. Compatibility rules (hard)

- Existing successful invocations keep the same behaviour, same stdout, same exit code. This includes `mint lsp` as Zed starts it (stdio; no help or banner text may ever appear on stdout in lsp mode), `mint check --message-format json`, `mint build`, `mint schema`, `mint map`, `mint lints`, `mint explain`, `mint doctor`, `mint --version` (keep the current output text exactly).
- Known exit code: 3 = internal compiler error (panic audit, Round 5). All other codes are recorded from S2 into one table in the help text and in `docs/DECISIONS.md`. No exit code changes unless a decision entry says so and a test pins it.
- Any new exit code for "usage error" must be chosen after S2 shows which codes are already taken. Do not assume a number from memory.
- `vendor/` is never modified.
- Do not write facts about Roblox, Zed or VitePress from memory; read the installed tool or its docs.

## 3. CLI help standard (proposal; deviations need a DECISIONS entry)

One table in code describes every command: name, group, one-line summary, usage, arguments, options, examples, exit codes. The overview, per-command help, tests and the site reference page are all driven by that table, so they cannot drift.

1. `mint --help` and `mint -h`: grouped command list, one line per command, a line saying how to get help for one command, and the version. Stdout, exit 0, writes no files. Lines at most 80 columns (test).
2. `mint help` = same as `mint --help`. `mint help <command>` and `mint <command> --help` / `-h`: usage, arguments, options, 2 or more examples, exit codes of that command. Stdout, exit 0, writes no files.
3. `-h` / `--help` anywhere before a literal `--` shows help for the command and takes precedence over doing the work. Exception: `mint lsp` started by an editor passes no help flag, so its behaviour is untouched; `mint lsp --help` prints help instead of starting the server.
4. Unknown command: error on stderr, names the unknown word, points to `mint --help`, exits with the usage-error code, writes nothing. Unknown flag: same, plus the command it was given to. Missing or extra positional: same style.
5. "Did you mean": allowed only as a possibility, for example `a similar command exists: check (this may not be what you meant)`. Never auto-run it, never state it as the fix. Show at most one or two candidates, only when the edit distance is small; show none otherwise.
6. `mint init`: an argument starting with `-` is a flag, never a path. To create a directory whose name starts with `-`, the user writes `mint init -- -name`. Validation happens before the first file or directory is created (test: a failing invocation leaves the working directory byte-for-byte unchanged).
7. `mint` with nothing: record the current behaviour in S2, then show the overview. The exit code is decided in the DECISIONS entry (proposal: keep the current code if any caller relies on it, otherwise the usage-error code; stdout vs stderr follows from that). State the choice in the help text.
8. `NO_COLOR`: when set and non-empty, no ANSI escapes in help or errors (test). Colour is never used when stdout/stderr is not a terminal (verify it already behaves so; if not, record it rather than silently changing diagnostics output of other commands).
9. Consistent argument names across help text and docs: one name for the project directory argument (for example `<project-directory>`), one for the path `init` creates, flag spellings exactly as implemented (`--message-format`, `--deny-warnings`, ...). Rename only text, never the accepted syntax.
10. `--version` unchanged. `-V` may be added as an alias only if S3 shows nothing conflicts.

Tests: one test per numbered rule above, run against the real binary in a temp directory, plus characterization tests written in M1 that pin today's behaviour of every command in the S3 contract.

## 4. Milestones

**M0. Spikes S1 to S3.** Acceptance: results recorded in DECISIONS and `docs/CLI_BEHAVIOUR_BEFORE.md`; parser choice made with a stated reason; compatibility contract listed. Spike facts that contradict this plan override this plan; log it.

**M1. Characterization tests.** Acceptance: tests pin current stdout, stderr class and exit code for every command and every caller invocation from S3, and pass on unchanged code. Include a test that proves the `init --help` bug (directory `--help` is created in a temp dir); it is expected to flip in M2.

**M2. Parser and help system.** Acceptance: section 3 rules 1 to 10 each covered by a test; M1 tests still pass except the deliberate `init` flip; `mint lsp` start-up unchanged (existing lsp tests green, plus a test that stdout carries only protocol bytes); exit code table in help equals the table from S2; clippy gate (`-D clippy::unwrap_used -D clippy::expect_used`) clean; the panic audit allowlist unchanged unless a panic site genuinely moved.

**M3. Site and docs.** Acceptance: the CLI reference page is regenerated from the real `mint --help` / per-command help (English in both locales, Decision 3) and its `--check` mode passes; `scripts/check-site.sh` passes with a freshly built `target/debug/mint`; any guide or README text that quoted the old usage line or `mint init --help` is updated (both locales; Thai edits follow the `reviewed` convention in `docs/MINT_DOCS_SITE_PLAN.md`: a Thai page you edit is not claimed as owner-reviewed until the owner rereads it; list those pages in the closeout); every `.mint` code block still compiles in the harness.

**M4. AI-authorship notice.** Requirement from the owner: the README and the docs site must say, visibly and not hidden, that all the code was written by AI.
- Draft English wording (owner may change it): "All of the code in this project was written by AI coding agents, working under the direction of the owner (I3nyx). It is published as-is, with no support promised." Do not name a specific model or vendor (not recorded anywhere; do not guess). Do not claim the owner reviewed every line; the owner tests the project in Roblox Studio and Zed.
- Thai wording: write a natural Thai equivalent with the same meaning. Mark it for the owner to read.
- README: directly under the title, before any other section, as a quoted block.
- Docs site: on the home page of both locales near the top, and on the first page of the guide in both locales. Also site-wide (every page, for example through navigation, footer or a layout slot) if and only if you confirm in the installed VitePress 1.6.4 source or docs that the mechanism shows on pages that have a sidebar; if you cannot confirm it, do not claim it, and put the notice at the top of the guide index and of the "what is Mint" page instead. Log which you did.
- Guard: add one cheap check to the existing gate that fails if the README or the built home page of either locale lost the notice, so it is not removed by accident.
- Acceptance: README and both built home pages contain the notice (checked by the new guard); wording sits in one place in the site source if VitePress allows sharing text, otherwise each copy is listed in PROGRESS.

**M5. Small backlog items (only these).**
- Backlog (a): done by M2.
- Backlog (b): `scripts/check-site.sh` must not use a stale `target/debug/mint`. Make it build `mint-cli` first or fail with a clear message when the binary is older than the sources (choose one, log why).
- Backlog (c): audit the three other compiler sites that share the invariant text of the replica-write panic fixed in Round 9. Acceptance: for each site, a note saying whether user input can reach it. If reachable, turn it into a normal diagnostic with a test; if you cannot decide, list it as unknown. No refactoring.
- Nothing else is added. If time is short, M5 (c) is the first thing to drop; log it.

## 5. Deferred / simplified

Not in this round: backlog (d) release-mode silence of remote-handler and `Net.Violation` errors (needs Studio), (e) flaky-test hardening, (f) `mint lsp` speed on very large projects and compiler complexity, (g) `Cargo.lock` optional packages (needs crates.io; revisit only if S1 shows the sandbox can reach it), (h) editor gaps, (i) recorded language limits D109 to D119. Shell completion scripts, man pages, `--color` flags, config-file defaults for the CLI, and translating help text are not part of this round. The CLI reference stays English in both locales.

## 6. Owner checks (cannot be verified headless; unrun until the owner reports)

After merge, on the owner's machine, with `cargo install --path crates/mint-cli --locked` done first. Report as `R11-xx: pass/fail/partial` with the exact output.
1. `mint --help` is readable and each command has a one-line description.
2. `mint help check` and `mint check --help` show usage, options, examples, exit codes.
3. In a throwaway directory: `cd (mktemp -d); mint init --help; ls -A` shows help and an empty directory. Then `mint init --nope; ls -A` shows an error and an empty directory.
4. `env NO_COLOR=1 mint --help | cat -v` has no `^[[` sequences.
5. Zed still starts `mint lsp` on a `.mint` file (diagnostics or hover appear), and the legacy VS Code extension is not required to be checked unless the owner uses it.
6. README on GitHub and the site (`/` and `/th/`) show the AI notice near the top; the Thai wording reads correctly. Thai pages edited this round are listed in the closeout and are not yet marked reviewed.
7. Optional, unreported from earlier rounds: site search (English and Thai), dark mode, mobile, copy buttons.

## 7. Process

New branch and new PR. Sub-checklist per milestone in `docs/PROGRESS.md`; targeted tests between steps; one full gate (`bash scripts/check-all.sh`) per milestone; commit and push after every step. This round touches code: **do not merge**; stop when CI is green and report. Merge later by the owner with a merge commit only (never squash or rebase; `zed/extension.toml` names the grammar by commit).

Closeout message sections: Summary by milestone; S1 to S3 findings; exit code table; list of callers checked and how; compatibility evidence (M1 tests still green); what could not be verified; Thai pages edited; owner checks R11-01..; deviations from this plan.
