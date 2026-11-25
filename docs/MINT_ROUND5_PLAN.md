# Round 5 plan: pipeline refactor, honest diagnostics, lint registry

Scope: compile-time only. Everything here is provable with `cargo test`, golden fixtures and Lune. No Studio sitting.
Rules: `docs/MINT_IMPLEMENTATION_PLAN.md` section 0 (operating rules) and `docs/MINT_ROUND3_PLAN.md` section 0.2 (test conventions) apply in full.

Out of scope: LSP (Round 6), runtime strictness and Studio error rendering (Round 7), Zed extension (Round 8), type checking (stays with luau-lsp, decision D-new-1), release engineering, DataStore, UI framework.

## 0. Decisions to record in DECISIONS.md before coding

- D-new-1: "type strict" is luau-lsp's job. Mint forwards flags, maps positions back through the source map, and adds Mint-only lints (`requires`, `@replicated`, `@bind`, ...). No Mint type checker.
- D-new-2: Honesty rule. Every diagnostic has `certainty`: `definite | probable | possible`. A concrete `help` fix is allowed only when `definite`. `probable`/`possible` render as "possible causes, check yourself", never as an instruction.
- D-new-3: Lint levels `allow | warn | deny | forbid`. `forbid` cannot be lowered by config or inline.

## M0 Spike and safety net (do first)

Riskiest assumption: the build pipeline can be split into stages without changing any output.

1. Verify the external review's claims against the repo and record real numbers in PROGRESS.md: length of `build_report_with_mode()`, size of `build.rs` and `codegen.rs`, count of non-test `unwrap`/`expect`, whether CI config exists. Do not trust the numbers in the review.
2. Capture a byte-for-byte snapshot of `out/` for every example, fixture and golden test, plus the JSON from `mint schema`. This is the regression oracle for M1 to M3.
3. Spike for M3: list which pipeline stages can continue after an earlier stage reports an error and which cannot (data dependency). Write the result as a table.

Acceptance: snapshot test command exists and passes on `main`; the table exists.

## M1 Split `build.rs` into stages

1. Stage modules (names indicative): discover, validate, remote_ir, replication_ir, emit_classes, emit_project, persist. Each stage takes explicit input and returns explicit output plus diagnostics.
2. One `RequireResolver` that knows side, target and rojo, replacing the repeated `if let Some(rojo)` blocks (object, pool, maid, signal, scheduler, schedule, mint, binding).
3. Remove inner closures and boolean vectors from the orchestration function; it should only call stages in order.
4. Split `codegen.rs` into submodules by feature only if it can be done without behavior change; otherwise list under Deferred.

Acceptance: snapshot from M0 is byte-identical; `build_report_with_mode` is short enough to read on one screen; each stage has at least one direct unit test.

## M2 Panic audit

1. Inventory every non-test `unwrap`/`expect`/indexing panic, classify: invariant (keep, with a message naming the invariant) or input-dependent (convert).
2. Input-dependent ones become diagnostics with a code in `ERRORS.md` and a fixture.
3. Enable `clippy::unwrap_used` and `clippy::expect_used` for non-test code with an explicit allowlist file listing each kept site and why.
4. Add malformed-project tests (empty file, BOM only, invalid UTF-8, CRLF mix, huge line, unterminated constructs, duplicate classes, symlink cases): result must be a diagnostic, never a panic.

Acceptance: gate green with the lints on; every kept site documented; malformed-project suite passes.

## M3 Collect-all diagnostics

1. Using the M0 table, let independent stages keep going after errors and gather all diagnostics before stopping. Emit nothing if any error exists (keep current no-half-output rule).
2. Suppress cascades: a diagnostic caused by an earlier error in the same span is dropped or marked `follows from <code>`.
3. Stable ordering (file, line, column, code) and de-duplication.
4. Flag: `mint build --keep-going` or default on, decided and logged by the agent; either way document it.

Acceptance: a fixture project with 5 independent errors across 3 files reports all 5 in one run; a fixture with a cascade reports only the root cause; no output files written.

## M4 Certainty and applicability

1. Add `certainty` (definite/probable/possible) and `applicability` for fixes (machine_applicable / maybe_incorrect / none) to the diagnostic type and to the JSON schema (bump schema version, log in DECISIONS.md).
2. Audit every existing code in `ERRORS.md`; assign certainty and decide whether its `help` is a real fix. Downgrade any over-confident help text to a "possible causes" list.
3. Rule enforced by a test: a diagnostic with a direct-fix `help` must be `definite`; a diagnostic that is not `definite` must not contain an imperative fix.
4. `mint explain <code>` shows certainty and the reasoning for it.

Acceptance: every code in the catalog has certainty; the rule test passes; fixtures for each code still pass.

## M5 Lint registry and levels

1. Registry entry: `code`, `name`, `category`, `stage` (`save | compile | post-compile`; `runtime` reserved for Round 7), default level, one-line rationale.
2. Categories to start with: type, memory, syntax, lifecycle, network, performance, compat, project. Categories may be empty. Do not invent lints to fill them: migrate existing warnings (for example MINT1215) and add a new lint only when it comes from a real, documented limit (D109 to D119).
3. Config in `mint.config`: level per lint, per category, or per preset (`relaxed | default | strict`); `forbid` is not overridable. Unknown lint or category is an error with a "did you mean" suggestion. Inline `allow` for one line or item, with a required reason string.
4. `mint lints` lists the registry; `mint explain <code>` works for lints too.
5. `type` category: only forwards/sets luau-lsp flags and holds Mint-only lints; document that luau-lsp does the checking.

Acceptance: fixture per level behavior; `forbid` test; unknown-key test with suggestion; preset test; registry is the single source for `ERRORS.md` lint entries (generated or test-checked).

## M6 Rust-style rendering

1. Human renderer: code, message, file:line:col, source snippet with the offending span underlined, secondary labels, `help`/`note`; works on `.mint` lines through the source map; no-color mode and `NO_COLOR` respected.
2. Honest rendering of `possible`/`probable`: show "possible causes" as a list and "check yourself", never one confident fix.
3. `--message-format json` with the schema from M4, versioned.
4. Golden tests for human output (no color) and JSON.

Acceptance: golden fixtures for definite, probable and possible diagnostics; multi-error output from M3 renders in one pass.

## M7 CI and property tests

1. GitHub Actions: `cargo fmt --check`, `clippy -D warnings`, `cargo test`, on Linux and Windows. Keep it small; no release artifacts, no semver (non-goal).
2. Property tests (proptest or equivalent) over generated `.mint` inputs: output re-parses with the project's Luau parser; line count preserved where promised; source map round-trips; compiling twice is idempotent.
3. Any real bug found goes to a fixture with a code and a negative control.

Acceptance: workflow file present and its commands pass locally; property tests run inside the gate within a bounded time.

## Deferred / simplified (agent fills in)

List anything not done here, with the reason. A blocker never skips a milestone: reorder or simplify and log it.

## Final report (at most)

Milestones done and not done; Deferred list; real numbers from M0; what passed only headlessly. No Studio sitting for this round.
