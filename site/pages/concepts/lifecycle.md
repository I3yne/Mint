# Lifecycle and ordering

What runs when: for one object, for the whole game at start-up, every frame, and at shutdown.

## One object

```mint check id=life project=life
--!strict
className Turret

local function computeRange(): number
    task.wait()
    return 50
end

var Ammo: number = 0
@ready var Range: number = computeRange()

func _init(ammo: number)
    Ammo = ammo
end

func _ready()
    print("ready with range", Range)
end

on Heartbeat(dt: number)
    Ammo += 0
end

func _destroy()
    print("turret removed")
end
```

1. `Turret.new(10)` sets the fields to their defaults and runs `_init(10)`, synchronously. `new` returns the object. `_init` must not yield.
2. The ready phase follows in a new thread: `@ready` fields are evaluated (they may yield), the object's handlers are connected, and `_ready` runs.
3. From then on the object's handlers run: its frame handlers every frame, its signal handlers when the signal fires.
4. `turret:Destroy()` runs `_destroy`, then the destruction of what the object owns (`has` fields), then disconnects the handlers and cleans the `maid`. A second `Destroy` does nothing.

With components (`use`), the `_init` and `_ready` of each component run before the host's, in the order of the `use` line. Destruction is the other way round: the host first, then the components in reverse.

With `pooled`, `Destroy` returns the object to the pool, and a later `new` reuses it: defaults again, `_init` again. If an object is destroyed and reused before its ready phase ran, the stale ready work is dropped.

## Start-up

The generated bootstrap script of each side (`MintBootstrap`) runs this sequence once:

1. It registers the remotes and the client views (`MintRemotes.load()`), when the project has any, so that they exist before any of your start-up code runs.
2. It requires the registry, which loads the classes. A System's `_init` runs when its module is required.
3. `on PreStartup` handlers run.
4. `on Startup`: the Systems start, layer by layer. A System that uses another System starts after it; Systems that do not depend on each other start concurrently. For each System, `_ready` runs, then its own `on Startup`. The `on Startup` handlers of ordinary classes run in this phase too.
5. `on PostStartup` handlers run.
6. `Mint.started` becomes true and `Mint.Started` fires.
7. With the `replication` plugin, a client now tells the server it is ready and receives the current state of every replicated object. See [The replication model](./replication).

A phase or a layer of Systems that takes longer than `startupWarnSeconds` (default 10) produces a warning that names what is still running. `mint build --verbose` prints the layers.

With `bootstrap = false` no bootstrap script is written. You then require `MintLifecycle` from `out/<side>/` yourself and call `.load()`, call `MintRemotes.load()` once per side, and call `Mint.runPhases(...)`.

## Every frame

All objects of a class that handle the same frame event share one connection to the engine. The scheduler calls the classes in an order that respects `before`, `after` and `priority`, and inside a class it calls the handler for each live object.

Errors are isolated: an error in one handler does not stop the others. A debug build isolates per object and prints a report; a release build isolates per class batch, which is cheaper. The numbers are in [Performance notes](./performance).

## Shutdown

`on Shutdown` exists on the server. The bootstrap registers `game:BindToClose`. When the server closes, the Systems shut down in the reverse of their start-up order, with independent ones running concurrently. One budget, `shutdownTimeout` (default 25 seconds), covers the whole sequence; Roblox itself allows about 30 seconds. An error in one handler is reported and the others still run.

## What has been seen in Studio

Run in Roblox Studio by the project's owner, as recorded in the repository: the start-up phases through the bootstrap, a ready phase with a yielding `_ready`, a System that waits for the System it depends on, and the shutdown order of two dependent Systems when the Stop button is pressed.

Never verified in Studio: a shutdown handler that takes longer than `shutdownTimeout`, the total shutdown time, a server-initiated kick, and the clean-up on a client when the player disconnects. The [verification status](../project/verification) lists each item with its record.
