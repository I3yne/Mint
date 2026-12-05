---
title: Language
outline: [2, 3]
---

# Language

Mint is Luau with class declarations and a few additions inside function bodies. This page lists every construct. For why and when to use each one, see the [guides](../guide/).

Every `mint` block on this page is compiled by the project's gate with the real compiler. A block marked *fragment* is a part of a file; the gate wraps it in a class before compiling. Each block of generated Luau was written by the compiler, not typed. The blocks are proved to compile; they are not run, and luau-lsp is not run on each one.

## Files

A `.mint` file declares exactly one thing: a class (the usual case), a [System](#systems), a [component](#components), an [interface](#interfaces), an [enum](#enums) or a [struct](#structs). A `.luau` file in the source directory is copied to the output unchanged.

A file has three parts, in this order:

1. an optional mode comment (`--!strict`) and annotations for the whole class (`@server`);
2. header lines, one per line;
3. members: fields, methods, signals, handlers, and ordinary top-level Luau (`local`, `local function`, `type`).

```mint check id=file-shape
--!strict
@server
className Counter

local STEP = 1

var Count: number = 0

func Increment(): number
    Count += STEP
    return Count
end
```

Mint's keywords are contextual: they have their meaning only at the beginning of a top-level line. Inside a function body, `local on = 1` and `string.match(...)` are ordinary Luau. The full list is in [Keywords and annotations](./keywords).

Start a file with `--!strict`. Mint has no type checker of its own; luau-lsp checks the generated Luau, and it checks a file without a mode comment in nonstrict mode, where most mistakes with `nil` are not reported. See [Strictness and lints](../guide/lints).

### Multi-line declarations and class types

Declarations (`var` type annotations and initializers, `func`, `signal` and `on` parameter lists and return types, `type` and `export type` aliases, `local` statements, and `struct` and `interface` members) may span multiple lines wherever Luau accepts them, and generated Luau preserves source line numbers:

```mint check id=multiline-decls
--!strict
className Waypoint

var Position: {
    x: number,
    y: number,
} = {
    x = 0,
    y = 0,
}

func Move(
    target: {
        x: number,
        y: number,
    }
)
    Position = target
end
```

Every class and component exports its public Luau structural type under its declared `className` (`export type Waypoint = { ... }`, plus `export type <FileStem> = <ClassName>` when `className` differs from the file stem), so other Mint files can use `Waypoint` directly as a field, parameter, or return type. A file named `init.mint` compiles to `<dir>/init.luau` following Rojo and Luau's directory-module convention (`<dir>.mint` and `<dir>/init.mint` on the same side report [`MINT0101`](./errors#MINT0101)).

## Headers

| Header | Meaning |
|---|---|
| `className Name` (or `name Name`) | The class name. Without it, the file name is used. |
| `extends Parent` | One parent class. `extends System` and `extends Component` are special, see below. |
| `service Players, RunService` | Roblox services the file uses by name. See [Roblox services](./services). |
| `package Greeter` | Packages the file uses by name. Entries live in `mint-packages.json`; `mint packages` lists them and `mint packages sync` writes entries from Wally's manifest. |
| `tags A, B` | Static tags of every object of the class. |
| `dynamic tags` | Allows `AddTag` and `RemoveTag` at run time. |
| `tracked tags A, B` | Makes the objects with these tags available through `Mint.getTagged`. |
| `pooled` or `pooled 32` | Destroyed objects are reused; the number is how many to create ahead. |
| `use Health, Movement` | Composes [components](#components) into the class. |
| `implements Damageable` | The class fulfils an [interface](#interfaces). |
| `has inventory := Inventory.new()` | An [owned field](#owned-fields). |

Headers come before the first member. `service` and `package` also take a block form: names separated by commas inside braces, one per line is the documented style, a trailing comma is allowed and the block may be empty (it declares nothing):

```mint fragment id=header-block
service {
    Players,
    RunService,
}

func Ping()
end
```

The same form works for `package`. The block is not compiled here: the snippet project has no `mint-packages.json`, so a declared package would not resolve.

```mint no-check reason="the snippet project has no mint-packages.json, so a declared package would not resolve"
package {
    Greeter,
    Promise,
}
```

## Sides

`@server` or `@client` on the first lines of a file places the class on one side. A class without either takes `defaultSide` from `mint.config` (`shared` by default), and a shared class is available on both sides.

A server class cannot be referenced from client or shared code, and the reverse ([`MINT0901`](./errors#MINT0901)). The one exception is a class with [remotes](#remotes) or [replicated fields](#replicated-fields): the other side sees a generated facade of it.

## Fields

```mint fragment id=fields
var Health: number = 100
var Speed := 12
private var Secret: string = "hidden"
static var Count: number = 0
reactive var Energy: number = 10
```

- `var Name: Type = value` declares a field of every object.
- `var Name := value` infers the type for simple literals and known Roblox constructors (`Vector3.new(...)`). Give the type yourself for anything else, especially tables.
- `private` keeps the field out of the class's exported type.
- `static` makes one value for the class instead of one per object.
- `reactive` generates a signal `<Name>Changed(new, old)` that fires when a method or handler of Mint code assigns a different value. See [Signals](#signals).
- Modifiers are written in the order `private`, `static`, `reactive`.

Inside a method, a bare field name means the field of this object: `Health -= 1` is `self.Health -= 1`. A local, parameter or loop variable must not have the name of a member.

A field marked `@ready` gets its value in the ready phase instead of in the constructor, so its initializer may yield:

```mint fragment id=ready-field header="service Workspace"
@ready var Spawn: Instance = Workspace:WaitForChild("Spawn")
```

## Methods

```mint fragment id=methods members="var Health: number = 100"
func Damage(amount: number)
    Health = Clamp(Health - amount)
end

private func Clamp(value: number): number
    return math.clamp(value, 0, 100)
end

static func Describe(): string
    return "an object with health"
end
```

- `func` declares a method. A bare call of a method of the same class, `Clamp(x)`, means `self:Clamp(x)`.
- `private func` is not in the exported type.
- `static func` belongs to the class; it has no `self` and cannot use instance members.
- In a subclass, `override func` replaces a method of the parent, and `super.Method(...)` calls the parent's version. It is `super.Method`, with a dot.
- A method cannot be used as a value by its bare name; wrap it: `function() Damage(1) end`.

Parameters can have default values: `func _init(start: number = 100)`.

## Construction and destruction

`_init`, `_ready` and `_destroy` are the lifecycle methods.

```mint check id=lifecycle
--!strict
className Crate

var Contents: string = "nothing"

func _init(contents: string)
    Contents = contents
end

func _ready()
    print("crate is ready:", Contents)
end

func _destroy()
    print("crate is gone")
end
```

What the compiler writes for this file (a release build):

```luau generated=lifecycle
--!strict
local __mint_Object = require(script.Parent.Mint.Object); local Crate = {} :: any; Crate.__index = Crate; Crate.__mint = true; Crate.Destroy = __mint_Object.Destroy; Crate.HasTag = __mint_Object.HasTag;



function Crate._init(self: CrateInternal, contents: string)
    self.Contents = contents
end

function Crate._ready(self: CrateInternal)
    print("crate is ready:", self.Contents)
end

function Crate._destroy(self: CrateInternal) if rawget(self :: any, "__destroying") and (getmetatable(self :: any) :: any)._destroy ~= Crate._destroy then rawset(self :: any, "__parentDestroyCalled", true) end;
    print("crate is gone")
end
-- [mint] generated
export type Crate = { Contents: string, Destroy: (self: Crate) -> (), HasTag: (self: Crate, tag: string) -> boolean, _init: (self: Crate, contents: string) -> (), _ready: (self: Crate) -> (), _destroy: (self: Crate) -> () }
type CrateInternal = Crate & {  }
function Crate.new(contents: string): Crate
    local self = (setmetatable({ Contents = "nothing" } :: any, Crate) :: any) :: CrateInternal
    self:_init(contents)
    task.spawn(function()
        if not __mint_Object.is(self) or rawget(self :: any, "__destroyed") then return end
        self:_ready()
    end)
    return self
end
function Crate.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Crate or (type(mt) == "table" and mt.__parent == Crate)
end
function Crate.cast(obj: any): Crate?
    if Crate.is(obj) then return obj :: Crate end
    return nil
end
type CrateClass = { new: (contents: string) -> Crate, is: (obj: any) -> boolean, cast: (obj: any) -> Crate?, Destroy: (self: Crate) -> (), HasTag: (self: Crate, tag: string) -> boolean, _init: (self: Crate, contents: string) -> (), _ready: (self: Crate) -> (), _destroy: (self: Crate) -> () }
return Crate :: CrateClass
```

- `Crate.new("apples")` creates an object; the arguments are those of `_init`. `_init` runs at once and must not yield ([`MINT0420`](./errors#MINT0420) warns).
- `_ready` runs afterwards, in a new thread, and may yield. `@ready` fields are set there.
- `object:Destroy()` runs `_destroy`, disconnects the object's handlers and cleans its `maid`. Call `Destroy` on every object you create.
- `maid` is a cleanup container that exists when the file mentions it: `maid:Add(connection)`.

Every class also gets `Crate.is(value)` and `Crate.cast(value)`. See [Type tests](#type-tests).

## Inheritance

```mint check id=animal project=inherit
--!strict
className Animal

var Name: string = "animal"

func _init(name: string)
    Name = name
end

func Speak(): string
    return Name .. " makes a sound"
end
```

```mint check id=dog project=inherit
--!strict
className Dog
extends Animal

override func Speak(): string
    return super.Speak() .. ": woof"
end
```

A class extends one class. `Dog.new("Rex")` uses the `_init` of `Animal`, because `Dog` has none of its own. Classes are found by name anywhere in the project; there are no import lines.

## Signals

```mint fragment id=signals
signal Hurt(amount: number)
reactive var Energy: number = 10

func Damage(amount: number)
    Energy -= amount
    Hurt:Fire(amount)
end

on Hurt(amount: number)
    print("hurt by", amount)
end

on EnergyChanged(new: number, old: number)
    print("energy", old, "->", new)
end
```

- `signal Name(parameters)` declares a signal of every object. Fire it with `Name:Fire(...)`; from outside, `object.Name:Connect(callback)`.
- `on Name(...)` is a handler. Handlers of the object's own signals are connected in the ready phase and disconnected on `Destroy`.
- A `reactive var` fires its `Changed` signal for assignments in Mint methods and handlers, and only when the value differs. A write from ordinary Luau is not seen.

## Event handlers

`on` also handles engine events, service events and the start-up phases.

```mint check id=handlers
--!strict
@server
className Greeter
service Players

var Seen: number = 0

on Players.PlayerAdded(player: Player)
    Seen += 1
    print("hello", player.Name)
end

on Heartbeat(dt: number)
    if Seen > 100 then
        print("busy", dt)
    end
end

on Startup()
    print("the game has started")
end
```

The generated module: each handler becomes a function; the class registers its frame handler with the scheduler and its start-up handler with the phase list.

```luau generated=handlers
--!strict
local __mint_Object = require(game:GetService("ReplicatedStorage").MintShared.Mint.Object); local __mint_Maid = require(game:GetService("ReplicatedStorage").MintShared.Mint.Maid); local __mint_Schedule = require(game:GetService("ReplicatedStorage").MintShared.Mint.MintSchedule); local __mint_Scheduler = require(game:GetService("ReplicatedStorage").MintShared.Mint.Scheduler); __mint_Scheduler.configure(__mint_Schedule :: any); local __mint_Mint = require(game:GetService("ReplicatedStorage").MintShared.Mint.Mint); __mint_Mint.configure(__mint_Schedule :: any); local Greeter = {} :: any; Greeter.__index = Greeter; Greeter.__mint = true; Greeter.Destroy = __mint_Object.Destroy; Greeter.HasTag = __mint_Object.HasTag;

local Players = game:GetService("Players");



function Greeter.__on_Players_PlayerAdded_0(self: GreeterInternal, player: Player)
    self.Seen += 1
    print("hello", player.Name)
end

function Greeter.__on_Heartbeat_1(self: GreeterInternal, dt: number)
    if self.Seen > 100 then
        print("busy", dt)
    end
end

function Greeter.__on_Startup_2()
    print("the game has started")
end
-- [mint] generated
export type Greeter = { Seen: number, Destroy: (self: Greeter) -> (), HasTag: (self: Greeter, tag: string) -> boolean }
type GreeterInternal = Greeter & { maid: __mint_Maid.Maid }
__mint_Mint.registerPhase("Startup", "Greeter", Greeter.__on_Startup_2)
local __mint_batch_0 = __mint_Scheduler.register("Heartbeat", 0, Greeter, "__on_Heartbeat_1", false, "Greeter")
function Greeter.new(): Greeter
    local self = (setmetatable({ Seen = 0 } :: any, Greeter) :: any) :: GreeterInternal
    self.maid = __mint_Maid.new() :: any
    task.spawn(function()
        if not __mint_Object.is(self) or rawget(self :: any, "__destroyed") then return end
        self.maid:Connect((Players.PlayerAdded :: any), function(...) if not __mint_Object.is(self) or rawget(self :: any, "__destroyed") or rawget(self :: any, "__destroying") then return end; Greeter.__on_Players_PlayerAdded_0(self, ...) end)
        __mint_Scheduler.add(__mint_batch_0, self)
    end)
    return self
end
function Greeter.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Greeter or (type(mt) == "table" and mt.__parent == Greeter)
end
function Greeter.cast(obj: any): Greeter?
    if Greeter.is(obj) then return obj :: Greeter end
    return nil
end
type GreeterClass = { new: () -> Greeter, is: (obj: any) -> boolean, cast: (obj: any) -> Greeter?, Destroy: (self: Greeter) -> (), HasTag: (self: Greeter, tag: string) -> boolean }
return Greeter :: GreeterClass
```

| Handler | When it runs |
|---|---|
| `on Heartbeat(dt)`, `on Stepped(time, dt)`, `on PreSimulation(dt)`, `on PostSimulation(dt)`, `on PreAnimation(dt)` | Every frame, on either side, for every live object of the class. All objects of a class share one connection. |
| `on RenderStepped(dt)`, `on PreRender(dt)` | Every frame, on a client only. |
| `on Players.PlayerAdded(player)` | A service event: `Service.Event`, with the service named in a `service` header. |
| `on PreStartup()`, `on Startup()`, `on PostStartup()` | Once, in the start-up sequence. See [Lifecycle and ordering](../concepts/lifecycle). |
| `on Shutdown()` | Server only: when the server closes. |

The frame events and their sides are the list in `data/events.json` of the repository, which was taken from Roblox's API dump.

An event that does not exist on the class's side is [`MINT0710`](./errors#MINT0710).

A frame handler can be ordered against another class's handler of the same event:

```mint check id=order-a project=order
--!strict
className Physics

on Heartbeat(dt: number)
    print("physics", dt)
end
```

```mint check id=order-b project=order
--!strict
className Effects

on Heartbeat(dt: number) after Physics priority 2
    print("effects", dt)
end
```

`before X`, `after X` and `priority n` are allowed. A cycle is [`MINT0703`](./errors#MINT0703).

## Tags

```mint check id=tags
--!strict
className Torch
tags Flammable
dynamic tags
tracked tags Burning

func Ignite()
    AddTag("Burning")
end

func IsBurning(): boolean
    return HasTag("Burning")
end

static func CountBurning(): number
    return #Mint.getTagged("Burning")
end
```

These tags are Mint's own, on Mint objects. They are not CollectionService tags; for those see [`@component`](#tagged-instances).

## Pooling

```mint check id=pooled
--!strict
className Bullet
pooled 64

var Speed: number = 100

func _init(speed: number)
    Speed = speed
end
```

The generated constructor takes objects from the pool:

```luau generated=pooled
--!strict
local __mint_Pool = require(script.Parent.Mint.Pool); local __mint_Object = require(script.Parent.Mint.Object); local Bullet = {} :: any; Bullet.__index = Bullet; Bullet.__mint = true; Bullet.Destroy = __mint_Object.Destroy; Bullet.HasTag = __mint_Object.HasTag;




function Bullet._init(self: BulletInternal, speed: number)
    self.Speed = speed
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
export type Bullet = { Speed: number, Destroy: (self: Bullet) -> (), HasTag: (self: Bullet, tag: string) -> boolean, _init: (self: Bullet, speed: number) -> () }
type BulletInternal = Bullet & {  }
function Bullet.new(speed: number): Bullet
    local self = (setmetatable(Bullet.__pool:Take(), Bullet) :: any) :: BulletInternal
    self.Speed = 100
    local __mint_generation = rawget(self :: any, "__mintGeneration");
    self:_init(speed)
    if rawget(self :: any, "__mintGeneration") ~= __mint_generation or rawget(self :: any, "__destroyed") then return self end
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

`Bullet.new(...)` takes an object from the pool when one is free, and `Destroy` returns it. Fields get their defaults again and `_init` runs again. **Never keep a reference to a pooled object after `Destroy`**: the same table may already be another bullet. A debug build detects some uses after `Destroy`; it cannot make them safe.

## Systems

A System is a singleton: one module, no objects.

```mint check id=system
--!strict
@server
extends System
className Matchmaker
service Players

reactive var Queued: number = 0
signal RoundStarted(round: number)

func _ready()
    print("matchmaker ready")
end

func Add()
    Queued += 1
    if Queued >= 2 then
        RoundStarted:Fire(1)
    end
end

on Players.PlayerAdded(player: Player)
    Add()
end

on Shutdown()
    print("closing with", Queued, "queued")
end
```

A System compiles to one table without a constructor:

```luau generated=system
--!strict
local Players = game:GetService("Players"); local __mint_Signal = require(game:GetService("ReplicatedStorage").MintShared.Mint.Signal); local __mint_Maid = require(game:GetService("ReplicatedStorage").MintShared.Mint.Maid); local Matchmaker = {} :: any; Matchmaker.RoundStarted = __mint_Signal.new(); Matchmaker.QueuedChanged = __mint_Signal.new(); Matchmaker.maid = __mint_Maid.new(); 




Matchmaker.Queued = 0


function Matchmaker._ready()
    print("matchmaker ready")
end

function Matchmaker.Add()
    do local __mint_old = Matchmaker.Queued; Matchmaker.Queued += 1; if Matchmaker.Queued ~= __mint_old then if rawget(Matchmaker :: any, "__reactive_Queued") then  else Matchmaker.QueuedChanged:Fire(Matchmaker.Queued, __mint_old) end end end
    if Matchmaker.Queued >= 2 then
        Matchmaker.RoundStarted:Fire(1)
    end
end

function Matchmaker.__mint_handler_2(player: Player)
    Matchmaker.Add()
end

function Matchmaker.__mint_handler_3()
    print("closing with", Matchmaker.Queued, "queued")
end

export type Matchmaker = { Queued: number, RoundStarted: __mint_Signal.Signal<number>, QueuedChanged: __mint_Signal.Signal<number, number>, _ready: () -> (), Add: () -> () }
function Matchmaker.__mint_cleanup() Matchmaker.maid:Destroy() end
function Matchmaker.__mint_phase_Startup() Matchmaker._ready() end
function Matchmaker.__mint_phase_Shutdown() local __mint_ok, __mint_error = pcall(function() Matchmaker.__mint_handler_3() end); Matchmaker.__mint_cleanup(); if not __mint_ok then error(__mint_error, 0) end end
Matchmaker.maid:Connect((Players.PlayerAdded :: any), function(...) Matchmaker.__mint_handler_2(...) end)
return Matchmaker :: Matchmaker
```

Every field and function of a System is static. Another file calls `Matchmaker.Add()` and reads `Matchmaker.Queued`. There is no `new`, no `Destroy`, no pooling, no tags and no subclass of a System.

`_init` of a System runs when the module is first required: it must not yield and must not use another System. `_ready` runs in the start-up sequence and may do both. If System A uses System B, B is started first; a cycle between Systems is [`MINT0601`](./errors#MINT0601).

## Components {#components}

A component is a reusable part that is compiled into the classes that use it.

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
```

```mint check id=enemy project=compose
--!strict
className Enemy
use Health

var hp: number = 30
```

- `extends Component` makes the file a component. It cannot be constructed.
- `use Health` in a class adds the component's fields, methods, signals and handlers to that class. `Enemy` now has `TakeDamage` and `Died`.
- `requires var` and `requires func` name what the host must provide.
- A component may use other components, two levels deep.

Not supported in a component: static fields and methods, `@ready` fields, dynamic and tracked tags, replicated fields. Declare those on the host.

### Owned fields

```mint check id=inventory project=owned
--!strict
className Inventory

var Items: { string } = {}

func Add(item: string)
    table.insert(Items, item)
end
```

```mint check id=satchel project=owned
--!strict
className Satchel
has inventory := Inventory.new() delegates Add
```

`has` creates one owned object per host object and destroys it with the host. `delegates Add` gives the host a method `Add` that forwards to the owned object. The initializer must be a `Class.new(...)`.

### Interfaces

```mint check id=damageable project=iface name=Damageable
interface Damageable
func TakeDamage(amount: number)
end
```

```mint check id=wall project=iface
--!strict
className Wall
implements Damageable

var Strength: number = 10

func TakeDamage(amount: number)
    Strength -= amount
end
```

An interface lists methods and signals without bodies. A class that `implements` it must have compatible public members ([`MINT1314`](./errors#MINT1314)). `Damageable.is(value)` tests whether an object's class implements it.

## Enums {#enums}

```mint check id=enum project=data name=CombatState
enum CombatState
    Idle
    Fighting
    Defeated
end
```

An enum is its own file. Its members are strings: `CombatState.Idle`. The generated module also exports a type with the same name.

## Structs {#structs}

```mint check id=struct project=data name=DamageRecord
struct DamageRecord
    amount: number = 10
    state: CombatState = CombatState.Fighting
end
```

A struct is its own file: a table with typed fields and `DamageRecord.new(25)`, where trailing arguments with a default can be left out.

## match

```mint check id=match project=data
--!strict
className Fighter

var State: CombatState = CombatState.Idle

func Describe(): string
    match State
    case CombatState.Idle
        return "waiting"
    case CombatState.Fighting
        return "active"
    case CombatState.Defeated
        return "done"
    end
    return "unknown"
end
```

`match` matches one value against an enum. The arms are written `case Enum.Member` (several, comma-separated) and the compiler checks the names in scope. A match over an enum must name every member or have an `else` branch.

## Type tests {#type-tests}

```mint check id=is-a project=istest
--!strict
className Barrel

var Fuel: number = 5
```

```mint check id=is-b project=istest
--!strict
className Inspector

func FuelOf(thing: any): number
    if thing is Barrel then
        return thing.Fuel
    end
    return 0
end
```

`value is Class` is `Class.is(value)`. In an `if` or `elseif` whose condition is `x is Class`, with `x` a local or a parameter, `x` has the type `Class` inside the branch. If the branch assigns to `x`, there is no narrowing and Mint warns ([`MINT0331`](./errors#MINT0331)).

`Class.cast(value)` returns the value or `nil`.

## Built-in modules

`Timer`, `Spring` and `TweenHelper` are imported when a file names them; so is `Mint`. The modules of the enabled plugins (`Input`, `ComponentService`, `Net`) are too.

```mint check id=timer
--!strict
className Bomb

func _init()
    local handle = Timer.after(3, function()
        print("boom")
    end)
    maid:Add(function()
        handle:Cancel()
    end)
end
```

See the [runtime API](./runtime/) for each module.

## Plugins

The following annotations need a plugin, switched on in `mint.config` with `plugins = replication, component, input`.

### Remotes {#remotes}

Needs `replication`. `@remote` on a `static func` of a class with an explicit side makes it callable from the other side.

```mint check id=shop plugins=replication
--!strict
@server
className Shop

static var Revenue: number = 0

@remote(itemId = { maxLen = 32 })
static func Buy(player: Player, itemId: string)
    Revenue += 1
    print(player.Name, "bought", itemId)
end

@remote(timeout = 5, itemId = { maxLen = 32 })
static func PriceOf(player: Player, itemId: string): number
    return #itemId
end
```

- In a `@server` class, a remote is called by clients. Its first parameter is `player: Player`, filled in by the runtime; the client writes `Shop.Buy("sword")`.
- A remote with a return type is a request: the caller waits for the answer, at most `timeout` seconds, and gets `nil` on a timeout, a rejected call or an error.
- In a `@client` class, a remote is called by the server: `@remote` to one player (the server passes the player first), `@remote(to = all)` to everyone, `@remote(to = except)` to everyone but one.
- Parameters may be numbers, strings, booleans, `Vector2`, `Vector3`, `CFrame`, `Color3`, shared enums and structs, and optionals and arrays of these ([`MINT1004`](./errors#MINT1004)).
- Bounds are written on the annotation: `{ maxLen = 32 }` for a string, `{ min = 1, max = 99 }` for a number, `{ maxCount = 16 }` for an array. Without one, the default of `mint.config` applies and [`MINT1101`](./errors#MINT1101) says so.
- `reliable = false` uses an `UnreliableRemoteEvent`.

The runtime validates the types and bounds and rate-limits each player before your function runs. That is all it checks. See [Replication and security](../concepts/security).

### Replicated fields {#replicated-fields}

Needs `replication`. `@replicated` on a field of a `@server` class sends its value to every client.

```mint check id=replicated plugins=replication
--!strict
@server
@replicated
className Beacon

@replicated var Charge: number = 0
@replicated var Log: { string } = {}

func Add(amount: number)
    Charge += amount
end

func Note(text: string)
    table.insert(Log, text)
    replicate(Log)
end
```

The generated class, with a mark at each write. `table.insert` on a replicated field is marked by the compiler; the `replicate(Log)` after it adds a second, explicit mark:

```luau generated=replicated
--!strict
local __mint_Object = require(game:GetService("ReplicatedStorage").MintShared.Mint.Object); local __mint_Rep = require(game:GetService("ReplicatedStorage").MintShared.Mint.Replication); local Beacon = {} :: any; Beacon.__index = Beacon; Beacon.__mint = true; Beacon.Destroy = __mint_Object.Destroy; Beacon.HasTag = __mint_Object.HasTag; Beacon.__repId = 1297614393; Beacon.__repName = "Beacon"; __mint_Rep.describe(1297614393, "Beacon", { "Charge", "Log" }, 20); local __rmark = __mint_Rep.mark(Beacon); Beacon.__rregister = __mint_Rep.register; Beacon.__runregister = __mint_Rep.unregister;




local function __def_Log() return {} end

function Beacon.Add(self: BeaconInternal, amount: number)
    do local __rold1 = self.Charge; self.Charge += amount; if self.Charge ~= __rold1 then __rmark(self, 0) end end
end

function Beacon.Note(self: BeaconInternal, text: string)
    do __rmark(self, 1) end; table.insert(self.Log, text)
    do __rmark(self, 1) end
end

function Beacon.Destroy(self: any)
    if rawget(self, "__destroyed") then return end
    if rawget(self, "__mintReplicated") then Beacon.__runregister(self) end
    __mint_Object.Destroy(self)
end
-- [mint] generated
export type Beacon = { Charge: number, Log: { string }, Destroy: (self: Beacon) -> (), HasTag: (self: Beacon, tag: string) -> boolean, Add: (self: Beacon, amount: number) -> (), Note: (self: Beacon, text: string) -> () }
type BeaconInternal = Beacon & {  }
function Beacon.new(): Beacon
    local self = (setmetatable({ Charge = 0, Log = __def_Log() } :: any, Beacon) :: any) :: BeaconInternal
    Beacon.__rregister(self)
    return self
end
function Beacon.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Beacon or (type(mt) == "table" and mt.__parent == Beacon)
end
function Beacon.cast(obj: any): Beacon?
    if Beacon.is(obj) then return obj :: Beacon end
    return nil
end
type BeaconClass = { new: () -> Beacon, is: (obj: any) -> boolean, cast: (obj: any) -> Beacon?, Destroy: (self: Beacon) -> (), HasTag: (self: Beacon, tag: string) -> boolean, Add: (self: Beacon, amount: number) -> (), Note: (self: Beacon, text: string) -> () }
return Beacon :: BeaconClass
```

Assignments that the compiler can see are sent for you, and only when the value changed. `replicate(field)` marks a field explicitly; it is for cases the compiler cannot see, such as a change through an alias of a table. On a client, `Beacon` is a facade: `Beacon.getAll()`, `Beacon.onEach(fn)`, `Beacon.Added`, `Beacon.Removed`, and on each replica the fields, read-only, and one `<Field>Changed` signal per field.

A `@server` System can have `@replicated` fields too; clients then read `ScoreSystem.score` directly, after `ScoreSystem.onReady(...)`.

See [Replicated fields](../guide/replicated-fields) and [The replication model](../concepts/replication).

### Client views {#client-views}

Needs `replication`. `@bind(Class)` on a client class creates one object of it for every replica of `Class`.

```mint check id=beacon-view project=view plugins=replication
--!strict
@client
@bind(Lamp)
className LampView

func _init()
    print("a lamp appeared", target.Id)
end

on target.LitChanged(new: boolean, old: boolean)
    print("lit:", new)
end
```

```mint check id=lamp project=view plugins=replication
--!strict
@server
@replicated
className Lamp

@replicated var Lit: boolean = false
```

`target` is the replica. The view is destroyed when the replica is removed. See [Client views](../guide/views).

### Tagged instances {#tagged-instances}

Needs `component`. `@component("Tag")` creates an object for every Roblox instance that has the CollectionService tag, and destroys it when the tag or the instance goes.

```mint check id=tagged plugins=component
--!strict
@client
@component("Spinner")
className Spinner

var Part: Instance = nil :: any

func _init(instance: Instance)
    Part = instance
end
```

This is not the same thing as `extends Component` above, which is a compile-time part of a class.

### Input {#input}

Needs `input`; client only.

```mint check id=input plugins=input
--!strict
@client
className Controls

func _init()
    Input.bind("Jump", { Enum.KeyCode.Space })
end

on Input.Jump(pressed: boolean)
    print("jump", pressed)
end
```

## Comments that Mint reads

| Comment | Meaning |
|---|---|
| `--!strict`, `--!nonstrict`, `--!nocheck` | On line 1: passed on to the generated file for luau-lsp. |
| `-- mint:allow(name, "reason")` | Switches one lint off for the line it is on or the function that follows. The reason is required. See [Lints](./lints). |

## What Mint does not have

No type checker of its own, no generics beyond Luau's, no multiple inheritance, no operator overloading declarations, no macros, no `async`/`await`, no import statements. See [Limits and non-goals](../project/limits).
