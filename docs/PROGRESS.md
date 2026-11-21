# Progress

## Exact resume — Round 3 closed
- **Owner Studio-verified, reported 2026-11-16:** Linux/Vinegar and pinned tools; owner `scripts/check-all.sh` EXIT=0. Debug A (two clients, 90 s stagger): S51, S52, S54, S55, S56, S57, S58I and S58 PASS; S54-SHUTDOWN PASS dependent,base via normal Play/Stop. S53 late join PASS (3→4, one ready and one change, 3 replicas/views). Release B (one client) passed the same set and shutdown; scoped grep matched debug and not release. S56 debug 81/20, release 78/20. S58 60 Hz cap means load fit observed budget, not available margin.
- **S59/S60:** owner observed flat ten-minute registries and S60 PASS; old S59 server falsely failed (samples=9, churned=5980) while client passed. Server-clocked correction, 95% threshold and final-sample/cleanup checks are verified **headlessly only**, including reproduction and 101-ms slow-step control (D120); no corrected Studio run. Process memory +27–47 MB was process-wide and unexplained, not proof of a leak or its absence.
- **Still not Studio-verified:** generated client LocalScript Destroying/cleanup on script destruction; Destroying on player disconnect; a handler yielding longer than a short shutdownTimeout; total shutdown time; S49; S25; server-initiated kick; same-player rejoin; true performance margin at the 60 Hz cap. Native Windows S50 is unverified and deferred: owner no longer on Windows. Owner confirmed unlabelled Color3-to-number line is harmless Studio/plugin noise, not Mint.
- **Closeout gate:** sandbox `scripts/check-all.sh` ran once after implementation and passed (exit 0; sandbox fallback tools). The 600-second virtual 101-ms-step run separately passed with 5940 churns and 11 samples.
- **Next:** merge PR #4 after checks are green, then Round 4 planning. Deferred/simplified items are below; details, exact results and fish/Vinegar recipes are in [STUDIO_TODO.md](STUDIO_TODO.md). Historical checkpoints are in [PROGRESS_ARCHIVE.md](PROGRESS_ARCHIVE.md).

### Deferred / simplified
- D115: Arena remains a nonvisual, non-spatial skeleton with first-live-enemy targeting, not a secure playable shooter. Implement server-owned geometry, authoritative range/raycast/line-of-sight/cooldown, models and UI; add positive/negative runtime/analyzer and owner Studio tests.
- D111: Delegated `has` requires a visible `Class.new(...)` initializer. Add sound return-type inference or explicit typed owned declarations, with side/signature/constructor validation and positive/negative tests.
- D110: Component dynamic/tracked tags, static methods and static/ready fields are rejected rather than emitted incorrectly. Integrate descriptors and host lifecycle/types with tests; static tags work.
- D113: Binding views must be root Objects without components. Implement inherited/composed target and escape checks plus constructor validation and runtime/analyzer tests.
- D112/D119: Binding views reject computed `self[key]` reads/writes and direct target escape. Nested replica-field aliases remain a safety-analysis gap; add sound key, nested-value and escape analysis with positive/negative tests.
- D109: Non-scalar required replicated component fields are conservatively rejected to prevent untracked mutations. Add sound alias/escape analysis allowing provably read-only access, with positive/negative tests.
- D114/D118: Class `@replicated(chunk=N)` is stored but not enforced; MINT1215 warns that `replicationSnapshotChunk` applies. Implement mixed-class per-class budgets and late-join/Ready/disconnect tests before removing the warning.
- Studio: corrected S59 verdict, lifecycle/disconnect edge cases, S49 and performance margin remain unverified as listed above; do not infer them from the completed Studio results.
- S50: Native Windows watch/path verification is deferred because the owner no longer uses Windows. Complete if a Windows owner becomes available; existing D082/D083 regressions remain required.
- S25: Optional `if local` runtime support needs owner verification with a suitable Luau runtime; see its Studio recipe.

## Session 2026-11-12 (replication round 1 closeout)

