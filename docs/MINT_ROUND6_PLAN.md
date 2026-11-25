# Round 6 plan: Mint language server (LSP)

Scope: an editor-agnostic LSP server over stdio, shipped as a subcommand of the existing CLI (`mint lsp`). Compile-time only; provable with `cargo test` and scripted LSP sessions. No Studio sitting.
Rules: `docs/MINT_IMPLEMENTATION_PLAN.md` section 0 and `docs/MINT_ROUND3_PLAN.md` section 0.2 apply in full. Round 5 decisions D-new-1 to D-new-3 apply (luau-lsp does type checking; certainty rule; lint levels).

Out of scope: the Zed extension (Round 8), a Mint type checker, a formatter, completion that Mint computes itself, changes to the VS Code extension (legacy, untouched), runtime strictness (Round 7).

The owner is moving to Zed because VS Code was too slow on their machine, and RAM is small. Latency and memory of the server are first-class concerns: measure them (idle vs loaded), report numbers, do not invent budgets.

## M0 Spike (do first, riskiest assumptions)

1. Dependencies: can the sandbox fetch an LSP crate set (`lsp-server` + `lsp-types`, or `tower-lsp`)? If not, can a minimal hand-written JSON-RPC over stdio (Content-Length framing, `serde_json`) cover initialize, text sync, diagnostics, hover, definition, shutdown? Decide and log it. Prefer the smaller dependency footprint. Do not assume crates.io is reachable; test it.
2. In-memory overlay: given a project, replace one file's text with an unsaved buffer and get that file's Mint diagnostics without writing anything to disk. Measure time on `examples/arena` and on a generated project from the Round 5 property generator (1k classes). Report numbers.
3. Source map direction: confirm whether the source map maps both `.mint` to generated `.luau` and back, at column level, and list the spans that map nowhere (generated prologue, descriptors). The luau-lsp proxy depends on this.
4. Is luau-lsp available in the sandbox (setup-tools)? If not, the proxy tests use a scripted stand-in and the real run is listed as unrun for the owner.

Acceptance: a spike note in PROGRESS.md with the three measurements and the decisions; the dependency decision in DECISIONS.md.

## M1 Session API (prerequisite for incremental work)

`compile_project` is one function of about 3,170 lines (M1.4 of Round 5 was deferred). Do only the minimum split needed for a `Session`: holds the project index and per-file results, accepts file-text overlays, recompiles the changed file and its dependents, never writes output unless asked.

1. Add `Session` over the existing stages without changing batch output.
2. `mint build` and `mint check` run on top of the same code path where practical.
3. Dependents: when a class changes, find which files must be re-diagnosed from the import graph.

Acceptance: the Round 5 snapshot oracle is byte-identical; a test shows an overlay change produces the same diagnostics as saving the file and running `mint check`; dependents are re-diagnosed.

## M2 Server skeleton

1. `mint lsp` over stdio: initialize/initialized, shutdown/exit, didOpen/didChange/didSave/didClose, workspace root found via `mint.config`.
2. Never panic: wrap handlers so a bug becomes a logged internal error and a notice to the client, never a crashed server. Logs to stderr or a log file, never stdout.
3. Debounce on-change diagnostics; cancel stale work when a newer edit arrives.
4. A scripted LSP client in tests that drives real sessions over pipes.

Acceptance: scripted session tests for open/edit/save/close, a malformed-message test, and a "handler panics" test that keeps the server alive.

## M3 Mint diagnostics

1. Map every Mint diagnostic to LSP: range from line/column/end_column, severity from the lint level (`deny`/`forbid` error, `warn` warning), `code`, certainty carried in `data`, "possible causes" kept in the message body so editors show it. Related spans as related information.
2. Stage mapping: lints with stage `save` run on change (unsaved buffer); `compile` and `post-compile` run on save. A lint's stage decides when it appears.
3. Stale diagnostics are cleared; dependents of an edited class are re-published.
4. Property test (reuse the Round 5 generator): after any random edit sequence, the server's final diagnostics equal `mint check` on the final text.

Acceptance: fixture per severity/certainty; the property test passes; edits to a class re-diagnose its users; no stale diagnostics after fixes.

## M4 luau-lsp proxy

Mint does not check types (D-new-1). Mint runs luau-lsp on the generated output and maps results back.

1. Spawn luau-lsp as a child against the generated output; if the binary is missing, degrade with a single informational message and keep Mint diagnostics working.
2. Map luau-lsp diagnostics back to `.mint` through the source map. Diagnostics that map nowhere are shown on the nearest class declaration with a note that they come from generated code, certainty `possible`, never with an invented fix.
3. Unsaved buffers: decide and log the approach (write overlay to a temp output directory, or type-check only on save). Prefer correctness over speed; document the delay.
4. `type` lint category: sets and forwards luau-lsp flags from `mint.config`; Mint's own lints for `requires`, `@replicated`, `@bind` stay Mint-side.
5. Do not duplicate: a Mint diagnostic and a luau-lsp diagnostic on the same span are both kept but labelled by source.

Acceptance: scripted tests with a stand-in luau-lsp for mapping, missing-binary and crash-restart; the real luau-lsp run listed as unrun for the owner if unavailable in the sandbox.

## M5 Navigation through the map

1. Hover and go-to-definition proxied from luau-lsp with position mapping in both directions; positions that do not map return nothing rather than a wrong answer.
2. Mint-side go-to-definition and document symbols from the index (class names, funcs, `var`, signals, `@replicated` fields) across files.
3. Completion: only if the spike shows reliable mapping; otherwise record it under Deferred.

Acceptance: scripted tests for each request, including the "maps nowhere" case.

## M6 Robustness and cost

1. Fuzz the message layer: random valid/invalid message sequences never crash or hang the server.
2. Measure and report (idle vs loaded): memory of the server on `examples/arena` and the generated 1k-class project; latency from didChange to diagnostics; latency of the luau-lsp round trip. Numbers only, no budget.
3. Large file and many open files smoke tests.

Acceptance: fuzz suite in the gate with bounded time; the numbers are in PROGRESS.md.

## M7 Docs and CI

1. `docs/LSP.md`: how to run `mint lsp`, supported methods, what is proxied and what is Mint-only, known limits, how to configure luau-lsp, a generic editor config example. No Zed- or VS Code-specific claims; Round 8 covers Zed.
2. Add the LSP tests to the existing CI workflow; keep `check-all.sh` as the local gate.
3. Update `ERRORS.md`/lint docs for anything new.

## Deferred / simplified (agent fills in)

List what was not done and why. A blocker never skips a milestone: reorder or simplify and log it.

## Final report (at most)

Milestones done and not done; Deferred list; the M0 and M6 numbers; what passed only with a stand-in luau-lsp; what the owner must run by hand. No Studio sitting this round.
