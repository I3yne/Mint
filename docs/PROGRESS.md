# Progress

## Exact resume — Fix round B step 1/5; add match-state assertions and bounded time observations
- Scope changed per owner: arena is a systems test bed, not a playable-game acceptance. Round 3 Mint-alone ready-for-real-use criterion is not claimed. Preserve F1–F5 work, but address A–G; HUD clarity, restart debounce and balance/timing tuning are dropped.
- Fix-round checklist: [x] A audited S51–S60/P/L/M, added per-class Enemy vs PlayerState replica/view comparisons; S51/S58I/S58 now run with two player-state objects/views each; all-views negative control fails. `check-r9-arena-probe.sh` passes debug/release/Rojo/both solvers. [ ] B test/fix match restart freshness and bounded win/loss in debug/release with mutations; [ ] C validate 3-player late join mid-wave and decide cross-player view intent; [ ] D add server-driven lockstep S61+ match-flow/hit-validation/leave probes; [ ] E add real moving-enemy idle/loaded report (retain S58 synthetic); [ ] F update scope/docs/Windows Studio recipe with blank results; [ ] G targeted checks and final `check-all.sh`. Commit/push after each step.
- Next: inspect current MatchPhase/Restart flows and expand deterministic generated-module tests with tick-by-tick stale-state assertions. Studio observations remain owner-only, never simulated.

### Deferred / simplified
- Server hit checks use the intentional math ray/sphere model and PlayerPositions seam; not production anti-cheat or world-physics line-of-sight. Parts/HUD/tracer are code-built; no asset/UI framework.
- Owner Studio P/L/M remains unrun. L's server kick/rejoin and direct shutdown-timeout command are human tasks; headless tests are not Studio passes. Keep all owner result fields blank until run.
- Carry-forward D109–D114/D118–D119 were not hit by the minimal arena syntax and remain documented, not fixed.

### Deferred / simplified
- Server hit checks use the intentionally small math ray/sphere model and PlayerPositions seam; this is not production anti-cheat or real physics/line-of-sight. Enemy parts, HUD and tracer are code-built, no asset/UI framework.
- Owner Studio P/L/M remains unrun. L's server kick/rejoin and direct shutdown-timeout command are human tasks; existing headless tests are not claimed as Studio passes. Fill the blanks only after owner run.
- Carry-forward compiler limitations D109–D114/D118–D119 are outside the arena's exercised surface and remain documented in DECISIONS.md. Round 4 does not imply those are fixed.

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

