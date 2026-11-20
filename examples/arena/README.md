# Mint arena dogfood

Build with `mint build examples/arena` and check with `mint check examples/arena`.
The included Rojo project maps generated server, shared and client modules to
Roblox services, and generated bootstraps start the Systems. `LobbySystem` waits
for two players, then `WaveSystem` starts the match, spawns pooled `Enemy`
objects and starts another wave every ten seconds. `ScoreSystem` replicates the
score, wave and `MatchPhase` singleton. Enemy composes `Health` and `Movement`,
implements `Damageable`, and replicates its health. A client-side `EnemyView`
uses `@bind`, and `Hud` listens for singleton readiness and changes. The Input
plugin binds mouse/gamepad shooting and R/gamepad respawn.

This is an **instrumented gameplay skeleton**, not a complete playable shooter:
`Shoot` is rate/type validated, but the server currently damages the first live
enemy irrespective of aim or world geometry. The view stores health, without a
visual model or UI. Do not use this targeting logic for an adversarial game.
`Projectile` is a pooled logical damage object, not a moving physical projectile.
`Respawn` calls the server's character reload API. Two small `ProbeLifecycle*`
Systems also exercise yielding startup and shutdown ordering for the Studio pack. Server code owns damage, score,
and enemy lifecycle; clients must not be trusted to decide hits or damage.

Run `bash scripts/check-r8-arena.sh` for debug/release builds, Rojo builds,
both Luau solvers, and the headless generated-module scenario with two mock
clients and a late joiner. It exercises generated remote validation through a
mock transport, not real Roblox networking or Studio timing. The existing Net
runtime suite separately covers the real rate/transport implementation. The owner
verified S51–S58 and S60 in Studio through Vinegar; S59 registry data were flat,
but the corrected S59 verdict is headless-only. See `docs/STUDIO_TODO.md` for
results and remaining engine-only checks.
