# Round 4 progress

## Revised scope
The arena is a systems test bed, not a playable-game acceptance. Do not claim Round 3 readiness. Complete A–G, keep Studio-only checks unrun/self-reporting, and run one final `scripts/check-all.sh` after all tasks.

## Checklist
- [x] A — per-class Enemy/PlayerState view counts, negative control, startup snapshot.
- [x] B — match restart freshness, bounded observed no-shot loss, and debug/release negative controls. Cause and fix recorded in `docs/DECISIONS.md`; observed no-shot loss 1.167s / 35 ticks.
- [x] C — A/B/C late-joiner state/view comparison, B mid-wave leave, and global-per-client view intent documented in DECISIONS.
- [ ] D — Rojo-synced self-reporting server-driven lockstep probes, continuing S numbers. Added S61 forced-center bounded-loss and S62 scripted Lobby→Playing→Won checks, both selected in the debug/release harness gate. Hit-validation variants and leave/state-cleanup probes remain.
- [x] E — S58 now advances its 40 generated Enemy instances during loaded sampling and reports the existing two-client idle-vs-loaded measurements; synthetic population is retained as requested.
- [x] F — revised systems-test-bed scope in plan/docs; README, Getting Started, and Studio queue no longer claim playable-game acceptance; Studio owner steps use fish PATH/direct mint build and state rejoin constraints.
- [ ] G — targeted gates and one final full check-all.

## Exact resume
Continue D — implement hit-validation variants and leave/state-cleanup probes; S61 forced-center loss and S62 scripted Lobby→Playing→Won are already selected in debug/release harness gates. E's S58 workload now advances 40 generated Enemy instances while measuring, retaining idle-vs-loaded two-client sampling. F documentation revisions are complete. `scripts/check-r9-arena-probe.sh` passed after S61/S62 and moving-enemy sampling. Current pushed HEAD is `c8796ec`; D and final G gate remain.
