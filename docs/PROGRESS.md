# Progress

## Exact resume — F4 step 1/6; audit existing Rojo probe framework and add Round 4 acceptance coverage
- F1/F2 accepted headlessly. `check-r9-arena-probe.sh` passed S51–S60 debug/release, mutations, Rojo and both solvers; the F2 `check-all.sh` gate passed. F3 audit found no compiler language limitation hit by the minimal arena surface: `mint check examples/arena` passes apart from pre-existing vendor SignalPlus type warnings and ProbeNarrow shadow warning. The notable issue was a stale S53 probe that equated all binding views with Enemy views; it was corrected and covered by the passing probes. D109–D119 remain unrelated (component descriptor, owned inference, binding aliasing and per-class snapshot chunks) and are explicitly not broadened into F3.
- F3 checklist: [x] 1 inventory D109–D119 and arena diagnostics; [x] 2 no new compiler regression required because no arena-reached language error exists; [x] 3 no compiler surface change (avoid unrelated scope); [x] 4 targeted Mint check + both Roblox analyzers passed; [x] 5 arena debug/release e2e and generated probes passed; [x] 6 document scope and run the F3 milestone gate (`check-all.sh`) once. F3 is a verified no-change milestone, not a claim that carry-forward limitations are fixed.
- F4 checklist: [x] 1 audit reusable ProbeProtocol/ProbeBus/attributes/harness and existing Studio scripts; [x] 2 P lockstep alias runs S51 hit/view state then S52 cleanup on both clients; [x] 3 L alias runs S54 shutdown-order check; leave/rejoin and server Kick are explicit human steps; long Shutdown timeout covered by Lune runtime regression plus a direct Studio command-bar recipe; [x] 4 M lockstep alias runs S58I idle then S58 loaded `Replication.report()` measurement with two clients; [x] 5 refresh fish/Vinegar one-sitting owner recipe with blank paste-back fields; [x] 6 `check-r9-arena-probe.sh` passes targeted P/L/M, debug/release probes, mutations, Rojo and both analyzers. Next run F4 full milestone gate (`check-all.sh`) once. Real Studio/Vinegar/client timing remains unrun and is not simulated.

### Deferred / simplified
- Arena visuals remain code-built Parts/UI; aim uses math-only steering/hitscan. No art assets/framework introduced.
- Real Studio timings/network and owner playtest are explicitly unrun; retain fish-shell self-reporting checklist in STUDIO_TODO, never simulate these as passing.
- F3 scope is limited to language limitations evidenced by the arena implementation and checks; unrelated compiler features remain deferred with rationale in DECISIONS.md.

### Deferred / simplified
- No F1–F4 required feature deferred. Visuals use simple code-built Parts/UI and math-only steering/hitscan; no assets or UI framework.
- Carry-forward compiler limitations D109–D114/D118–D119 and Round 3 owner-only Studio gaps remain listed in DECISIONS.md/STUDIO_TODO; F3 addresses any limitation actually encountered by F2.
- Round 4 Studio P/L/M remain owner-run; current S51–S60 are legacy coverage until F4 adds its new probes.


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

