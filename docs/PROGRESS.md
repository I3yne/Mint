# Round 5 — pipeline refactor, honest diagnostics, lint registry

**Branch:** `arena/a61b08b1-mint-extension` (branched from `main` @ 9456211, verified == origin/main on 2026-11-25). No Studio sitting this round; compile-time only.
**Resume point:** M2 code done and committed. Next: run `bash scripts/check-all.sh` (M2 gate), tick M2.5, then start M3.1 (collect-all diagnostics: make `project_loader::index_sources_with_plugins` collect per-file errors).

## M0 Spike and safety net
- [x] M0.1 Real numbers recorded (see "M0 numbers" below): no CI config; build_report_with_mode ≈2029 lines; build.rs 2162 lines; codegen.rs 4042 lines; src non-test unwrap/expect = 186.
- [x] M0.2 Snapshot oracle exists and passes: `scripts/mint-snapshot.py write|check` + `scripts/check-snapshot.sh` (wired into check-all.sh). 25 projects × debug/release = 50 builds (48 ok; r3-system-cycle intentionally fails both modes, writes nothing), 932 output files hashed, 133 `.mint` files schema-snapshotted (132 ok; bad-side.mint intentionally fails strict schema). Manifest: tests/snapshot/manifest.json. Verified: `check` byte-identical after `write`.
- [x] M0.3 M3 stage table written below ("Stage-continue table").
- [x] M0.4 Decisions D123 (D-new-1, luau-lsp owns type checking), D124 (D-new-2, certainty/applicability), D125 (D-new-3, lint levels) recorded in DECISIONS.md.

### Stage-continue table (M0.3, read from build_report_with_mode)
Stages in pipeline order. "Can continue" = can still run and produce diagnostics after that stage errors. Since nothing is emitted when any error exists (M3 rule), continuing only serves diagnostic collection.

| Stage | Depends on | If it errors, these can still run | Notes |
|---|---|---|---|
| config/load + path validation | — | nothing | Fatal. Everything needs config + canonical paths. |
| discover + read | config | nothing | Fatal. No inputs, no index. |
| index (parse + resolve) | discover | nothing today; per-file: files that parsed can still be checked by later stages (M3 work) | `index_sources_with_plugins` returns first error via `?` per file. All downstream stages take `&index`/`&parsed`. |
| remote_ir | index | replication_ir, schedule | `remote::collect` + `annotate_schemas`. replication::collect does NOT read remote annotations (works off schemas + data shapes), so the two IR stages are independent given the index. emit_classes needs remote info (facades, `has_remotes`, `opposite_module`) → blocked. |
| replication_ir | index | remote_ir, schedule | `replication::collect` + external-write scan (MINT1206) + tags-strict (MINT0731). emit_classes needs `replicated.for_class` → blocked. |
| schedule | index | remote_ir, replication_ir, emit_classes (mechanically) | `build_composed` ×2. emit_classes only needs the `schedule_require` string (computed from schema flags, not schedule content), but the generated code would require a missing MintSchedule.luau → cascade. emit_project (bootstrap) blocked. |
| emit_classes | index, remote_ir, replication_ir | other classes (per-class independent) | One class failing does not block other classes' diagnostics. Registry/bootstrap reference all classes → emit_project blocked. |
| emit_project | all above | nothing | Registry, binding loader, bootstrap, replica facades, stamp. |
| persist | emit_project | nothing | `storage::persist`. Fatal. |

M3 design consequence: collect-all = index collects per-file errors and keeps parsed files; remote_ir/replication_ir/schedule run independently and each may fail; emit_classes runs per class and collects per-class errors; emit_project runs only if everything above succeeded; persist runs only if zero errors.

### M0 numbers (measured, not from the review)
- `build_report_with_mode()`: starts at line 133 of crates/mint-core/src/build.rs, body is ~2029 lines (runs to end of file, 2162 lines total). build.rs = 2162 lines. codegen.rs = 4042 lines.
- Non-test `unwrap`/`expect` in `crates/*/src`: 186 (build.rs 22, codegen.rs 12, project_loader.rs 9, owned.rs 7, schedule.rs 7, ... full list in DECISIONS/M2 inventory). Integration tests under `tests/` are test code and excluded (vertical_slice.rs alone has 456).
- CI config (.github/workflows): **absent**.
- `mint schema` output includes the path as passed on the command line; snapshot must invoke with repo-relative paths.

