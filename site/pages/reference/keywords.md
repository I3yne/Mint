---
title: Keywords and annotations
outline: [2, 3]
---

# Keywords and annotations

The words Mint adds to Luau, from the list the compiler, the editor grammars and this site's highlighter share (`data/keywords.json` in the repository).

**Mint's keywords are contextual.** They have their meaning only at the beginning of a top-level line of a `.mint` file. Inside a function body, `local on = 1` and `string.match(...)` are ordinary Luau. `true`, `false` and `nil` are Luau's literals, unaffected by any of this.

Every word below is explained and shown in a short example; every example is checked by the project's gate against the real compiler (blocks marked with a reason are the ones that cannot compile yet). This page covers **63 of 63** keywords and annotations. Where a keyword cannot be used by itself in a compiling program, the surrounding sentence says what it is part of.

## Header words

At the top of a file, one per line, before the first member. They describe the class as a whole: its name and parent, its tags, pooling, the Roblox services it uses, the packages it uses, the components it uses and the interfaces it implements.

### `extends` {#extends}

One parent class. `extends System` and `extends Component` are special: the first makes the class a singleton with start-up and shutdown phases, the second a reusable part rather than a constructible class. In every other case the parent lives in another file of the project.

```mint check id=kw-extends name=KwSystem
--!strict
extends System
className KwSystem

on Startup()
    print("the game has started")
end
```