S26–S38 all pass, on native Windows with native tooling, and the replication
round is closed. Five passes found eight bugs; the letters G–K are the ones the
project already named, and the rest are identified by decision: struct
validation accepted extra fields (D065), `remoteFolder` was dead config (D063),
and `MINT1101` could never fire because the resolved type could not distinguish
an unset limit from one written as the default (D062).

The pattern behind them is worth keeping. The offline suite was green through
every one, because the harness reproduced what the bootstrap was *supposed* to
do rather than running it — calling `setDebug` by hand, handing a metatable
straight to `onServerEvent`, hardcoding the default `remoteFolder`. Three
unrelated bugs survived for that one reason. The rule now: a test that asserts
bootstrap behaviour has to observe generated code, or it is testing the harness.

Native Windows mattered for the last bug. The compiler reports a source path the
way its host saw it, so the same project yields `.\examples\...` on Windows and
`examples/...` on POSIX; the extension's class index compared those spellings as
strings, and `node:path` made the normaliser depend on the host it ran on. Both
are gone, and a test pins all five spellings seen so far to one string.

Known limitations are written down in `REPLICATION.md` §9a rather than left to be
discovered — no replay protection, no cross-remote ordering, three failures
collapsing to `nil`, a timed-out request still running on the server, rate
limits per (remote, player) and in-process. The same section names the four
Round 2 hooks (`scope`, network ids, `@replicated`, a buffer backend) and states
what exists today for each: a build-local id never emitted, an annotation that
is accepted and inert (measured: it builds and changes nothing), and one
`Backend` implementation. Round 2 is not
started.

What is left in the whole queue is S25, `if local` runtime support, which needs
a Luau runtime newer than the sandbox's fallback — optional and owner-only, the
same as it was before this round.

### R2 closeout — Studio results and resume point

Owner ran the Studio pack on Studio 0.745.0.7451137 (Windows). Results as reported:

- Session A, debug, 2 players: `PASS=11 MANUAL=1`.
- S47b: `PASS` (left=true tracked=1 syncing=1 dropped_while_syncing=1). The client left itself with `LocalPlayer:Kick()`; the server does not kick.
- Session B, release, 1 player: `PASS=11 SKIP=1` (S41 skipped by design in release). Release-code grep clean.
- Session C, release: S46 `loaded_ratio=1.15`, flush mean 1363 µs. S48 memory flat at ~1640–1652 MB at minute 1 and minute 10. This is **process-wide** memory, so it is coarse; it shows no large climb, not that no object leaks.

**Plan items verified in Studio:** the rows above only. Everything else in P0–P8 is green in the
harness (`check-all.sh`) and is not claimed as Studio-verified.

**S48 registry counts.** The probe prints
`REGISTRY S48 … server roster=N live_objects=M tracked_players=… syncing_players=… pooled_available=… churned=…`
at start, every minute, and at the window end, and each client prints `client replicas=N`.
`live_objects` is `roster + 1`: the `StudioProbe` singleton is itself a replicated object, so
`live_objects=11` with `roster=10` is correct. Offline harness (`ONLY=S48 CLIENTS=1 S48_WINDOW=130`):
roster 10, live 11, tracked 1, pooled_available 6 flat; churned 600/min; client replicas 10.
`check-session.sh` step 12 gates this. The owner subsequently reported a 10-minute Studio run: churned=6000, roster=10, live_objects=11 (including the replicated probe singleton), tracked_players=1, pooled_available=990 flat, and client replicas=10 flat. Process memory +8–10 MB is noise; no leak shown.

**Not covered by any R2 check:** server-initiated kick, network timeouts, same-player rejoin
(S47 is a late-join stand-in), and a `--!native` comparison (not recorded). S48 is process-wide;
the registry lines are the more precise check and were flat in the owner-reported run.

**Resume point: merge PR #3** (`arena/d81e55f3-mint-extension`) into `main`, after the PR's checks
are green on the owner's side. Nothing else is open in R2.

