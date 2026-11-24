# Mint arena dogfood

Build and check with `mint build examples/arena` and `mint check examples/arena`.
The Rojo projects map generated server, shared and client modules and start the
Systems through generated bootstraps. The server waits for two players, steers
pooled enemies, owns player state and match phases, validates direction-only
`Shoot` requests against server-known player origins and enemy spheres, scores
hits and advances waves through win/lose/restart. Enemy health/position and
score/wave/phase are replicated. Clients create bound enemy Parts with
interpolation and cleanup, player-state views and a code-built HUD; Input sends
intent and plays pooled local tracers. `Projectile` remains a logical pooled
damage object rather than a physical projectile.

This is a deliberately small math-only arena, not a production anti-cheat or
physics simulation. Hit testing uses ray/sphere geometry without world
raycasting or line-of-sight. Studio timing, real network behavior and human
playtesting are not inferred from the Lune harness. No models, UI framework or
asset pipeline are included.

Run `bash scripts/check-r8-arena.sh` for generated-module debug/release tests,
two mock clients and a late joiner, full match outcomes, leave/rejoin and negative
controls. Run `bash scripts/check-r9-arena-probe.sh` for the Rojo-synced P/L/M
probe aliases, legacy S51–S60 checks, mutation controls and both Luau analyzer
solvers. These harnesses are headless and do not simulate Studio/Vinegar results.
See `docs/STUDIO_TODO.md` for the optional, UNRUN Round 4 fish/Windows-Studio probe recipe and the historical Studio results actually obtained. The owner decided no further Round 4 Studio testing; human playtesting is optional and not an acceptance criterion.
