# Final closeout

**Resume:** Mint closed for now; next work only when a real game hurts. The arena remains a systems test bed, not a finished playable game. The owner decided no further Round 4 Studio testing; the S61–S64, PLAY and legacy-S58 recipe is optional and UNRUN. Actual Round 4 Studio data is recorded in `docs/STUDIO_TODO.md`.

## Verification
- Studio verified in Rounds 1–3: see the dated probe results in `docs/STUDIO_TODO.md` (including Round 1 S01–S24 except S25, replication S26–S38, and Round 3 owner observations). Round 4: Windows Studio 0.745.0.7451137; debug/two clients, then release/one client. S57, S52, S54 and S54-SHUTDOWN passed. S51 (`replicas=1 views=3`), S58I (`views=1`) and S58 (`views=41`) failed only because all-view counting was used; task A fixed it, not rerun in Studio.
- Round 4 release S58: idle 5.016 ms; loaded 5.079 ms (ratio 1.013); server 805 frames, avg 5.10 ms, ops_s 155.94, est_bytes_s 6237, flush_us_s 159.59; client apply_us_s 495. This is 40 synthetic enemies, short window, one machine—not a budget. Human play showed Lobby→Playing→Lost within seconds (bounded loss by design, ~1.2 s); a quick restart hit the configured rate limit.
- **Headless only:** everything else in Rounds 3–4, including arena match logic, S61–S64, generated-module gameplay, and local hit/leave/rejoin checks. These do not establish Studio or true-network behavior. The final `scripts/check-all.sh` passed once after closeout edits (exit 0).
- **Never verified in Studio:** server kick; Shutdown handler longer than `shutdownTimeout`; `Destroying` on disconnect; LocalScript cleanup on destroy; S25, S49, S50; same-player rejoin (Studio creates a new Player for each added client).
- **Open question:** the owner reported a late-joining Studio client saw only its own player objects. Headless results did not confirm the global/local visibility intent; check only if it matters in a real game.

## Backlog (only when a real game hurts)
D109–D119 language limits; interest filtering; buffer backend; unreliable replication; persistence plugin; UI via an existing library; Entity; release process (semver, binaries).