## M1 Split build.rs into stages
- [x] M1.1 Stage modules under `crates/mint-core/src/build/`: `discover`, `validate` (`paths`, `replicated_writes`, `project`), `remote_ir`, `replication_ir` (`collect`, `commit`), `emit_classes`, `emit_project`, `persist`. Each takes `&mut BuildContext`, documents the fields it reads and writes, and returns `Result<()>` (diagnostics).
- [x] M1.2 One `RequireResolver` (root, config, target, rojo map loaded only when a require is needed) replaces every repeated `if let Some(rojo)` / Lune block (object, pool, maid, signal, scheduler, schedule, mint, binding, replication, builtins, registry, bootstrap, binding loader).
- [x] M1.3 `build_report_with_mode` is 36 lines: load config, MINT0603 warning, then ten stage calls. No inner closures, no boolean vectors (they are `BuildContext` fields written by `emit_classes`).
- [x] M1.4 codegen.rs split: **deferred** (see Deferred list). `compile_project` is one ~3170-line function; a feature split means restructuring its body, not moving code.
- [x] M1.5 Snapshot byte-identical (`scripts/check-snapshot.sh`: 25 projects, 133 schema files). 20 direct stage unit tests (`cargo test -p mint-core --lib build::`), at least two per stage, through a shared `build::test_support`. A normalized line diff of old `build.rs` against the new modules shows only line-wrapping differences and the require blocks replaced by `RequireResolver`.
- [x] M1.6 Gate green (`scripts/check-all.sh` exit 0, 10m36s); committed `9cefc7d`; pushed.

M1 note: the external-write scan (MINT1206/MINT1214) sat between `replication::collect` and `write_ir` in the old function. To keep "no IR file for a project that fails the scan", the replication stage is two calls (`collect`, `commit`) with `validate::replicated_writes` between them.

## M2 Panic audit
- [x] M2.1 Inventory: clippy (`unwrap_used`, `expect_used`, non-test targets) reported **105** sites at the start of M2 (86 `expect`, 19 `unwrap`); 7 `assert!`/`unreachable!` lines. Classified by category in `data/panic-allowlist.json`: bundled-data 20, serialization 15, path-prefix 11, validated-earlier 32, token-line 6, reparse 10, graph 6, local 4. One site (`mint map` argument parsing) was rewritten without an unwrap. The M0 figure of 186 was a text search that also counted test helpers.
- [x] M2.2 Input-dependent failures found by the new tests, each now a diagnostic with a catalog entry and a location fixture in `round3_diagnostic_matrix`: **MINT0003** (source not UTF-8; was an unlocated MINT0002) and **MINT0004** (more than 200 nested brackets/blocks or more than 4,000 tokens in one expression; was a stack overflow that aborted the process). Also fixed: `replication.ir.json` written relative to the working directory instead of the project root; quadratic tokenizer (1,000-field class: 17 s → 1.2 s in a debug build, spans identical).
- [x] M2.3 `#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]` in both crates. Kept sites use `.invariant("...")`; `data/panic-allowlist.json` + generated `docs/PANIC_ALLOWLIST.md` list all 104 sites and 7 assertions with reasons; `scripts/check-panic-allowlist.py --check` is in the gate. The CLI reports a panic as an internal compiler error (exit 3) and runs the compiler on a 256 MB stack.
- [x] M2.4 Malformed-project suite: `crates/mint-cli/tests/malformed_projects.rs`, 7 tests, about 200 cases through the real binary (empty, BOM-only, invalid UTF-8, CRLF mix, huge line, deep nesting, long chains, 77 unterminated/dangling constructs, duplicate and conflicting classes, odd layouts, bad `mint.config` and Rojo project files, symlinks, unreadable files, corrupt cache, bad CLI arguments). Each asserts exit code 0–2 and no panic; error cases also assert the code and that `out/` is empty. Mutation fuzzer `crates/mint-core/tests/robustness.rs`: 4,000 mutated builds over two seeds during the audit, no panic; 60 per gate run.
- [ ] M2.5 Gate green; commit; push.

## M3 Collect-all diagnostics
- [ ] M3.1 Independent stages keep going after errors; all diagnostics gathered; no output emitted when any error exists.
- [ ] M3.2 Cascade suppression (drop or mark `follows from <code>`).
- [ ] M3.3 Stable ordering (file, line, column, code) + de-duplication.
- [ ] M3.4 `mint build --keep-going` flag decision (default on or off), decided, logged, documented.
- [ ] M3.5 Fixtures: 5 independent errors across 3 files all report in one run; cascade fixture reports root cause only; zero output files written on error.
- [ ] M3.6 Gate green; commit; push.

## M4 Certainty and applicability
- [ ] M4.1 `certainty` + `applicability` on Diagnostic + JSON schema bump (version logged in DECISIONS.md).
- [ ] M4.2 Every ERRORS.md code audited: certainty assigned; over-confident `help` downgraded to possible-causes lists.
- [ ] M4.3 Rule test: direct-fix help ⇒ definite; not definite ⇒ no imperative fix.
- [ ] M4.4 `mint explain <code>` shows certainty + reasoning.
- [ ] M4.5 Gate green; fixtures per code still pass; commit; push.

