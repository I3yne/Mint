# Into Roblox Studio

Mint writes files. [Rojo](https://rojo.space) is what turns files into Instances in Studio. This page is about that last step.

## Where things go

`mint init` writes this Rojo project, `default.project.json`:

```json
{
  "name": "MintProject",
  "tree": {
    "$className": "DataModel",
    "ReplicatedStorage": { "MintShared": { "$path": "out/shared" } },
    "ServerScriptService": { "MintServer": { "$path": "out/server" } },
    "StarterPlayer": { "StarterPlayerScripts": { "MintClient": { "$path": "out/client" } } }
  }
}
```

| Output | In the game | Seen by |
|---|---|---|
| `out/shared` | `ReplicatedStorage.MintShared` | server and clients |
| `out/server` | `ServerScriptService.MintServer` | server only |
| `out/client` | `StarterPlayer.StarterPlayerScripts.MintClient` | each client |

Mint reads this file to write correct `require` paths, so the two must agree. If you move a folder in the Rojo project, build again.

## Two ways to get there

**Live sync**, for everyday work. Two terminals:

```sh
mint build --watch
```

```sh
rojo serve
```

Then connect from the Rojo plugin in Studio. Saving a `.mint` file rebuilds `out/`, and Rojo sends the change to Studio.

**A place file**, for a quick look or to hand to someone:

```sh
mint build
rojo build default.project.json -o my-game.rbxlx
```

## Adding Mint to an existing place

Keep your place as it is and let Rojo manage only the three Mint folders: the project file above touches nothing else. Your existing scripts can `require` a generated module like any ModuleScript, for instance `require(game.ReplicatedStorage.MintShared.Hello)`.

One thing to know: objects created by code that Mint does not start are still Mint objects, but an error in such code is the engine's to print. The reports of [debug builds](../guide/debugging) cover code that Mint's scheduler and bootstrap call.

## Things that surprise people in Studio

These all come from the project's own Studio sessions.

- **The Command Bar is another world.** A `require` in the Command Bar gets its own copy of a module, with its own state. Reading a Mint module's counters from there shows zeros while the running game counts. Look at state from a Script in the game instead.
- **The first seconds after Play are slow.** Studio delays frames for the first few seconds of a Play session; gaps of one to two seconds were seen. That affects every timer, `task.delay` included, not only Mint's. Do not measure anything in that window.
- **A stale `out/` runs old code.** If you switch between debug and release, or pull changes, and Studio behaves like the old version, build again. `out/shared/MintBuildInfo.luau` says what the files on disk are.
- **Rojo does not keep attributes you set in Studio on a synced Script.** After a reconnect they are gone.
- **Under Vinegar on Linux**, Studio has less memory to work with. Add test clients one at a time.

## What was run in Studio

Parts of Mint have been run in Roblox Studio by the project's owner, in recorded sessions, and parts have not. The [verification status](../project/verification) lists them. Nothing on this site says "works in Studio" without such a record.
