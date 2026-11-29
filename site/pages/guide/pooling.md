# Pooling

## The problem

A game that fires hundreds of bullets a second creates and discards hundreds of tables a second, and the garbage collector pays for it.

## The smallest solution

One header line:

```mint check id=bullet
--!strict
className Bullet
pooled 64

var Speed: number = 0
var Distance: number = 0

func _init(speed: number)
    Speed = speed
end

on Heartbeat(dt: number)
    Distance += Speed * dt
    if Distance > 500 then
        self:Destroy()
    end
end
```

Nothing else changes: `Bullet.new(120)` and `bullet:Destroy()` as before. With `pooled`, `Destroy` puts the object into a pool and the next `new` takes it out, sets the fields to their defaults and runs `_init` again. The number is how many objects to create ahead; it is not a limit.

## What it compiles to

```luau generated=bullet
--!strict
local __mint_Pool = require(script.Parent.Mint.Pool); local __mint_Object = require(script.Parent.Mint.Object); local __mint_Schedule = require(script.Parent.Mint.MintSchedule); local __mint_Scheduler = require(script.Parent.Mint.Scheduler); __mint_Scheduler.configure(__mint_Schedule :: any); local Bullet = {} :: any; Bullet.__index = Bullet; Bullet.__mint = true; Bullet.Destroy = __mint_Object.Destroy; Bullet.HasTag = __mint_Object.HasTag;





function Bullet._init(self: BulletInternal, speed: number)
    self.Speed = speed
end

function Bullet.__on_Heartbeat_0(self: BulletInternal, dt: number)
    self.Distance += self.Speed * dt
    if self.Distance > 500 then
        self:Destroy()
    end
end

Bullet.__pool = __mint_Pool.new(64)
function Bullet.Destroy(self: any)
    if rawget(self, "__destroyed") then
        if Bullet.__debug then warn("double Destroy on pooled Bullet") end
        return
    end
    local __thread = rawget(self, "__mintReadyThread")
    if type(__thread) == "thread" and __thread ~= coroutine.running() and coroutine.status(__thread) == "suspended" then task.cancel(__thread) end
    __mint_Object.Destroy(self)
    if rawget(self, "__destroyed") then Bullet.__pool:Put(self) end
end
-- [mint] generated
export type Bullet = { Speed: number, Distance: number, Destroy: (self: Bullet) -> (), HasTag: (self: Bullet, tag: string) -> boolean, _init: (self: Bullet, speed: number) -> () }
type BulletInternal = Bullet & {  }
local __mint_batch_0 = __mint_Scheduler.register("Heartbeat", 0, Bullet, "__on_Heartbeat_0", false, "Bullet")
function Bullet.new(speed: number): Bullet
    local self = (setmetatable(Bullet.__pool:Take(), Bullet) :: any) :: BulletInternal
    self.Speed = 0
    self.Distance = 0
    local __mint_generation = rawget(self :: any, "__mintGeneration");
    self:_init(speed)
    if rawget(self :: any, "__mintGeneration") ~= __mint_generation or rawget(self :: any, "__destroyed") then return self end
    local __mint_ready_thread = task.spawn(function()
        if not __mint_Object.is(self) or rawget(self :: any, "__destroyed") then return end
        if rawget(self :: any, "__mintGeneration") ~= __mint_generation then return end
        __mint_Scheduler.add(__mint_batch_0, self)
    end)
    if rawget(self :: any, "__mintGeneration") == __mint_generation and not rawget(self :: any, "__destroyed") then rawset(self :: any, "__mintReadyThread", __mint_ready_thread) elseif coroutine.status(__mint_ready_thread) == "suspended" then task.cancel(__mint_ready_thread) end
    return self
end
function Bullet.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Bullet or (type(mt) == "table" and mt.__parent == Bullet)
end
function Bullet.cast(obj: any): Bullet?
    if Bullet.is(obj) then return obj :: Bullet end
    return nil
end
type BulletClass = { new: (speed: number) -> Bullet, is: (obj: any) -> boolean, cast: (obj: any) -> Bullet?, Destroy: (self: Bullet) -> (), HasTag: (self: Bullet, tag: string) -> boolean, _init: (self: Bullet, speed: number) -> () }
return Bullet :: BulletClass
```

## Watch for

**The one rule: after `Destroy`, the object is not yours.** The same table may already be a different bullet.

```mint no-check reason="shows a mistake; the commented line is the bug"
local bullet = Bullet.new(120)
bullet:Destroy()
-- print(bullet.Distance)   -- wrong: this may be another bullet by now
```

Typical ways to break the rule:

- keeping the object in a list after destroying it;
- a callback (`task.delay`, a connection) that captured the object and runs later;
- two owners that both call `Destroy`. A second call on an object that is still in the pool does nothing; a second call that comes after the pool handed the table out again destroys someone else's object.

A debug build has one runtime lint for this: [`double-destroy-pooled`](../reference/lints#double-destroy-pooled) reports a `Destroy` on an object that is already in the pool. Nothing reports a read of a pooled object after `Destroy`: the lint [`use-after-destroy`](../reference/lints#use-after-destroy) covers classes that are **not** pooled. So a mistake with a pooled object can be silent, in both build modes.

Also:

- **Fields are reset, other state is not.** Something you attached to the object outside its fields survives into its next life.
- **A System cannot be pooled**, and a class bound with `@bind` cannot either.

## Verified

Covered by the tests of the gate and Lune runs. The pooled life cycle and reuse were run in Roblox Studio in the first round of sessions; the second `Destroy` on a pooled object, with the lint at `deny`, was run in Studio in debug and release in the latest session. See the [verification status](../project/verification#pooling).
