# Round 4 progress

## Revised scope
The arena is a systems test bed, not a playable-game acceptance. Do not claim Round 3 readiness. Complete A–G, keep Studio-only checks unrun/self-reporting, and run one final `scripts/check-all.sh` after all tasks.

## Checklist
- [x] A — per-class Enemy/PlayerState view counts, negative control, startup snapshot.
- [x] B — match restart freshness, bounded observed no-shot loss, and debug/release negative controls. Cause and fix recorded in `docs/DECISIONS.md`; observed no-shot loss 1.167s / 35 ticks.
- [ ] C — late-joiner three-player state/view comparison and documented local-view intent.
- [ ] D — Rojo-synced self-reporting server-driven lockstep probes, continuing S numbers.
- [ ] E — real moving-enemy workload and two-client idle-vs-loaded report.
- [ ] F — scope/Studio/readme/getting-started documentation revisions.
- [ ] G — targeted gates and one final full check-all.

## Exact resume
Continue with C — three-player late-joiner state/views and local-view intent. B's debug/release generated-module e2e and negative controls pass through `scripts/check-r8-arena.sh`; the R9 probe gate also passes. Commit and push B before starting C.
