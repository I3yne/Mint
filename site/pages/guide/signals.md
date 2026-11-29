# Signals and events

## The problem

Connecting to events in Luau means remembering every connection so that it can be disconnected. Forget one and an object that should be gone keeps reacting.

## The smallest solution

Declare signals; handle them with `on`. Mint connects when the object is ready and disconnects when it is destroyed.

```mint check id=door
--!strict
@server
className Door
service Players

var Open: boolean = false
signal Toggled(open: boolean)

func Toggle()
    Open = not Open
    Toggled:Fire(Open)
end

on Toggled(open: boolean)
    print("the door is", if open then "open" else "closed")
end

on Players.PlayerRemoving(player: Player)
    print(player.Name, "left; closing")
    Open = false
end
```

Three kinds of thing can follow `on`:

| Form | Handles |
|---|---|
| `on Toggled(...)` | a signal of this class |
| `on Players.PlayerRemoving(...)` | an event of a Roblox service named in `service` |
| `on Heartbeat(dt)`, `on Startup()` | a frame event or a start-up phase; see [Lifecycle and ordering](../concepts/lifecycle) |

From outside, a signal is a field: `door.Toggled:Connect(function(open) ... end)`. That connection is yours to manage; give it to a `maid`.

## Reactive fields

A field that should announce its changes:

```mint check id=meter
--!strict
className Meter

reactive var Level: number = 0

func Fill(amount: number)
    Level = math.min(Level + amount, 100)
end

on LevelChanged(new: number, old: number)
    print("level went from", old, "to", new)
end
```

`reactive var Level` creates the signal `LevelChanged(new, old)`. It fires when Mint code assigns a different value.

## What it compiles to

```luau generated=meter
--!strict
local __mint_Object = require(script.Parent.Mint.Object); local __mint_Maid = require(script.Parent.Mint.Maid); local __mint_Signal = require(script.Parent.Mint.Signal); local Meter = {} :: any; Meter.__index = Meter; Meter.__mint = true; Meter.Destroy = __mint_Object.Destroy; Meter.HasTag = __mint_Object.HasTag;



function Meter.Fill(self: MeterInternal, amount: number)
    do local __mint_old = self.Level; self.Level = math.min(self.Level + amount, 100); if self.Level ~= __mint_old then if rawget(self :: any, "__reactive_Level") then  else self.LevelChanged:Fire(self.Level, __mint_old) end end end
end

function Meter.__on_LevelChanged_0(self: MeterInternal, new: number, old: number)
    print("level went from", old, "to", new)
end
-- [mint] generated
export type Meter = { Level: number, Destroy: (self: Meter) -> (), HasTag: (self: Meter, tag: string) -> boolean, LevelChanged: __mint_Signal.Signal<number, number>, Fill: (self: Meter, amount: number) -> () }
type MeterInternal = Meter & { maid: __mint_Maid.Maid }
function Meter.new(): Meter
    local self = (setmetatable({ Level = 0, LevelChanged = __mint_Signal.new() } :: any, Meter) :: any) :: MeterInternal
    (self :: any).__signals = { self.LevelChanged :: any }
    self.maid = __mint_Maid.new() :: any
    task.spawn(function()
        if not __mint_Object.is(self) or rawget(self :: any, "__destroyed") then return end
        self.maid:Connect((self.LevelChanged :: any), function(...) if not __mint_Object.is(self) or rawget(self :: any, "__destroyed") or rawget(self :: any, "__destroying") then return end; (self :: any).__reactive_Level = true; local __ok, __error = pcall(Meter.__on_LevelChanged_0, self, ...); (self :: any).__reactive_Level = nil; if not __ok then error(__error, 0) end end)
    end)
    return self
end
function Meter.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Meter or (type(mt) == "table" and mt.__parent == Meter)
end
function Meter.cast(obj: any): Meter?
    if Meter.is(obj) then return obj :: Meter end
    return nil
end
type MeterClass = { new: () -> Meter, is: (obj: any) -> boolean, cast: (obj: any) -> Meter?, Destroy: (self: Meter) -> (), HasTag: (self: Meter, tag: string) -> boolean, Fill: (self: Meter, amount: number) -> () }
return Meter :: MeterClass
```

The assignment in `Fill` became a guarded write that fires the signal only when the value differs.

## Frame handlers

```mint check id=mover
--!strict
className Mover

var Position: number = 0
var Speed: number = 4

on Heartbeat(dt: number)
    Position += Speed * dt
end
```

A thousand `Mover` objects do not make a thousand connections. All objects of a class share one connection per event, and the scheduler calls the handler for each live object. An error in one object's handler does not stop the others.

## Watch for

- **`Changed` fires for Mint code only.** A plain Luau script that sets `meter.Level = 5` changes the value silently.
- **Handlers connect in the ready phase**, a moment after `new` returns. A signal fired inside `_init` is not seen by the object's own `on` handlers.
- **A handler that changes its own field** can call itself again. Guard against it.
- **Errors in signal handlers are the engine's to report.** The debug-build error reports cover frame handlers and start-up phases, not handlers of signals. See [Debugging](./debugging).

## Verified

Covered by the tests of the gate and Lune runs of the scheduler. In Roblox Studio the owner ran the signal library's behaviour and typing, the scheduler's ordering and cost, and a deliberate error in a frame handler in both build modes. See the [verification status](../project/verification#signals).
