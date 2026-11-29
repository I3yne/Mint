# Components and composition

## The problem

Health belongs to players, enemies and barrels. Inheritance would force a common parent on things that have nothing else in common. Copying the code three times is worse.

## The smallest solution

Write the shared part once as a component, and `use` it.

```mint check id=health project=compose
--!strict
extends Component
className Health

requires var hp: number
signal Died()

func TakeDamage(amount: number)
    hp -= amount
    if hp <= 0 then
        Died:Fire()
    end
end

func IsAlive(): boolean
    return hp > 0
end
```

```mint check id=barrel project=compose
--!strict
className Barrel
use Health

var hp: number = 20

func _ready()
    Died:Connect(function()
        print("the barrel breaks")
    end)
end
```

`Barrel` now has `TakeDamage`, `IsAlive` and the signal `Died`, as if they were written in `Barrel.mint`. `requires var hp: number` says what the component needs from its host; a host without it does not compile.

## What it compiles to

A component is compiled *into* each host. There is no component object at run time and no forwarding call:

```luau generated=barrel
--!strict
local __mint_component_0 = require(script.Parent.Health); local __mint_Object = require(script.Parent.Mint.Object); local __mint_Mint = require(script.Parent.Mint.Mint); local Barrel = {} :: any; Barrel.__index = Barrel; Barrel.__mint = true; Barrel.Destroy = __mint_Object.Destroy; Barrel.HasTag = __mint_Object.HasTag;




function Barrel._ready(self: BarrelInternal)
    self.Died:Connect(function()
        print("the barrel breaks")
    end)
end
-- [mint] generated
export type Barrel = __mint_component_0.Health & { hp: number, Destroy: (self: Barrel) -> (), HasTag: (self: Barrel, tag: string) -> boolean, _ready: (self: Barrel) -> () }
type BarrelInternal = Barrel & {  }
__mint_Mint.use(Barrel, __mint_component_0)
local __mint_host_destroy: any = nil
Barrel._destroy = function(self: any)
    local root = not rawget(self, "__mintCompositionDestroy")
    if root then rawset(self, "__mintCompositionDestroy", true) end
    if __mint_host_destroy then __mint_host_destroy(self) end
    local parent = rawget(Barrel, "__parent")
    local parent_destroy = if parent then rawget(parent, "_destroy") else nil
    if parent_destroy and not rawget(self, "__parentDestroyCalled") then parent_destroy(self); rawset(self, "__parentDestroyCalled", true) end
    if root then __mint_Mint.componentDestroyAll(Barrel, self); rawset(self, "__mintCompositionDestroy", nil) end
end
if Barrel.__methods then Barrel.__methods._destroy = Barrel._destroy end
function Barrel.new(): Barrel
    local self = (setmetatable({ hp = 20 } :: any, Barrel) :: any) :: BarrelInternal
    __mint_Mint.componentFields(Barrel, self)
    local __mint_signals = {  }
    __mint_Mint.componentSignals(Barrel, self, __mint_signals);
    (self :: any).__signals = __mint_signals;
    __mint_Mint.componentInit(Barrel, self)
    task.spawn(function()
        if not __mint_Object.is(self) or rawget(self :: any, "__destroyed") then return end
        __mint_Mint.componentReady(Barrel, self)
        self:_ready()
    end)
    return self
end
function Barrel.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Barrel or (type(mt) == "table" and mt.__parent == Barrel)
end
function Barrel.cast(obj: any): Barrel?
    if Barrel.is(obj) then return obj :: Barrel end
    return nil
end
type BarrelClass = { new: () -> Barrel, is: (obj: any) -> boolean, cast: (obj: any) -> Barrel?, Destroy: (self: Barrel) -> (), HasTag: (self: Barrel, tag: string) -> boolean, _ready: (self: Barrel) -> () }
return Barrel :: BarrelClass
```

## Owning another object

When the part should be a separate object, own it:

```mint check id=inventory project=owned
--!strict
className Inventory

var Items: { string } = {}

func Add(item: string)
    table.insert(Items, item)
end

func Count(): number
    return #Items
end
```

```mint check id=hero project=owned
--!strict
className Hero
has inventory := Inventory.new() delegates Add, Count
```

Each `Hero` creates its own `Inventory` and destroys it with itself. `delegates` adds `Hero:Add` and `Hero:Count`, which forward.

## Contracts

An interface says what a class can do without saying how:

```mint check id=iface project=contract name=Damageable
interface Damageable
func TakeDamage(amount: number)
end
```

```mint check id=crate project=contract
--!strict
className Crate
implements Damageable

var Planks: number = 4

func TakeDamage(amount: number)
    Planks -= amount
end
```

```mint check id=explosion project=contract
--!strict
className Blast

func Hit(target: any)
    if target is Damageable then
        target:TakeDamage(10)
    end
end
```

## Objects for tagged instances

A different thing with a similar name: the `component` plugin creates a Mint object for every Roblox instance that carries a CollectionService tag.

```mint check id=spinner plugins=component
--!strict
@client
@component("Spinner")
className Spinner

var Model: Instance = nil :: any

func _init(instance: Instance)
    Model = instance
end

on RenderStepped(dt: number)
    local part = Model :: BasePart
    part.CFrame *= CFrame.Angles(0, dt, 0)
end
```

Tag a part `Spinner` in Studio and it spins; remove the tag and the object is destroyed. `ComponentService.get(Spinner, part)` returns the object for an instance.

## Watch for

- **Component or owned object?** A component shares the host's fields and costs nothing at run time, and cannot be replaced per object. An owned object is independent and costs a table and a forwarding call.
- **Order.** Component `_init` and `_ready` run before the host's; destruction runs host first.
- **Not in components:** static members, `@ready` fields, dynamic or tracked tags, replicated fields. Put them on the host.
- **Two components with the same public member** do not compile; neither does a component whose member collides with the host's.
- **`@component` is unrelated to `extends Component`.** The first binds to tagged instances at run time; the second is composition at compile time.

## Verified

Composition, ownership and interfaces are covered by the tests of the gate and by Lune runs. In Roblox Studio the owner ran a probe that builds a host with a component, an owned object with a delegated method and an interface test, including the line of a traceback from inside a component. The `component` plugin with tagged instances was run in Studio in the first round of sessions. See the [verification status](../project/verification#components).
