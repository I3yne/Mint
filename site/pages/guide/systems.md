# Systems

## The problem

Some things exist once: the round manager, the shop, the score. In Luau that is a module with state, plus the questions modules always raise: who requires it first, when may it yield, which of two modules that need each other starts first, and what happens at shutdown.

## The smallest solution

```mint check id=rounds
--!strict
@server
extends System
className Rounds
service Players

reactive var Number: number = 0
signal Started(number: number)

func _ready()
    print("rounds ready")
end

func Begin()
    Number += 1
    Started:Fire(Number)
end

on Players.PlayerAdded(player: Player)
    if Number == 0 then
        Begin()
    end
end

on Shutdown()
    print("last round was", Number)
end
```

`extends System` makes the file a singleton. Everything in it is static: other files write `Rounds.Begin()` and `Rounds.Number`, and connect with `Rounds.Started:Connect(...)`.

## Order

A System that uses another System depends on it, and Mint works out the order:

```mint check id=scores project=deps
--!strict
@server
extends System
className Scores

var Total: number = 0

func _ready()
    task.wait(0.1)
    Total = 10
end
```

```mint check id=board project=deps
--!strict
@server
extends System
className Board

func _ready()
    print("the total is already", Scores.Total)
end
```

`Board` reads `Scores`, so `Scores` finishes its `_ready` first, even though it yields. Systems that do not depend on each other start at the same time. `mint build --verbose` prints the layers. Two Systems that need each other are a build error ([`MINT0601`](../reference/errors#MINT0601)): move the shared state into a third, or connect them with a signal.

At shutdown the order is reversed: `Board` first, then `Scores`.

## What it compiles to

A System becomes a module that returns one table of functions and fields, with no constructor. Its start-up and shutdown functions are registered by the generated bootstrap script:

```luau generated=rounds out=server/MintBootstrap.server.luau
--!strict
-- [mint] generated bootstrap
local Mint = require(game:GetService("ReplicatedStorage").MintShared.Mint.Mint)
local _ = require(script.Parent.Classes)
local __mint_system_0 = (require(script.Parent.Rounds) :: any)
local __mint_schedule = require(game:GetService("ReplicatedStorage").MintShared.Mint.MintSchedule)
Mint.configure(__mint_schedule :: any)
if __mint_system_0.__mint_phase_PreStartup then Mint.registerPhase("PreStartup", "Rounds", __mint_system_0.__mint_phase_PreStartup) end
if __mint_system_0.__mint_phase_PostStartup then Mint.registerPhase("PostStartup", "Rounds", __mint_system_0.__mint_phase_PostStartup) end
local __mint_startup_layers = {
    { { name = "Rounds", run = __mint_system_0.__mint_phase_Startup or function() end }, },
}
local __mint_shutdown_layers = {
    { { name = "Rounds", run = __mint_system_0.__mint_phase_Shutdown or function() end }, },
}
game:BindToClose(function() Mint.runSystemShutdown(__mint_shutdown_layers, 25) end)
Mint.runPhases(10, __mint_startup_layers)
```

## Watch for

- **`_init` of a System must not yield and must not touch another System.** It runs when the module is first required, before any ordering exists. Put that work in `_ready`.
- **`on Shutdown` is server only**, and all Systems share one time budget (`shutdownTimeout`, 25 seconds by default).
- **A slow start is reported, not stopped.** A layer that takes longer than `startupWarnSeconds` prints a warning that names the System still running.
- **A System has no `new`, no `Destroy`, no pooling, no tags, no subclasses.**
- **A reactive field of a System fires `Changed` for writes from Mint code**, including `Rounds.Number = 5` in another class. Writes from plain Luau are not seen.

## Verified

Dependency order, concurrent start, the warning and shutdown are covered by headless tests in Lune. In Roblox Studio the owner ran a System that yields in `_ready` with a dependent System waiting for it, and the shutdown order of the two on Stop. A handler that outlasts `shutdownTimeout` has never been run in Studio. See the [verification status](../project/verification#systems).
