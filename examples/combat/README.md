# Combat example

A small server/client/shared project combining enum and struct modules, a pooled tracked-tag combatant, reactive health, a `Hit` signal, a Heartbeat handler, startup, exhaustive `match`, and the client Input plugin.

From the repository root run:

```sh
mint build examples/combat
mint check examples/combat
rojo build examples/combat/default.project.json -o combat.rbxlx
```

The generated bootstrap runs startup on each side. Sync the Rojo project into Studio, then create a `Combatant` on the server or a `CombatInput` on the client as shown in `docs/STUDIO_TODO.md` S24. The input action supports F, mouse button 1, gamepad X, and a touch button. Always call `Destroy` on pooled objects and never retain a reference after destroying it.

For a headless mock-based smoke test run `mint build examples/combat --target lune` and `cd examples/combat && lune run run.luau`. This tests compiler/runtime integration, not Roblox physics, input devices, or replication. The repository `scripts/check-examples.sh` verifies both examples in temporary directories, including both Luau solvers.
