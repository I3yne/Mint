# Round 9 plan: honest runtime errors, nil safety, runtime lints

Scope: what the owner meets while a game runs. From the owner's real experience (Round 8 discussion): runtime errors already point at the right line, but say only the raw cause; nil and wrong-type values are the most common problems, nil more often; no destroy/lifecycle or replication problems have been met yet, so none are invented here.
Rules: `docs/MINT_IMPLEMENTATION_PLAN.md` section 0 and `docs/MINT_ROUND3_PLAN.md` section 0.2 apply in full. Round 5 decisions apply (luau-lsp does type checking; certainty rule: a concrete fix only when `definite`; lint levels allow/warn/deny/forbid; lint stage `runtime` was reserved). Priority 3 (performance) is a hard constraint: nothing new costs anything on the happy path; every cost is measured idle vs loaded and reported, not budgeted.

Principle for every message in this round: say what Luau reported, say where (the `.mint` line), then list possible causes labelled as possible ("Mint cannot tell which applies; check each"). Never state a fix as fact. If Mint has nothing grounded to add, it adds nothing and says so.

Out of scope: lifecycle/destroy runtime checks and replication runtime checks beyond what already exists (not met by the owner); a Mint type checker; completion or editor work; release engineering.

## Input from the owner (do not invent)

The owner may supply 2 to 5 real Studio error outputs that felt too vague. If `docs/RUNTIME_ERRORS_SAMPLES.md` exists, treat it as the primary evidence for M2. If it does not, build M2 from messages produced by a real Luau VM in Lune and mark every Roblox-specific message pattern as "unverified, to be collected in the Studio sitting"; never write a Roblox error text from memory.

## M0 Spike (do first)

1. **Messages from a real VM.** Run the core nil and wrong-type mistakes in Lune (index nil, call nil, arithmetic or comparison on nil, wrong type passed, indexing a missing key) and record the exact message text and how the traceback maps to `.mint` lines through the existing source map. List Roblox-only messages as unverified.
2. **Error entry points, from the repo.** Inventory where Mint-generated code already catches or passes errors (scheduler ticks, event handlers, signals, remote handlers, `ready`, System lifecycle, pooled callbacks): which use `pcall`/`xpcall`, what they print, what Round 4 / S55 already prove about tracebacks. Do not assume; read the runtime.
3. **Existing runtime diagnostics, from the repo.** List every runtime warning or error Mint already emits (debug double-Destroy warning, desync auditor, startup warning, rate-limit messages and so on) with code or text, where emitted, debug/release behavior.
4. **Static nil safety.** Check what the generated Luau declares for strictness today, how the owner's `--!strict` first line passes through, and what luau-lsp 1.70.1 reports for six nil sources on generated output, mapped back to `.mint`: a `Class.cast` result used unchecked, an optional `var`, a `has` field before initialization, a `@replicated` field read on a client, a `FindFirstChild`-style result, a signal payload. Record which are caught and which are not. Read luau-lsp's real options; do not assume what it can be configured to do.
5. List the questions only Studio can answer (how errors from Mint-managed callbacks look in Output; whether anything is swallowed) for M5.

Acceptance: spike note in PROGRESS.md with the message table, entry-point inventory, runtime-diagnostics inventory, the caught/not-caught table, the Studio question list.

## M1 Static nil safety

1. Based on M0.4: make strictness easy to turn on where luau-lsp allows (project-level config forwarded to luau-lsp, or documented per-file `--!strict`), through the `type` lint category. Document exactly what it does and what it cannot do.
2. A Mint-side lint only for a nil source that luau-lsp does not catch AND that Mint knows from its own declarations; each with a fixture, certainty, and a negative control. If none qualifies, add none and say so.
3. Diagnostics follow the honesty rule (certainty; possible causes, no confident fixes).

Acceptance: table from M0.4 updated with the new status; fixtures for any new lint; docs updated.

## M2 Runtime explain engine (debug builds only)

