# Timers, tweens, springs

Three small helpers that Mint imports when you name them. They are ordinary modules; the [runtime API](../reference/runtime/) lists everything in them.

## Timers

**The problem.** `task.delay` cannot be cancelled by the object that started it, so a destroyed object's timer still fires.

```mint check id=bomb
--!strict
className Bomb

var Armed: boolean = true

func _init(fuse: number)
    local timer = Timer.after(fuse, function()
        Explode()
    end)
    maid:Add(function()
        timer:Cancel()
    end)
end

func Explode()
    if Armed then
        print("boom")
    end
end
```

`Timer.after(seconds, fn)` fires once, `Timer.every(seconds, fn)` repeatedly. Both return a handle with `Cancel()`. Giving the cancel to the `maid` ties the timer to the object's life.

All timers share one Heartbeat connection. A timer never fires early: it fires on the first frame at or after its time. A repeating timer fires at most once per frame.

## Tweens

```mint check id=fader
--!strict
@client
className Fader

func FadeOut(frame: Frame)
    TweenHelper.play(frame, TweenInfo.new(0.3), { BackgroundTransparency = 1 }, maid)
end
```

`TweenHelper.play(instance, info, goals, maid?)` creates the tween, plays it and returns it. With the `maid`, the tween is cancelled when the object is destroyed.

## Springs

```mint check id=follower
--!strict
@client
className Follower

var Offset: Spring.Spring<number> = Spring.new(0, 120, 14)

func MoveTo(target: number)
    Offset.Target = target
end

on RenderStepped(dt: number)
    local position = Offset:Step(dt)
    print(position)
end
```

`Spring.new(initial, stiffness, damping)` works on numbers, `Vector2` and `Vector3`. Set `Target`, call `Step(dt)` every frame, use the returned position. `Spring.critical(initial, stiffness)` picks the damping that settles without overshoot.

## What it compiles to

```luau generated=bomb
--!strict
local Timer = require(script.Parent.Mint.Timer); local __mint_Object = require(script.Parent.Mint.Object); local __mint_Maid = require(script.Parent.Mint.Maid); local Bomb = {} :: any; Bomb.__index = Bomb; Bomb.__mint = true; Bomb.Destroy = __mint_Object.Destroy; Bomb.HasTag = __mint_Object.HasTag;



function Bomb._init(self: BombInternal, fuse: number)
    local timer = Timer.after(fuse, function()
        self:Explode()
    end)
    self.maid:Add(function()
        timer:Cancel()
    end)
end

function Bomb.Explode(self: BombInternal)
    if self.Armed then
        print("boom")
    end
end
-- [mint] generated
export type Bomb = { Armed: boolean, Destroy: (self: Bomb) -> (), HasTag: (self: Bomb, tag: string) -> boolean, _init: (self: Bomb, fuse: number) -> (), Explode: (self: Bomb) -> () }
type BombInternal = Bomb & { maid: __mint_Maid.Maid }
function Bomb.new(fuse: number): Bomb
    local self = (setmetatable({ Armed = true } :: any, Bomb) :: any) :: BombInternal
    self.maid = __mint_Maid.new() :: any
    self:_init(fuse)
    return self
end
function Bomb.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Bomb or (type(mt) == "table" and mt.__parent == Bomb)
end
function Bomb.cast(obj: any): Bomb?
    if Bomb.is(obj) then return obj :: Bomb end
    return nil
end
type BombClass = { new: (fuse: number) -> Bomb, is: (obj: any) -> boolean, cast: (obj: any) -> Bomb?, Destroy: (self: Bomb) -> (), HasTag: (self: Bomb, tag: string) -> boolean, _init: (self: Bomb, fuse: number) -> (), Explode: (self: Bomb) -> () }
return Bomb :: BombClass
```

The only trace of the helper is one `require` on the header line.

## Watch for

- **Cancel what you start.** A timer is not tied to an object unless you give its cancel to the `maid`.
- **Right after Play in Studio, timers are late.** Studio delays frames for the first seconds of a session; every timer is affected, `task.delay` too.
- **`TableUtil` cannot be named in a `.mint` file** in this version: of the runtime's helpers, only `Timer`, `Spring` and `TweenHelper` are imported by name. See its [reference page](../reference/runtime/tableutil).

## Verified

Covered by the tests of the gate and Lune runs. Timers, springs and tweens were run in Roblox Studio by the owner. A `Timer.after(0.5, ...)` fired between 0.503 and 0.549 seconds once the session had settled, never early. In the first seconds after Play it fired up to two seconds late, and so did a plain `task.delay`: that is Studio, not the timer. See the [verification status](../project/verification#timers).
