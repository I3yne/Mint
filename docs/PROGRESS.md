# Round 4 progress

## Revised scope
The arena is a systems test bed, not a playable-game acceptance. Do not claim Round 3 readiness. Complete A–G, keep Studio-only checks unrun/self-reporting, and run one final `scripts/check-all.sh` after all tasks.

## Checklist
- [x] A — per-class Enemy/PlayerState view counts, negative control, startup snapshot.
- [x] B — match restart freshness, bounded observed no-shot loss, and debug/release negative controls. Cause and fix recorded in `docs/DECISIONS.md`; observed no-shot loss 1.167s / 35 ticks.
- [x] C — A/B/C late-joiner state/view comparison, B mid-wave leave, and global-per-client view intent documented in DECISIONS.
- [ ] D — Rojo-synced self-reporting server-driven lockstep probes, continuing S numbers. Added S61 forced-center bounded-loss and S62 scripted Lobby→Playing→Won checks, both selected in the debug/release harness gate. Hit-validation variants and leave/state-cleanup probes remain.
- [x] E — S58 now advances its 40 generated Enemy instances during loaded sampling and reports the existing two-client idle-vs-loaded measurements; synthetic population is retained as requested.
- [ ] F — scope/Studio/readme/getting-started documentation revisions.
- [ ] G — targeted gates and one final full check-all.

## Exact resume
Continue D — finish scripted Lobby→Won, hit-validation variants, and leave/state-cleanup probes. Added S61 bounded forced-center loss; it is covered by the selected debug/release generated-module probe harness, and `scripts/check-r9-arena-probe.sh` passes after the addition. Do not mark D done until the remaining probes are implemented and gated. Current pushed HEAD is `fa04fb8`.
