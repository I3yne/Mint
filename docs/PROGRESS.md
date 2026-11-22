# Progress

## Exact resume — F1 step 1/7 done; next step 2 (enemy position/steering)
- F5 reopened; D121 superseded. Current branch is `arena/2f643dc4-mint-extension`, PR #5 remains open. F0 housekeeping is committed remotely in the PR. F1 checklist: [x] 1 add replicated match phase/state System and transition API; [ ] 2 server-steered replicated enemy positions/rate; [ ] 3 per-player join/leave state; [ ] 4 PlayerPositions seam and pure ray-sphere math with tests; [ ] 5 validated Shoot with negatives; [ ] 6 score/win/lose/restart; [ ] 7 debug/release deterministic Lune e2e + controls. Current first commit records the reopen; next implement step 2. Open issue: build the simplest valid version while retaining Mint/analyzer semantics.

### Deferred / simplified
- None for F1–F4 yet. Only explicitly optional polish may be deferred after required acceptance is met.
- Carry-forward Round 3 language limitations D109–D114/D118–D119 and Studio gaps remain in DECISIONS.md/STUDIO_TODO; F3 must fix only limitations actually hit by Round 4 arena.

