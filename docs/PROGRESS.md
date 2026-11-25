# Round 5 — pipeline refactor, honest diagnostics, lint registry

**Branch:** `arena/a61b08b1-mint-extension` (branched from `main` @ 9456211, verified == origin/main on 2026-11-25). No Studio sitting this round; compile-time only.
**Resume point:** M0 not started. Next: M0.2 (snapshot oracle) — M0.1 numbers are recorded below.

## M0 Spike and safety net
- [x] M0.1 Real numbers recorded (see "M0 numbers" below): no CI config; build_report_with_mode ≈2029 lines; build.rs 2162 lines; codegen.rs 4042 lines; src non-test unwrap/expect = 186.
- [ ] M0.2 Snapshot command exists and passes: byte-for-byte `out/` for every example + fixture project, plus `mint schema` JSON per `.mint` file; manifest committed under tests/snapshot/.
- [ ] M0.3 M3 stage table (which stages can continue after an error) written into this file.
- [x] M0.4 Decisions D123 (D-new-1, luau-lsp owns type checking), D124 (D-new-2, certainty/applicability), D125 (D-new-3, lint levels) recorded in DECISIONS.md.

### M0 numbers (measured, not from the review)
- `build_report_with_mode()`: starts at line 133 of crates/mint-core/src/build.rs, body is ~2029 lines (runs to end of file, 2162 lines total). build.rs = 2162 lines. codegen.rs = 4042 lines.
- Non-test `unwrap`/`expect` in `crates/*/src`: 186 (build.rs 22, codegen.rs 12, project_loader.rs 9, owned.rs 7, schedule.rs 7, ... full list in DECISIONS/M2 inventory). Integration tests under `tests/` are test code and excluded (vertical_slice.rs alone has 456).
- CI config (.github/workflows): **absent**.
- `mint schema` output includes the path as passed on the command line; snapshot must invoke with repo-relative paths.

## M1 Split build.rs into stages
- [ ] M1.1 Stage modules (discover, validate, remote_ir, replication_ir, emit_classes, emit_project, persist), explicit input/output + diagnostics.
- [ ] M1.2 One RequireResolver (side, target, rojo) replacing repeated `if let Some(rojo)` blocks.
- [ ] M1.3 Orchestration only calls stages in order; no inner closures / bool vectors.
- [ ] M1.4 codegen.rs split decision (split without behavior change, or defer + log).
- [ ] M1.5 Snapshot byte-identical; build_report_with_mode short; ≥1 direct unit test per stage.
- [ ] M1.6 Gate green; commit; push.

## M2 Panic audit
- [ ] M2.1 Inventory every non-test unwrap/expect/indexing panic; classify invariant vs input-dependent.
- [ ] M2.2 Input-dependent ones → diagnostics with codes in ERRORS.md + fixtures.
- [ ] M2.3 clippy::unwrap_used + clippy::expect_used for non-test code; allowlist file with per-site reason.
- [ ] M2.4 Malformed-project suite (empty, BOM-only, invalid UTF-8, CRLF mix, huge line, unterminated constructs, duplicate classes, symlink): diagnostic, never panic.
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

(none yet)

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