## M5 Lint registry and levels
- [ ] M5.1 Registry entries: code, name, category, stage (save|compile|post-compile), default level, one-line rationale.
- [ ] M5.2 `type` category: forwards/sets luau-lsp flags only + Mint-only lints; documented. No invented lints; migrate existing warnings (MINT1215, ...); new lints only from real limits (D109–D119).
- [ ] M5.3 Config: level per lint / per category / per preset (relaxed|default|strict); `forbid` not overridable; unknown lint/category = error with "did you mean"; inline allow with required reason.
- [ ] M5.4 `mint lints` lists the registry; `mint explain <code>` works for lints.
- [ ] M5.5 Registry is single source for ERRORS.md lint entries (generated or test-checked).
- [ ] M5.6 Acceptance: per-level fixture; forbid test; unknown-key suggestion; preset test.
- [ ] M5.7 Gate green; commit; push.

## M6 Rust-style rendering
- [ ] M6.1 Human renderer: code, message, file:line:col, snippet with underline, secondary labels, help/note; source-map aware for `.mint`; NO_COLOR respected.
- [ ] M6.2 probable/possible render "possible causes" list + "check yourself", never one confident fix.
- [ ] M6.3 `--message-format json` (versioned schema from M4).
- [ ] M6.4 Golden tests: human (no color) definite/probable/possible + JSON; multi-error M3 output renders in one pass.
- [ ] M6.5 Gate green; commit; push.

## M7 CI and property tests
- [ ] M7.1 GitHub Actions: fmt --check, clippy -D warnings, cargo test; Linux + Windows; small.
- [ ] M7.2 Property tests (proptest or equivalent): generated .mint inputs re-parse; line count preserved where promised; source map round-trips; double compile idempotent; bounded time.
- [ ] M7.3 Any real bug → fixture with code + negative control.
- [ ] M7.4 Workflow commands verified locally.
- [ ] M7.5 Gate green; commit; push.

## Round 5 Deferred / simplified (agent fills in)

- **M2 indexing/slicing — inventoried by category, not per site, and not lint-enforced.** `clippy::indexing_slicing` flags several thousand sites. They are covered by the malformed-project suite and the mutation fuzzer instead of a list (D127).
- **M2 "validated-earlier" invariants (32 sites) — classified by reading plus fuzz evidence, not proven.** None was reached by about 200 malformed cases and 4,000 mutated builds.
- **M7 property tests use an in-repo seeded generator, not `proptest`** (crates.io is unreachable from the sandbox; D129). No shrinking: a failing case writes a reproducer file.
- **M1.4 codegen.rs split by feature — deferred.** `compile_project` (crates/mint-core/src/codegen.rs) is a single ~3170-line function whose features share dozens of local variables and one output buffer. Splitting it by feature is a restructuring of the function body, not a move, and the plan allows the split only "if it can be done without behavior change". The snapshot oracle now exists, so a later round can do it stage by stage against the oracle.

---

# Final closeout

**Resume:** Mint closed for now; next work only when a real game hurts. The arena remains a systems test bed, not a finished playable game. The owner decided no further Round 4 Studio testing; the S61–S64, PLAY and legacy-S58 recipe is optional and UNRUN. Actual Round 4 Studio data is recorded in `docs/STUDIO_TODO.md`.

## Verification
- Studio verified in Rounds 1–3: see the dated probe results in `docs/STUDIO_TODO.md` (including Round 1 S01–S24 except S25, replication S26–S38, and Round 3 owner observations). Round 4: Windows Studio 0.745.0.7451137; debug/two clients, then release/one client. S57, S52, S54 and S54-SHUTDOWN passed. S51 (`replicas=1 views=3`), S58I (`views=1`) and S58 (`views=41`) failed only because all-view counting was used; task A fixed it, not rerun in Studio.
- Round 4 release S58: idle 5.016 ms; loaded 5.079 ms (ratio 1.013); server 805 frames, avg 5.10 ms, ops_s 155.94, est_bytes_s 6237, flush_us_s 159.59; client apply_us_s 495. This is 40 synthetic enemies, short window, one machine—not a budget. Human play showed Lobby→Playing→Lost within seconds (bounded loss by design, ~1.2 s); a quick restart hit the configured rate limit.
- **Headless only:** everything else in Rounds 3–4, including arena match logic, S61–S64, generated-module gameplay, and local hit/leave/rejoin checks. These do not establish Studio or true-network behavior. The final `scripts/check-all.sh` passed once after closeout edits (exit 0).
- **Never verified in Studio:** server kick; Shutdown handler longer than `shutdownTimeout`; `Destroying` on disconnect; LocalScript cleanup on destroy; S25, S49, S50; same-player rejoin (Studio creates a new Player for each added client).
- **Open question:** the owner reported a late-joining Studio client saw only its own player objects. Headless results did not confirm the global/local visibility intent; check only if it matters in a real game.

## Backlog (only when a real game hurts)
D109–D119 language limits; interest filtering; buffer backend; unreliable replication; persistence plugin; UI via an existing library; Entity; release process (semver, binaries).
