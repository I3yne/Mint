# Round 4 progress

## Revised scope
The arena is a systems test bed, not a playable-game acceptance. Do not claim Round 3 readiness. Complete A–G, keep Studio-only checks unrun/self-reporting, and run one final `scripts/check-all.sh` after all tasks.

## Checklist
- [x] A — per-class Enemy/PlayerState view counts, negative control, startup snapshot.
- [x] B — match restart freshness, bounded observed no-shot loss, and debug/release negative controls. Cause and fix recorded in `docs/DECISIONS.md`; observed no-shot loss 1.167s / 35 ticks.
- [x] C — A/B/C late-joiner state/view comparison, B mid-wave leave, and global-per-client view intent documented in DECISIONS.
- [ ] D — Rojo-synced self-reporting server-driven lockstep probes, continuing S numbers.
- [ ] E — real moving-enemy workload and two-client idle-vs-loaded report.
- [ ] F — scope/Studio/readme/getting-started documentation revisions.
- [ ] G — targeted gates and one final full check-all.

## Exact resume
Continue with D — new Rojo-synced lockstep probes. C's three-player generated-module scenario passes via `scripts/check-r8-arena.sh`; local-view intent is recorded in DECISIONS. B committed and pushed as `f4e11e6`; C changes are currently uncommitted.
