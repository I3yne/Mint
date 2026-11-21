# Mint Round 4 plan: a playable arena and the first real playtest

Put this file at `docs/MINT_ROUND4_PLAN.md`. It is a design plan. The agent follows the operating rules in `docs/MINT_IMPLEMENTATION_PLAN.md` section 0 and the Studio and test conventions in `docs/MINT_ROUND3_PLAN.md` section 0.2 (they apply unchanged). Where this plan and the repo disagree about existing behavior, the repo is right. Log every decision in `docs/DECISIONS.md`.

## 0. Goal, non-goals, platform

**Goal.** `examples/arena` becomes a small multiplayer game that two people can actually play, built with Mint alone. This closes the "ready for real use" criterion agreed in Round 3: at least two Systems, replicated state, Input, Pool used in gameplay, no hand-written class boilerplate, verified with several clients in Studio, inside the frame budget. It also closes D115.

**Non-goals (do not build; write them in the deferred list):** DataStore or any persistence, a UI framework, interest filtering, the buffer backend, unreliable replication, client prediction, `Entity`, release engineering (semver, binaries, `mint new`). They are done later, only when a real game hurts.

**Owner platform.** Linux (CachyOS), fish shell, pinned toolchain, Studio through Vinegar (Wine) with limited RAM. Clients are opened one at a time; Studio can add clients at any moment and the number is free. A server-only check must use a normal Play session, because Test > Clients and Servers has no Stop button and loses its output when the session ends. Attributes on the probe scripts must be set again after every Rojo connect. `scripts/check-all.sh` needs node/npm and ripgrep (`rg`). The message "value of type Color3 cannot be converted to a number" is harmless Studio/plugin noise.

## 0.1 Facts to reconcile first (verify each against the repo)
- Base: `main` after the Round 3 PR is merged; check `git log` against the remote.
- Studio-verified in Round 3: S51 to S58 (debug and release), S53 late join, S54 shutdown order, S59/S60 ten-minute churn (registries flat; process memory moved a few tens of MB and is not proof either way). Not verified: client LocalScript cleanup on destroy, `Destroying` on disconnect, a Shutdown handler longer than `shutdownTimeout`, server kick, same-player rejoin, S49, S50, S25.
- Round 3 measured one useful number: 40 enemies written 4 times per second cost about 5.9 KB/s and about 130 microseconds of server flush time per second, with frames pinned at 60 Hz. That is a starting point, not a budget.
- Lune cannot raycast or run Parts. Anything the Lune harness must test has to be plain math over server state.

## 1. Design decisions (defaults; the agent may refine them and must log the change)
1. **Authority.** The server decides everything: enemy movement, hits, score, wave and match state. The client only sends intent.
2. **Hit validation.** Hitscan as math (ray against sphere, with a maximum length) over server state; no `workspace:Raycast`, so the Lune harness can test it. The ray origin is the shooter's server-known position, read through a small `PlayerPositions` seam (Studio: the character root part; Lune: a mock). The client sends only a direction. The remote validates it (finite, unit length within a tolerance) and the existing remote rate limits apply. Required negative tests: non-unit direction, NaN, spam beyond the limit, shooting a dead enemy, out of range, and an attempt to supply an origin (the argument must not exist).
3. **Enemies.** Moved by the server (simple steering). `@replicated var position: Vector3` at 10 to 20 Hz through the per-class rate verified in Round 3. The client view interpolates between received positions in a per-frame handler. No prediction.
4. **Visuals are client-only.** The enemy view builds a plain Part from code; the Hud is a ScreenGui with TextLabels built from code; tracers and hit flashes are pooled client-side objects that never affect state (this satisfies "Pool in gameplay"). No assets, no UI framework.
5. **Match flow.** Lobby, waves, win or lose, restart, as System phases (replicated enum). Per-player state is an instance object created on join and destroyed on leave, so leave and rejoin are testable.
6. The Round 3 `Projectile` class stays only if it is useful; otherwise remove it and log why.
7. **Language limits (D109 to D113).** Fix only the ones the arena code actually hits (D111 is the likely first); everything else stays in the backlog with a one-line reason.

## 2. Milestones (one continuous agent run, then one Studio session)
Follow the Round 3 working rules: no full gate until a milestone's acceptance is met, small commits, resume point at the top of `docs/PROGRESS.md` (keep the file short), blockers are reordered or simplified and listed under "Deferred / simplified", never a reason to stop.

### F0: Reconcile and housekeeping
- [ ] Verify the base; record the Round 3 Studio results and the unverified list in `docs/PROGRESS.md`.
- [ ] `LICENSE`: the copyright holder is the owner's name given in the prompt. Keep the vendored `Trove` and `SignalPlus` licenses and headers untouched. Add the README notice: personal project, published as-is under MIT, no support, no stability guarantees, issues and pull requests may be ignored.
**Accept:** `scripts/check-all.sh` green on the base.

### F1: Arena simulation and validation (headless, server side)
- [ ] Systems and objects for lobby/match phases, waves, enemies with steering, per-player state, scoring, the validated `Shoot` remote with the `PlayerPositions` seam, win/lose/restart.
- [ ] Lune e2e in debug and release with the real generated modules and mock clients: a full match from start to win, to lose, and a restart; all required negative tests from decision 2; leave and rejoin of a mock player (their state object is destroyed for everyone, a new snapshot is complete); a negative control for each.
**Accept:** the headless match runs deterministically in both modes with a seeded sequence.

### F2: Client views, Hud, Input
- [ ] `@bind` enemy view (Part, interpolation), per-player state view, Hud from code, Input System for aim and fire, pooled client-side effects.
- [ ] Generated-module analyzers pass in both solvers; two mock clients plus a late joiner observe the same enemies; effects never write replicated state (assert it).
**Accept:** headless two-client flow green in both modes.

### F3: Language limits found by F1 and F2
- [ ] Fix only what the arena hits, with tests and negative controls; update the deferred list.

### F4: Probes and recipes
- [ ] Rojo-synced self-reporting probes following Round 3 section 0.2 (reuse the existing probe framework): match flow, hit validation, leave, rejoin, server kick, and a Shutdown handler that outlives a short `shutdownTimeout`. If Round 1 defines a request timeout, a remote handler that never returns (check the repo first and say what the behavior is).
- [ ] A measurement probe: N enemies at the chosen position rate with two clients, idle versus loaded, printing `Replication.report()` rows (KB/s, flush and apply microseconds). No pass or fail threshold except idle versus loaded; a rise above a few KB/s or about 1 ms per frame is only a reason to look closer.
- [ ] `docs/STUDIO_TODO.md`: one Studio sitting with three parts, in fish syntax, with exact expected output: **P** playtest (two clients, human checklist: shoot, score, wave clear, lose, restart, nothing odd), **L** lifecycle probes, **M** measurement. Say what the owner pastes back.

### F5: Closeout
- [ ] Docs, `PROGRESS.md` short, deferred list current, one full gate.

## 3. Acceptance
- Headless: F1 and F2 criteria in debug and release, both analyzer solvers, negative controls, `scripts/check-all.sh` green.
- Studio (owner, one sitting after the agent finishes): P, L and M results pasted back; one fix round afterwards.

## 4. Deferred after Round 4
DataStore as a separate plugin with one System; UI via an existing library; interest filtering and the buffer backend, only when a real game's measurements justify them; unreliable replication; client prediction; `Entity`; release process.