Teaching page: [Systems](../guide/systems); the reference: [Inheritance](./language#inheritance).

### `className` {#className}

The class name. Without it, the file name is used. `className` also names enums, structs and interfaces, and is the spelling this site uses in full files.

```mint check id=kw-classname name=Gauge
--!strict
className Gauge

var Value: number = 0

func Bump()
    Value += 1
end
```

Teaching page: [Project layout](../start/layout); the reference: [Files](./language#files).

### `name` {#name}

The alternative spelling of `className`, for files where `className` reads oddly (enums, structs). Both are accepted; one per file.

```mint check id=kw-name name=KwAxis
--!strict
name KwAxis

var Value: number = 0

func Bump()
    Value += 1
end
```

The reference: [Headers](./language#headers).

### `tags` {#tags}

Static tags of every object of the class. Tagged objects can be collected with `Mint.getTagged` only when the tags are `tracked` (see below). The names are tags in Mint's own registry, not CollectionService tags.

```mint fragment id=kw-tags
tags Enemy, Red
```

Teaching page: [Tags](../guide/tags).

### `dynamic` {#dynamic}

Allows `AddTag` and `RemoveTag` at run time, on objects of this class. Without `dynamic tags`, only the static `tags` line is compiled in.

```mint fragment id=kw-dynamic
dynamic tags
```

Teaching page: [Tags](../guide/tags).

### `tracked` {#tracked}

Makes the objects carrying these tags available through `Mint.getTagged` from other files.

```mint fragment id=kw-tracked
tracked tags Burning
```

Teaching page: [Tags](../guide/tags).

### `pooled` {#pooled}

Destroyed objects of the class are pooled and reused instead of garbage-collected. With a number, that many objects are created ahead of time.

```mint fragment id=kw-pooled
pooled 32
```

Teaching page: [Pooling](../guide/pooling).

### `service` {#service}

The Roblox services this class uses by name. They are checked against the embedded list at build time and bound with `game:GetService` in the generated module.

```mint check id=kw-service name=KwServiceDemo
--!strict
className KwServiceDemo

service Players, RunService

func Ping()
    print("ok")
end
```

Teaching page: [Roblox services](./services).

### `package` {#package}

The packages this class uses, by alias. Entries live in `mint-packages.json`; `mint packages` lists them and `mint packages sync` writes entries from Wally's manifest.

```mint no-check reason="the snippet project has no mint-packages.json, so a declared package would not resolve"
package Greeter
```

Teaching page: [Packages (concept)](../concepts/packages); the reference: [packages](./packages).

### `use` {#use}

Composes [components](../guide/components) into the class: the component's fields, methods, signals and handlers are added to it. The components must exist in the project.

```mint check id=kw-use-health project=kwuse name=KwUseHealth
--!strict
extends Component
className KwUseHealth

requires var hp: number

signal Died()

func TakeDamage(amount: number)
    hp -= amount
    if hp <= 0 then
        Died:Fire()
    end
end
```

```mint check id=kw-use project=kwuse
--!strict
className KwUseHost
use KwUseHealth

var hp: number = 30
```

Teaching page: [Components and composition](../guide/components).

### `implements` {#implements}

The class fulfils an [interface](./language#interfaces): it must declare every member the interface lists, with compatible types. `Damageable.is(value)` tests any object against the interface.

```mint check id=kw-implements-iface project=kwiface name=DamageableKw
interface DamageableKw
func TakeDamage(amount: number)
end
```

```mint check id=kw-implements project=kwiface
--!strict
className KwShield
implements DamageableKw

var Strength: number = 10

func TakeDamage(amount: number)
    Strength -= amount
end
```

The reference: [Interfaces](./language#interfaces).

## Declaration words

At the beginning of a top-level line they start a member (a field, a method, a signal, a handler), a modifier of one, or a data file (an enum, a struct, an interface).

### `var` {#var}

Declares a field of every object of the class. `var Name: Type = value` gives the type yourself; `var Name := value` infers it for simple literals.

```mint fragment id=kw-var
var Health: number = 100
```

Teaching page: [Classes](../guide/classes); the reference: [Fields](./language#fields).

### `func` {#func}

Declares a method. `func Name(parameters): ReturnType ... end`; methods see bare field names as fields of `self`.

```mint fragment id=kw-func members="var Health: number = 100"
func Damage(amount: number)
    Health -= amount
end
```

Teaching page: [Classes](../guide/classes); the reference: [Methods](./language#methods).

### `private` {#private}

Keeps a field or method out of the class's exported type, so members outside the file cannot see it. Written before `var`, `func`, `static` or `reactive`.

```mint fragment id=kw-private
private var Secret: string = ""
```

The reference: [Fields](./language#fields).

### `static` {#static}

One value for the class instead of one per object — a counter on the class, not on each instance. Also makes a static method.

```mint fragment id=kw-static
static var Count: number = 0
```

The reference: [Fields](./language#fields).

### `override` {#override}

In a subclass, replaces a method of the parent. `super.Method(...)` calls the parent's version, with a dot.

```mint check id=kw-override-base project=kwovr name=KwSpeaker
--!strict
className KwSpeaker

func Name(): string
    return "speaker"
end
```

```mint check id=kw-override project=kwovr
--!strict
className KwShouting
extends KwSpeaker

override func Name(): string
    return "SHOUTING SPEAKER"
end
```

The reference: [Inheritance](./language#inheritance).

### `reactive` {#reactive}

A field whose changes fire a `Changed` signal — `<Name>Changed(new, old)` — when assigned inside Mint code with a different value. A write from ordinary Luau is not seen.

```mint fragment id=kw-reactive
reactive var Energy: number = 10
```

The reference: [Signals](./language#signals).

### `signal` {#signal}

Declares a signal of every object. Fire it with `Signal:Fire(...)`; from outside, `object.Signal:Connect(callback)`. `on Signal(...)` inside a class declares a handler connected in the ready phase.

```mint fragment id=kw-signal
signal Hurt(amount: number)
```

Teaching page: [Signals and events](../guide/signals).

### `on` {#on}

Declares a handler. Handlers come in four kinds: the class's own signals, engine events and start-up phases (`on Heartbeat`, `on Startup`, …), service events (`on Players.PlayerAdded`) and tag lookups. See the reference for the full list.

```mint fragment id=kw-on
on Heartbeat(dt: number)
    print("frame", dt)
end
```

Teaching page: [Systems](../guide/systems); the reference: [Event handlers](./language#event-handlers).

### `enum` {#enum}

Its own file. Its members are strings (`CombatState.Idle`), so enums survive serialization and comparison across the wire.

```mint check id=kw-enum name=KwColor
enum KwColor
    Red
    Green
end
```

The reference: [Enums](./language#enums).

### `struct` {#struct}

Its own file: a table with typed fields and a `new` constructor in which trailing arguments with defaults can be left out.

```mint check id=kw-struct name=KwPoint
struct KwPoint
    x: number = 0
    y: number = 0
end
```

The reference: [Structs](./language#structs).

### `interface` {#interface}

Its own file: a list of methods and signals without bodies, like a contract. A class `implements` an interface and must match it. See [implements](#implements).

```mint check id=kw-interface name=DamageableKw3
interface DamageableKw3
func TakeDamage(amount: number)
end
```

The reference: [Interfaces](./language#interfaces).

### `has` {#has}

Creates one owned object per host object and destroys it with the host. The initializer must be a `Class.new(...)`.

```mint check id=kw-has-inv project=kwowned name=KwInventory
--!strict
className KwInventory

var Items: { string } = {}

func Add(item: string)
    table.insert(Items, item)
end
```

```mint check id=kw-has project=kwowned
--!strict
className KwSatchel
has inventory := KwInventory.new()
```

The reference: [Owned fields](./language#owned-fields).

### `delegates` {#delegates}

On a `has` line, gives the host a method that forwards to the owned object: `delegates Add` makes `satchel.Add("torch")` call the owned `Inventory`'s `Add`.

```mint check id=kw-delegates project=kwowned
--!strict
className KwSatchelTwo
has inventory := KwInventory.new() delegates Add
```

The reference: [Owned fields](./language#owned-fields).

### `requires` {#requires}

Inside a component, names what the host must provide: `requires var hp: number` means the host declares a field `hp` of type `number`; `requires func Describe(): string` — a method with that signature. A class that `use`s the component without providing them is a build error. Requirements cannot have modifiers or annotations.

```mint check id=kw-requires name=NeedsHpKw
--!strict
extends Component
className NeedsHpKw

requires var hp: number
requires func Describe(): string

signal Died()

func Take()
    hp -= 1
end
```

Teaching page: [Components and composition](../guide/components); the reference: [Components](./language#components).

## Words inside a method

Additions to Luau inside function bodies: the `is` test, `match` with `case`, and the `replicate(field)` statement.

### `is` {#is}

`value is Class` is `Class.is(value)`: a runtime test whether the value was built by that class. In an `if` or `elseif` whose condition is `x is Class`, with `x` a local or a parameter, `x` has the type `Class` inside the branch.

```mint check id=kw-is-barrel project=kwistest name=KwBarrel
--!strict
className KwBarrel

var Fuel: number = 5
```

```mint check id=kw-is project=kwistest
--!strict
className KwInspector

func FuelOf(thing: any): number
    if thing is KwBarrel then
        return thing.Fuel
    end
    return 0
end
```

The reference: [Type tests](./language#type-tests).

### `match` {#match}

Matches one value against enum members. The value may be any expression; the arms are qualified enum members, comma-separated, one `case` per arm. The arms do not fall through.

```mint check id=kw-match-enum project=kwmatch name=KwState
enum KwState
    Idle
    Fighting
end
```

```mint check id=kw-match project=kwmatch
--!strict
className KwFighter

var State: KwState = KwState.Idle

func Describe(): string
    match State
    case KwState.Idle
        return "waiting"
    case KwState.Fighting
        return "active"
    else
        return "other"
    end
end
```

A match over an enum must name every member or have an `else` branch — the compiler knows the members and reports a missing one. The reference: [match](./language#match).

### `case` {#case}

One arm of a `match`. Arms are written `case Enum.Member` (or several on one line, comma-separated). The compiler checks the names against the enum in scope; an arm is never an arbitrary Luau expression.

```mint check id=kw-case-enum project=kwcase name=KwDoor
enum KwDoor
    Open
    Closed
end
```

```mint check id=kw-case project=kwcase
--!strict
className KwDoorman

var State: KwDoor = KwDoor.Open

func Describe(): string
    match State
    case KwDoor.Open
        return "open"
    case KwDoor.Closed
        return "closed"
    end
    return "unknown"
end
```

The reference: [match](./language#match).

### `replicate` {#replicate}

Inside a method of a `@server` class with replicated fields, `replicate(field)` marks a field as changed and sends it, for writes the compiler cannot see — for example a table changed through an alias. Writes the compiler can see are marked for you.

```mint check id=kw-replicate plugins=replication
--!strict
@server
@replicated
className KwLog

@replicated var Log: { string } = {}

func Note(text: string)
    table.insert(Log, text)
    replicate(Log)
end
```

Teaching page: [Replicated fields](../guide/replicated-fields).

## Ordering words

After the parameters of an `on` handler of a frame event, they order this class's handlers relative to another class's.

### `before` {#before}

This class's handler of the frame event runs before `Class`'s handler of the same event.

```mint check id=kw-before-physics project=kwbefore name=KwPhysics
--!strict
className KwPhysics

on Heartbeat(dt: number)
    print("physics", dt)
end
```

```mint check id=kw-before project=kwbefore
--!strict
className KwEffectsBefore

on Heartbeat(dt: number) before KwPhysics priority 1
    print("effects", dt)
end
```

The reference: [Event handlers](./language#event-handlers).

### `after` {#after}

This class's handler of the frame event runs after `Class`'s handler of the same event.

```mint check id=kw-after-clock project=kwafter name=KwClock
--!strict
className KwClock

on Heartbeat(dt: number)
    print("clock", dt)
end
```

```mint check id=kw-after project=kwafter
--!strict
className KwEffectsAfter

on Heartbeat(dt: number) after KwClock priority 2
    print("effects", dt)
end
```

The reference: [Event handlers](./language#event-handlers).

### `priority` {#priority}

A tie-breaker among handlers of the same event that are not otherwise ordered. Lower numbers run first. `before` or `after` pick a side; `priority` orders within it.

```mint check id=kw-priority-physics project=kwprio name=KwPhysicsThree
--!strict
className KwPhysicsThree

on Heartbeat(dt: number)
    print("physics", dt)
end
```

```mint check id=kw-priority project=kwprio
--!strict
className KwEffectsPrio

on Heartbeat(dt: number) before KwPhysicsThree priority 3
    print("effects", dt)
end
```

A cycle in the before/after graph is [`MINT0703`](./errors#MINT0703). The reference: [Event handlers](./language#event-handlers).

## Annotations

Written with `@` on their own line or before a declaration. `@server` and `@client` give a class its side; `@ready` marks a field that is initialized in the ready phase.

### `@server` {#at-server}

The class is a server class: it is compiled into the server, its code never reaches clients, and a client reference is an error (except for remotes and replicated facades).

```mint check id=kw-server name=KwServer
--!strict
@server
className KwServer

func F()
end
```

The reference: [Sides](./language#sides).

### `@client` {#at-client}

The class is a client class: it is compiled into the client, and a server reference is an error (except for remotes and views).

```mint check id=kw-client name=KwClient
--!strict
@client
className KwClient

func F()
end
```

The reference: [Sides](./language#sides).

### `@ready` {#at-ready}

A field whose initializer may yield: it runs in the ready phase instead of in the constructor, so `WaitForChild` and similar calls are safe there.

```mint check id=kw-ready name=KwSpawner
--!strict
className KwSpawner
service Workspace

@ready var Spawn: Instance = Workspace:WaitForChild("Spawn")

func F()
end
```

Teaching page: [Classes](../guide/classes); the reference: [Fields](./language#fields).

## Annotations of the built-in plugins

Reserved names: they work only when the plugin that owns them is listed in `plugins` in `mint.config`, and no plugin of your own may define them.

### `@remote` {#at-remote}

Needs `replication`. On a `static func` of a class with an explicit side, makes the function callable from the other side. Bounds on the parameters may be written in the annotation.

```mint check id=kw-remote plugins=replication
--!strict
@server
className KwShop

static var Revenue: number = 0

@remote(itemId = { maxLen = 32 })
static func Buy(player: Player, itemId: string)
    Revenue += 1
end
```

Teaching page: [Remotes](../guide/remotes); the reference: [Remotes](./language#remotes).

### `@replicated` {#at-replicated}

Needs `replication`. On a `@server` class, marks the class replicated so clients get a generated facade; on a field of that class, sends the field's value to every client.

```mint check id=kw-replicated plugins=replication
--!strict
@server
@replicated
className KwGlow

@replicated var Charge: number = 0

func Add(amount: number)
    Charge += amount
end
```

Teaching page: [Replicated fields](../guide/replicated-fields); the reference: [Replicated fields](./language#replicated-fields).

### `@component` {#at-component}

Needs `component`. Creates an object of the class for every Roblox instance carrying the CollectionService tag, and destroys it when the tag or the instance goes. Not the same as `extends Component`.

```mint check id=kw-component plugins=component
--!strict
@client
@component("Spinner")
className KwSpinner

var Part: Instance = nil :: any

func _init(instance: Instance)
    Part = instance
end
```

Teaching page: [Components and composition](../guide/components); the reference: [Tagged instances](./language#tagged-instances).

### `@bind` {#at-bind}

Needs `replication`. On a `@client` class, creates one object of it for every replica of the class named in the argument.

```mint check id=kw-bind-lamp project=kwview plugins=replication
--!strict
@server
@replicated
className KwLamp

@replicated var Lit: boolean = false
```

```mint check id=kw-bind project=kwview plugins=replication
--!strict
@client
@bind(KwLamp)
className KwLampView

func _init()
    print("a lamp appeared", target.Id)
end
```

Teaching page: [Client views](../guide/views); the reference: [Client views](./language#client-views).

## Luau keywords

Luau's own keywords, listed here because the highlighters need them. Mint does not change their meaning. Every example below compiles as part of a Mint class. If you are coming from another language, [Coming from Luau](../guide/from-luau) is the place to start. The Luau language reference (luau.org) documents them in full.

### `and` {#and}

Logical and. Returns its last operand when both are truthy.

```mint fragment=body id=kw-and
local both = true and false
print(both)
```

### `break` {#break}

Leaves the enclosing loop.

```mint fragment=body id=kw-break
for i = 1, 10 do
    if i > 3 then
        break
    end
    print(i)
end
```

### `do` {#do}

Opens an explicit scope block, usually to contain locals or to carry a `while`/`for` body.

```mint fragment=body id=kw-do
do
    local scoped = 1
    print(scoped)
end
```

### `else` {#else}

The final branch of an `if` chain.

```mint fragment=body id=kw-else
local x = 7
if x > 10 then
    print("big")
else
    print("small")
end
```

### `elseif` {#elseif}

A middle branch of an `if` chain.

```mint fragment=body id=kw-elseif
local x = 7
if x > 10 then
    print("big")
elseif x > 5 then
    print("medium")
else
    print("small")
end
```

### `end` {#end}

Closes a block: `if`, `for`, `while`, `do`, `repeat` is closed by `until`, a function by `end`.

```mint fragment=body id=kw-end
if true then
    print("yes")
end
```

### `false` {#false}

The false literal.

```mint fragment=body id=kw-false
local flag = false
print(flag)
```

### `for` {#for}

The numeric and generic loop. `for i = a, b do` iterates a range; `for k, v in pairs(t) do` iterates keys and values.

```mint fragment=body id=kw-for
for i = 1, 3 do
    print(i)
end
```

### `function` {#function}

Declares a function. Top-level `local function` declarations in a `.mint` file are copied to the output unchanged; `func` is the class-member spelling.

```mint fragment=body id=kw-function
local function helper(n: number): number
    return n * 2
end
print(helper(21))
```

### `if` {#if}

The conditional statement.

```mint fragment=body id=kw-if
local x = 7
if x > 5 then
    print("big enough")
end
```

### `in` {#in}

The generic-for separator, between the loop variables and the iterator expression.

```mint fragment=body id=kw-in
for key, value in pairs({ a = 1, b = 2 }) do
    print(key, value)
end
```

### `local` {#local}

Declares a local variable, scoped to the nearest block.

```mint fragment=body id=kw-local
local count = 1
print(count)
```

### `nil` {#nil}

The absent-value literal. In `--!strict` Luau, `nil` is unchecked; outside strict mode it is the source of most quiet failures, so start files with `--!strict`.

```mint fragment=body id=kw-nil
local missing = nil
print(missing)
```

### `not` {#not}

Logical negation.

```mint fragment=body id=kw-not
local ok = not false
print(ok)
```

### `or` {#or}

Logical or. Returns the first truthy operand, which makes `x or default` the usual fallback idiom.

```mint fragment=body id=kw-or
local label = nil or "default"
print(label)
```

### `repeat` {#repeat}

Opens a `repeat ... until` loop: the body runs at least once.

```mint fragment=body id=kw-repeat
local n = 0
repeat
    n += 1
    print(n)
until n >= 2
```

### `return` {#return}

Ends the function and yields the values. Mint methods `return` at the end; a bare `return` stops the function early.

```mint fragment=body id=kw-return
local function helper(): number
    return 41 + 1
end
print(helper())
```

### `then` {#then}

Separates an `if`/`elseif` condition from its body.

```mint fragment=body id=kw-then
local x = 7
if x > 5 then
    print("big enough")
end
```

### `true` {#true}

The true literal.

```mint fragment=body id=kw-true
local flag = true
print(flag)
```

### `until` {#until}

Closes a `repeat` loop; the loop ends when the condition after `until` is truthy.

```mint fragment=body id=kw-until
local n = 0
repeat
    n += 1
until n >= 2
print(n)
```

### `while` {#while}

The conditional loop: it runs while the condition is truthy.

```mint fragment=body id=kw-while
local n = 0
while n < 2 do
    n += 1
end
print(n)
```

### `continue` {#continue}

Skips to the next iteration of the enclosing loop.

```mint fragment=body id=kw-continue
for i = 1, 4 do
    if i == 2 then
        continue
    end
    print(i)
end
```

### `type` {#type}

Declares a Luau type alias. Top-level `type` declarations in a `.mint` file are copied to the output unchanged, like `local`.

```mint check id=kw-type name=KwTypeDemo
--!strict
className KwTypeDemo

type Id = number

func Show(id: Id)
    print(id)
end
```

### `export` {#export}

Exports a type alias or a value from the file, as in Luau modules. Top-level `export type` declarations in a `.mint` file are copied to the output unchanged.

```mint check id=kw-export name=KwExportDemo
--!strict
className KwExportDemo

export type Id = number

func Show(id: Id)
    print(id)
end
```

See the [language reference](./language) for how these fit into a Mint file, and [Keywords and annotations](./keywords) for any Mint-specific word listed above.