1. A small runtime function: input is the error message text plus context Mint already has (class, side, entry-point kind, the mapped `.mint` line); output is a list of possible causes, each grounded in something real about that class or entry point (for example the class has `@replicated` fields and the code runs on a client; the class uses `has`; the value came from `Class.cast`), certainty always `possible`.
2. Table-driven patterns built from the M0 message table (and the owner's samples if present). Unknown message: no causes, and the output says Mint has no hints for it, with the original message intact.
3. No fix text, ever. No cause that the class's own declarations do not support.
4. Lune tests with the real VM's messages for each pattern, a test that an unknown message adds nothing, and a test that no output contains an imperative fix.
5. Release builds carry none of this (size and priority 3): they pass the original error through unchanged. Measure the debug size added and the happy-path cost (should be zero); report numbers.

Acceptance: tests per pattern; negative controls; numbers reported.

## M3 Hook and render at Mint-managed entry points

1. Where M0.2 shows Mint already catches errors, render: error header with a Mint code (add to `docs/ERRORS.md` with the generator), the `.mint` file and line from the existing mapping, the original message, then the M2 causes. Always keep the original message and traceback visible; never swallow an error.
2. Errors thrown by user code outside Mint-managed entry points are not intercepted; say so in the docs rather than hiding it.
3. Plain ASCII layout that stays readable in Studio's Output.
4. Lune tests for each entry-point kind; an error inside the renderer itself must not mask the original error (test it).

Acceptance: a test per entry-point kind; renderer-failure test; docs list which errors are and are not covered.

## M4 Runtime lints in the registry

1. Register the existing runtime diagnostics found in M0.3 as lints with stage `runtime`, a code, a category, a default level and a rationale. No new runtime checks are invented.
2. Levels from `mint.config` are applied at build time into debug output: `allow` removes the message, `warn` prints, `deny` raises an error; `forbid` cannot be lowered. Release output keeps today's behavior unless the lint already exists in release; document each.
3. `mint lints` and `mint explain` list them; `docs/ERRORS.md` updated from the registry.

Acceptance: fixture per level; `forbid` test; `mint lints` output shows stage `runtime`.

## M5 Studio probes and the one sitting

1. Probes follow the established format: `RESULT S##: PASS|FAIL|PARTIAL|SKIP ...` and one `PROBE SUMMARY`; numbering continues after S64; every FAIL carries a reason; lockstep and output caps as in the Round 3 conventions; every e2e in debug and release where it applies; performance idle vs loaded.
2. The recipe must work without live sync: `rojo build` the test place to a `.rbxlx` file that the owner copies to the Windows machine and opens in Studio (the owner's Studio runs on Windows, the build on Linux; do not assume `rojo serve` across machines). Rojo 7.7 cannot set Script attributes, so no probe may need one. Shell commands in fish syntax; Studio steps with script type, location, mode, expected output, what to paste back.
3. Probes to include (each self-reporting): an error in a handler shows the Mint header, `.mint` line and original message in Output; the possible causes appear and no fix text; an unknown error passes through with the "no hints" note; a release build shows the original error unchanged; no error is swallowed in either mode; debug happy-path overhead idle vs loaded.
4. The sitting is short and marked unrun until the owner fills it in.

Acceptance: probe sources compile with the project; recipe reviewed against the conventions; everything marked unrun.

## M6 Wrap-up

Gate green (`scripts/check-all.sh`), CI green, panic allowlist unchanged or updated with reasons, resume point "Round 9 closed; Studio sitting unrun by owner". Do not merge: stop after CI is green and report, the owner runs the gate on their machine first.

## Deferred / simplified (agent fills in)

List what was not done and why. A blocker never skips a milestone: reorder or simplify and log it.

Filled in at the end of the round: the list is in `docs/PROGRESS.md`, "Round 9 Deferred / simplified". In short: three gates failed and were fixed in the following commit, so M2 to M5 share one green gate; reports exist only where Mint already caught the error; four runtime lints are tested only at their default; the Studio sitting covers `MINT2001`, two lints and the frame-handler cost, and had not been run when the round closed. The owner ran it afterwards: S65 to S72 passed in debug and in release (`docs/PROGRESS.md`, "R9 M7").

## Final report (at most)

Milestones done and not done; Deferred list; the M0 tables; the measured numbers (debug size, happy-path cost, error-path cost); what passed only in Lune; the Studio sitting in at most 20 lines (fish syntax) and what the owner must run by hand.
