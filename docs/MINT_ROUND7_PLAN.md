# Round 7 plan: Zed extension for Mint

Scope: a Zed extension in this repo that gives `.mint` files syntax highlighting, outline, brackets, indentation, and connects Zed to `mint lsp` (Round 6). Almost everything is provable headlessly (grammar corpus tests, highlight tests, manifest validation, Rust unit tests). What only Zed can show becomes one short self-reporting owner sitting at the end (section M5), same philosophy as the Studio probes.
Rules: `docs/MINT_IMPLEMENTATION_PLAN.md` section 0 and `docs/MINT_ROUND3_PLAN.md` section 0.2 apply in full. The owner is moving from VS Code to Zed (VS Code was too slow). The VS Code extension stays as legacy and is not touched.

Out of scope: publishing to the Zed extension registry (personal tool; see M6 note), shipping or auto-downloading a `mint` binary (release engineering is a non-goal), Mint completion beyond what `mint lsp` already does, themes, snippets, debugger/MCP features, the runtime strictness work (now Round 8).

Facts taken from Zed's published docs (re-verify in M0, do not rely on this summary for exact keys):
- An extension is a Git repo with `extension.toml`; languages live in `languages/<name>/` with `config.toml` plus Tree-sitter query files (`highlights.scm` and others); grammars are registered in `extension.toml` with a repository and a commit; a `file://` repository URL works for local development.
- Language servers need Rust code (a crate implementing the `Extension` trait from `zed_extension_api`, compiled to WebAssembly with the `wasm32-wasip2` target) and a `[language_servers.<id>]` entry; extensions with grammars need wasi-sdk to build the parser.
- Extensions must not ship the language server; they check the user's environment or download it.
- Local testing is "Install Dev Extension"; `zed --foreground` forwards the extension's stdout/stderr.

## M0 Spike (do first, riskiest assumptions)

1. Toolchain reachability in the sandbox: `wasm32-wasip2` target, wasi-sdk, a `tree-sitter` CLI (npm or cargo), the `zed_extension_api` crate. For each: reachable or not. Decide what can be built here and what becomes an owner step. Do not assume network access; test it.
2. Grammar approach, decided with evidence: (a) start from an existing MIT Luau Tree-sitter grammar and add Mint constructs, keeping its license file; or (b) write a Mint grammar from scratch. Prototype enough of the chosen one to measure how many `.mint` files in `examples/` and the compiler fixtures parse without ERROR nodes. Record the decision and the license in DECISIONS.md.
3. Read the `zed_extension_api` source that was actually fetched and record in PROGRESS.md the exact trait methods and types needed to (a) return the command for the language server, (b) pass settings or initialization options. Write signatures from the source, never from memory.
4. Where the grammar can live: in a subdirectory of this repo, or needing its own repository. Find out from the docs and record how `file://` plus commit works for a grammar inside this repo.

Acceptance: spike note in PROGRESS.md with reachability table, grammar decision, API signatures, grammar location decision.

## M1 Grammar and corpus

1. Grammar derived from `docs/LANGUAGE.md` and the real lexer/parser, not from memory. Cover every construct the compiler accepts: class file layout, `var`/`func`, signals, `on` handlers, decorators (`@remote`, `@replicated`, `@component`, `@bind`, `@pool`-style ones that exist), `extends`, `use`, `requires`, `has`, `delegates`, `interface`/`implements`, enum/struct/`match`, `is`, owned fields, plus all of Luau's expression and statement syntax.
2. Tree-sitter corpus tests per construct.
3. Differential check: every `.mint` file that the compiler accepts (examples, fixtures, golden inputs) must parse with zero ERROR and zero MISSING nodes. Put the file list in a test script, not in prose.
4. Negative check: invalid files produce ERROR nodes and never hang or crash the parser; keep a small set of broken inputs (include the `clName` typo case from Round 5).

Acceptance: corpus passes; differential check passes on the whole accepted set; negative set passes; generated parser is not committed unless Zed requires it (decide and log).

## M2 Queries

