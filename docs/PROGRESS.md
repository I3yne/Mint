# Progress

## Exact resume — F1 step 7/7 done; next run F1 milestone gate (`scripts/check-all.sh`)
- F5 reopened; D121 superseded. Current branch is `arena/2f643dc4-mint-extension`, PR #5 remains open. F0 housekeeping is committed remotely in the PR. F1 checklist: [x] 1 add replicated MatchPhase enum (Lobby/Playing/Won/Lost) and ScoreSystem transition API; [x] 2 Enemy replicated Vector3 position at 15 Hz with server center steering; [x] 3 replicated per-player state object created/destroyed on player events; [ ] 4 PlayerPositions seam and pure ray-sphere math with tests; [ ] 4 PlayerPositions seam and pure ray-sphere math with tests; [ ] 5 validated Shoot with negatives; [ ] 6 score/win/lose/restart; [ ] 7 debug/release deterministic Lune e2e + controls. Current first commit records the reopen; next implement step 2. F1 implementation acceptance is met headlessly: generated-module debug/release full match, win, lose, restart, same-UserId leave/rejoin with clean snapshot, two clients + late join, and seven mutation controls; analyzer solvers clean except established vendor/probe diagnostics. `check-r8-arena.sh` passes. Full gate also exposed two harness compatibility issues: added Vector3 to the component fixture and replaced engine-only Magnitude/Unit steering with plain component math for the Studio probe fake. S53 now holds LobbySystem.started during its isolated late-join scenario so a second client cannot reset the probe's seeded score; targeted `ONLY=S53` passes. The rate-15 replication annotation is retained. `ScoreSystem.AddScore` remains usable by server probes/admin code; Shoot itself is phase-gated. Next rerun F1 gate; after it passes, start F2 immediately.

### Deferred / simplified
- None for F1–F4 yet. Only explicitly optional polish may be deferred after required acceptance is met.
- Carry-forward Round 3 language limitations D109–D114/D118–D119 and Studio gaps remain in DECISIONS.md/STUDIO_TODO; F3 must fix only limitations actually hit by Round 4 arena.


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

