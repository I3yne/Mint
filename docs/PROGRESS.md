# Progress

## Exact resume — Round 3 T9 acceptance
- Last finished: S51–S60 probes, session A/B/C recipes, and Linux PATH-based script conversion. S58 has same-client idle/loaded windows; S59 ran 600 virtual seconds in debug/release with minute and post-cleanup counts, slow/leaving and no-churn/no-cleanup controls. S51–S58 focused selections and all probe analyzers/controls pass headlessly. Round 3 scripts through R7 and R8/R9 plus older protocol, replication and facade scripts were tested using tools supplied on PATH.
- T9 acceptance audit: lifecycle/shutdown S54; late singleton S53; components/owned/interfaces/traceback S55; binding S51–S53; rates S56; measurement S49/S58; narrowing S57; native Windows S50 deferred (owner no longer on Windows); S58/S59/S60 substitute bounded load and ten-minute registry churn for the full playable arena, explicitly deferred under D115/D117. Studio/Vinegar remains owner-only. Session A/B/C recipes are in STUDIO_TODO.md.
- Next: run the single T9 full gate `scripts/check-all.sh` in offline sandbox (do not claim real Studio/pinned Linux). Fix any gate failure and rerun as needed; then address D114 warning and remaining deferred items in user-impact order and run final gate after further changes.
- Open: D115 is a nonvisual/non-spatial skeleton, not a playable shooter; real Studio/Vinegar and pinned Linux toolchain remain unverified. Preserve existing Windows regressions; no new Windows-only work.
- Historical checkpoints are in [PROGRESS_ARCHIVE.md](PROGRESS_ARCHIVE.md).

### Deferred / simplified
- Deferred: class `@replicated(chunk=N)` is stored but not enforced (D114);
  project-wide `replicationSnapshotChunk` is honored. Implement per-class snapshot
  budgets with mixed-class/late-join/Ready/disconnect tests after T9.
- Deferred: Studio T1 disconnect cleanup and T2 actual replication/network timing.
  Reason: owner requires no Studio tests until all Round 3 work is finished.
  Complete with the documented Studio recipes after T9; headless results are not
  a substitute for actual client disconnect and network timing.
- Simplified: Component reads of non-scalar required replicated fields are
  rejected to prevent undetected mutation via aliases (D109). Implement sound
  alias/escape analysis and allow provably read-only table access after T9.
- Deferred: component dynamic/tracked tags, static methods, static/ready fields
  are explicitly rejected (D110); implement descriptor and host lifecycle/type
  integration with tests after T9. Static tags already work.
- Simplified: delegated `has` initializers must infer a visible `Class.new(...)`
  result (D111); add general return-type inference or explicit typed owned
  declarations after T9. `has` without delegates accepts other initializers.
- Simplified: binding views reject computed `self[key]` writes to protect
  `target` (D112). Add sound key and alias analysis after T9, with tests.
- Simplified: binding views currently must be root Objects without components
  (D113); validate inherited/composed target safety and constructor contracts,
  add inheritance/component runtime and analyzer tests, then lift after T9.
- Deferred: native Windows S50 watch/path verification; owner no longer on Windows. Complete only if a Windows owner becomes available; existing D082/D083 regressions remain required.

- Simplified: arena uses first-live-enemy hit selection and nonvisual projectiles/views (D115); after T9 add authoritative range/geometry validation, world visuals and UI, with positive/negative tests and owner Studio verification.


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