1. `highlights.scm` (keywords, decorators, class and func names, types as written, signals, strings, comments, numbers, operators), `brackets.scm`, `indents.scm`, `outline.scm` (class, funcs, vars, signals, `@replicated` fields). Add other query files only if they are cheap and correct.
2. Highlight tests using Tree-sitter's highlight-test format with assertions for each capture group; outline test over an example file.
3. Capture names must be ones Zed documents; check them against the fetched docs and list any that are not confirmed under Deferred.

Acceptance: highlight tests pass; every Mint keyword and decorator in the language reference is highlighted by at least one assertion.

## M3 Manifest and language config

1. `extension.toml` (id must not contain the words "zed" or "extension"; version, schema_version, authors from the repo owner, repository, license consistent with the repo), grammar registration per M0 decision, `[language_servers.*]` entry.
2. `languages/mint/config.toml`: name, grammar, `path_suffixes = ["mint"]`, Luau-style line comments, brackets, word characters, tab size per the repo's style.
3. A test that parses both TOML files and checks required keys against the documented ones, so a typo fails in the gate instead of in Zed.

Acceptance: manifest test passes; the files match the docs fetched in M0.

## M4 Rust glue for `mint lsp`

1. Crate (cdylib) with `zed_extension_api`. Keep the decision logic in plain functions that unit tests can call without Zed: find `mint` on the user's PATH via the worktree, build the command (`mint lsp`), build the error text when it is missing (install hint: `cargo install --path crates/mint-cli --locked`).
2. Settings pass-through (luau-lsp path or flags, if the API allows, per M0 signatures) mapped to what `mint lsp` already reads from `mint.config`; do not invent new config keys silently, log any new one in DECISIONS.md.
3. No bundled binary, no downloader.
4. Build to `wasm32-wasip2` if M0 says the sandbox can; otherwise `cargo check` on the host for the logic crate and list the wasm build as an owner step in `docs/ZED.md`. Add the build to the existing CI workflow when it works there.

Acceptance: unit tests for command, missing-binary error and settings mapping; wasm build green in CI or listed as unrun with the exact command.

## M5 Docs and the Zed sitting

1. `docs/ZED.md`: prerequisites (`mint` on PATH, `luau-lsp` installed, run `mint build` once so `out/` exists for type errors, per `docs/LSP.md`), how to install the dev extension, how to read logs (`zed --foreground`), known limits, a pointer to `docs/LSP.md`. Mark the VS Code extension legacy in README and GETTING_STARTED.
2. The sitting: a checklist Z01..Z10 the owner runs once, shell in fish syntax, each item with the exact action, the expected observation, and what to paste back. At least: highlighting on three files (a class, a System, a replicated class); outline; typo like `clName` shows a Mint diagnostic with the "possible causes" text; a type error from luau-lsp maps to the `.mint` line; hover in a function body; go-to-definition across files; a missing `mint` binary shows the install hint; a missing `luau-lsp` degrades with one message; a project with 2+ errors; editing an unsaved buffer updates diagnostics. Report format: `Z##: pass/fail/partial`, Zed version, OS, exact output, errors.
3. Everything in the sitting is marked unrun until the owner fills it in.

Acceptance: `docs/ZED.md` exists; checklist exists with expected observations; nothing in it is claimed verified.

## M6 Wrap-up

1. Gate green (`scripts/check-all.sh`) and CI green including the new grammar and manifest tests.
2. Publishing to Zed's registry is not part of this round. If the owner wants it later, note in `docs/ZED.md` what the docs require (an accepted license, a pull request to the registry repo, no bundled language server) and nothing more.
3. PROGRESS.md resume point set to "Round 7 closed; Zed sitting unrun by owner" and runtime strictness (old Round 7) recorded as Round 8, with the reserved lint stage `runtime` unchanged.

## Deferred / simplified (agent fills in)

List what was not done and why. A blocker never skips a milestone: reorder or simplify and log it.

## Final report (at most)

Milestones done and not done; Deferred list; the M0 reachability table and grammar decision; the differential-check counts (files parsed, failures); what passed only headlessly; what the owner must run by hand (fish syntax, at most 20 lines).
