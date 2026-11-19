# Progress

## Exact resume — Round 3 closeout
- T1–T9 completed headlessly, with the T9 playable-wave requirement simplified under D115/D117. The T9 full gate passed and the final `scripts/check-all.sh` passed after D118/D119 changes (2026-11-16; sandbox fallback Rust 1.97.0, Lune 0.10.5, Rojo 7.7.0, luau-lsp 1.70.1). S51–S60, A/B/C recipes, Linux PATH-based checks, D114 warning and D112 partial guard are in place.
- Last finished: revisited deferred items by impact and retained the unsafe or engine-dependent work below; D114 now warns MINT1215, and D112 rejects direct target escape and computed reads (D118/D119). Final full gate passed.
- Next: owner runs Studio/Vinegar sessions A/B/C and S49; continue deferred work below when feasible, starting with D115. No Studio/Vinegar or pinned owner toolchain run has been performed in this session.
- Open: D115 is a nonvisual/non-spatial skeleton, not a playable or secure shooter. Actual network timing, performance budgets and Studio shutdown remain owner-only. Native Windows S50 remains deferred because the owner no longer uses Windows; existing Windows regressions pass headlessly.
- Historical checkpoints are in [PROGRESS_ARCHIVE.md](PROGRESS_ARCHIVE.md).

### Deferred / simplified
- D115: Arena remains a nonvisual, non-spatial skeleton with first-live-enemy targeting, not a secure playable shooter. Implement server-owned geometry, authoritative range/raycast/line-of-sight/cooldown, models and UI; add positive/negative runtime/analyzer and owner Studio tests.
- D111: Delegated `has` requires a visible `Class.new(...)` initializer. Add sound return-type inference or explicit typed owned declarations, with side/signature/constructor validation and positive/negative tests.
- D110: Component dynamic/tracked tags, static methods and static/ready fields are rejected rather than emitted incorrectly. Integrate descriptors and host lifecycle/types with tests; static tags work.
- D113: Binding views must be root Objects without components. Implement inherited/composed target and escape checks plus constructor validation and runtime/analyzer tests.
- D112/D119: Binding views reject computed `self[key]` reads/writes and direct target escape. Nested replica-field aliases remain a safety-analysis gap; add sound key, nested-value and escape analysis with positive/negative tests.
- D109: Non-scalar required replicated component fields are conservatively rejected to prevent untracked mutations. Add sound alias/escape analysis allowing provably read-only access, with positive/negative tests.
- D114/D118: Class `@replicated(chunk=N)` is stored but not enforced; MINT1215 warns that `replicationSnapshotChunk` applies. Implement mixed-class per-class budgets and late-join/Ready/disconnect tests before removing the warning.
- Studio: T1 disconnect cleanup and T2 actual replication/network timing, S49 and S51–S60 require owner Studio/Vinegar runs; headless results do not substitute for real clients/networking.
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

