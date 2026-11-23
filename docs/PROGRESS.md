# Round 4 progress

## Revised scope
The arena is a systems test bed, not a playable-game acceptance. Do not claim Round 3 readiness. Complete A–G, keep Studio-only checks unrun/self-reporting, and run one final `scripts/check-all.sh` after all tasks.

## Checklist
- [x] A — per-class Enemy/PlayerState view counts, negative control, startup snapshot.
- [x] B — match restart freshness, bounded observed no-shot loss, and debug/release negative controls. Cause and fix recorded in `docs/DECISIONS.md`; observed no-shot loss 1.167s / 35 ticks.
- [x] C — A/B/C late-joiner state/view comparison, B mid-wave leave, and global-per-client view intent documented in DECISIONS.
- [x] D — self-reporting lockstep S61 bounded forced-center loss, S62 scripted Lobby→Playing→Won, S63 non-unit/NaN/dead/out-of-range hit validation, and S64 player-leave state cleanup; selected debug/release harness checks.
- [x] E — S58 now advances its 40 generated Enemy instances during loaded sampling and reports the existing two-client idle-vs-loaded measurements; synthetic population is retained as requested.
- [x] F — revised systems-test-bed scope in plan/docs; README, Getting Started, and Studio queue no longer claim playable-game acceptance; Studio owner steps use fish PATH/direct mint build and state rejoin constraints.
- [ ] G — targeted gates and one final full check-all.

## Exact resume
Continue G — complete remaining targeted checks, review all task commits and run the one final `scripts/check-all.sh`. D added S61–S64; `scripts/check-r9-arena-probe.sh` passes in debug/release with Rojo, both analyzers, normal/slow/leaver harnesses and controls. E moving-enemy sampling and F scope/setup docs are complete. Studio-only execution remains owner-run and unverified. Current pushed HEAD was `c8796ec` before this D completion commit.
