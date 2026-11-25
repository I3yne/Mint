# Mint diagnostic codes

Generated from `data/errors.json`. Run `mint explain MINT0311` for a specific code.

## MINT0001 — Unknown configuration key

The config key is not recognized or its value is invalid.

**Fix:** Check spelling and allowed values in mint.config.

```
defautSide = shared
```

## MINT0002 — I/O or project path error

A required file or directory cannot be read, created, or safely used.

**Fix:** Check paths, permissions, symlinks, and project layout.

```
src = missing-folder
```

## MINT0003 — Source file is not valid UTF-8

A `.mint` file contains bytes that are not UTF-8, usually because an editor saved it as UTF-16 or a legacy code page. The diagnostic points at the first invalid byte.

**Fix:** Save the file as UTF-8 (with or without a byte-order mark).

```
-- a file saved as UTF-16 or Latin-1
```

## MINT0004 — Nesting too deep or expression too long

Brackets and blocks may nest at most 200 levels, and a single expression may hold at most 4000 tokens. The compiler's parser is recursive, so deeper input would exhaust the stack instead of producing a diagnostic.

**Fix:** Split the expression or block into smaller named pieces.

```
local x = ((((((( ... 201 levels ... )))))))
```

## MINT0101 — Invalid Mint declaration

A declaration, header, modifier, parameter, or feature is malformed or unsupported.

**Fix:** Use the syntax shown in the language reference and the diagnostic.

```
var 123 = 1
```

## MINT0102 — Invalid token or top-level code

The lexer found invalid text, or executable code appeared outside a class method.

**Fix:** Correct the token or move the statement inside a func.

```
print("outside")
```

## MINT0110 — Duplicate class name

Two visible files declare the same className or data-module name on overlapping sides.

**Fix:** Choose distinct names or non-overlapping sides.

```
className Enemy  -- repeated in two shared files
```

## MINT0111 — Name conflicts with a global

A declared project name collides with a reserved Luau or Roblox global.

**Fix:** Rename the class, enum, or struct.

```
className workspace
```

## MINT0120 — Unknown annotation

An annotation is not recognized by Mint or an enabled plugin.

**Fix:** Remove it or enable the plugin that owns it.

```
@unknown
```

## MINT0121 — Plugin annotation unavailable

The annotation is reserved for a plugin that is not enabled or implemented.

**Fix:** Enable the appropriate supported plugin or remove the annotation.

```
@replicated
```

## MINT0201 — Unsupported inheritance depth or cycle

The inheritance chain is cyclic or exceeds the current supported depth.

**Fix:** Use an acyclic hierarchy with at most one user-class parent.

```
A extends B, B extends A
```

## MINT0202 — Invalid parent

The parent is missing, invisible, or is a data module rather than a class.

**Fix:** Extend an existing visible class.

```
extends MissingClass
```

## MINT0210 — Inherited member conflict

A field, method, or signal conflicts with an inherited member.

**Fix:** Rename the declaration or use override for a valid parent method.

```
var name: number  -- when parent already has name
```

## MINT0211 — Invalid override

An override has no matching overridable parent method.

**Fix:** Remove override or select a valid parent method.

```
override func Missing() end
```

## MINT0212 — Private parent member

A child references a private member belonging to its parent.

**Fix:** Expose a public parent method instead.

```
super.privateMethod()
```

## MINT0301 — Luau parser gap

The body cannot be parsed by Mint’s pinned full-moon parser.

**Fix:** Fix syntax or move supported newer Luau syntax to a passthrough .luau file.

```
func F()
  local x =
end
```

## MINT0310 — Class member captured by a plain helper

A plain local function cannot implicitly capture a Mint instance member.

**Fix:** Use a private func or pass the needed value explicitly.

```
local function helper() return hp end
```

## MINT0311 — Binding shadows a class member

A local, parameter, import, or generated alias conflicts with a Mint member or binding.

**Fix:** Rename the conflicting local or member.

```
var hp := 1
func F(hp: number) end
```

## MINT0312 — Instance method used as a value

An instance method needs an explicit receiver when used as a callback.

**Fix:** Wrap the call in a closure.

```
signal:Connect(Damage)
```

## MINT0313 — Instance member in static context

Static functions and startup phase handlers have no instance.

**Fix:** Use a static member or move the access into an instance func.

```
static func F() return hp end
```

## MINT0314 — Invalid super call

The super expression has an unsupported form or no usable parent.

**Fix:** Call super.Method(...) with dot syntax.

```
super:Move()
```

## MINT0320 — Unknown name

A referenced name cannot be resolved to a local, member, import, service, or global.

**Fix:** Declare or import it, or correct the spelling.

```
func F() print(unknownName) end
```

## MINT0330 — Unsupported is operand

An is operand is ambiguous, spans lines, or needs explicit parentheses.

**Fix:** Place the complete operand on one line and parenthesize calls.

```
f(x) is Character
```

## MINT0331 — Narrowing skipped for assigned variable

A branch assigns to the tested local or parameter, so introducing a narrowed shadow could change program behavior.

**Fix:** Use a separate local for the narrowed value or avoid assigning the tested variable in the branch.

```
if x is Enemy then x = nil end
```

## MINT0401 — Field type cannot be inferred

Mint cannot infer a field’s exported type from its initializer.

**Fix:** Add an explicit type annotation.

```
var value := someComplexCall()
```

## MINT0410 — Field may be uninitialized

A typed field has no initializer visible to the compiler.

**Fix:** Initialize it or use an optional type.

```
var score: number
```

## MINT0420 — Yield in _init

A direct yielding call occurs in _init, which should finish promptly.

**Fix:** Move yielding work to _ready or another task.

```
func _init() task.wait() end
```

## MINT0501 — Ready field used too early

An @ready field is read directly from _init before ready initialization.

**Fix:** Access it from _ready or later.

```
@ready var target := workspace.Part
func _init() print(target) end
```

## MINT0502 — Invalid @ready target

The @ready annotation is applied to something other than a suitable instance field.

**Fix:** Apply @ready to an initialized instance var.

```
@ready func Start() end
```

## MINT0601 — Project dependency cycle

Imports or inheritance create a dependency cycle.

**Fix:** Split shared state into a third System or module, or communicate by signal to break the cycle.

```
A imports B, B imports A
```

## MINT0602 — Invalid Rojo mapping

Generated paths cannot be mapped unambiguously into the DataModel.

**Fix:** Map shared, server, and client output paths in the configured Rojo project.

```
project = missing.project.json
```

## MINT0603 — Lazy registry Lune warning

Uncached requires in a lazy registry metamethod may yield in Lune.

**Fix:** Use an eager registry or preload modules in Lune tests.

```
registry = lazy
```

## MINT0701 — Duplicate scheduled handler

A class has more than one handler for the same scheduled event.

**Fix:** Combine handlers or use distinct events.

```
on Heartbeat() end
on Heartbeat() end
```

## MINT0702 — Missing ordering target

A before/after target has no visible handler for that event and side.

**Fix:** Use the name of a class with a matching event handler.

```
on Heartbeat() after Missing
```

## MINT0703 — Ordering cycle

Handler before/after constraints cannot be topologically sorted.

**Fix:** Remove a constraint to break the cycle.

```
A after B, B after A
```

## MINT0710 — Event used on the wrong side

The event is unavailable on the declared side.

**Fix:** Move the handler to the correct side.

```
@server
on RenderStepped(dt) end
```

## MINT0711 — Yield in a per-frame handler

A direct yield in a RunService handler may delay dispatch.

**Fix:** Move yielding work to a separate task.

```
on Heartbeat(dt) task.wait() end
```

## MINT0712 — Signal conflicts with an event

A signal name is reserved for an exposed event.

**Fix:** Rename the signal.

```
signal Heartbeat()
```

## MINT0720 — Reactive multi-assignment

A reactive field is assigned as part of a multiple assignment.

**Fix:** Split the assignment into individual statements.

```
health, x = 1, 2
```

## MINT0721 — Unsupported reactive field type

A reactive field is static or its type is not a supported scalar, vector, or enum.

**Fix:** Use a supported instance field type.

```
reactive var items: {number} = {}
```

## MINT0722 — Dynamic reactive assignment

A dynamic self[key] write may bypass reactive notifications.

**Fix:** Use a named field assignment.

```
self[key] = value
```

## MINT0730 — Dynamic tag API not enabled

AddTag or RemoveTag is used on a class without dynamic tags.

**Fix:** Add dynamic tags to the receiver class header.

```
func F() self:AddTag("Enemy") end
```

## MINT0731 — Undeclared strict tag

A statically checked tag is absent from the tags list while tagsStrict is enabled.

**Fix:** Add it to mint.config or disable tagsStrict.

```
tagsStrict = true; tags = Enemy  -- then use Flying
```

## MINT0810 — Non-exhaustive enum match

A match with no else omits members of its known enum.

**Fix:** Add the missing cases or an else arm.

```
match state
case State.Idle
end
```

## MINT0811 — Invalid match case

A case is malformed, misplaced, or names an unknown known-enum member.

**Fix:** Use valid qualified enum members and valid case/else ordering.

```
case Idle
```

## MINT0901 — Side-incompatible reference

A referenced class or service is not visible on this side.

**Fix:** Move the reference or change the dependency side.

```
-- reference a server class from a client class
```

## MINT0902 — Side-incompatible reference

A referenced class or service is not visible on this side.

**Fix:** Move the reference or change the dependency side.

```
-- reference a client class from a server class
```

## MINT0903 — Shared or cross-side dependency

A shared module or class references a side-specific dependency.

**Fix:** Make the dependency shared or use the correct side.

```
-- shared class references a server-only class
```

## MINT0904 — Conflicting side annotations

A file declares multiple or conflicting sides.

**Fix:** Choose one side annotation.

```
@server
@client
```

## MINT0905 — Missing side annotation

defaultSide is none and the class has no side annotation.

**Fix:** Add @server or @client, or change defaultSide.

```
defaultSide = none  -- class has no side
```

## MINT1001 — Remote on a non-static function

`@remote` applies only to a `static func`. Instance methods cannot be remotes, because the receiving side has no instance to call them on.

**Fix:** Declare the function as `static func`, or remove `@remote`.

```
@remote
func Buy(player: Player)
end
```

## MINT1002 — Remote needs an explicit class side

A class with `@remote` members must carry `@server` or `@client` in its header, even when `defaultSide` would supply one. A shared class cannot own a remote because neither direction is defined.

**Fix:** Add `@server` or `@client` to the class header.

```
className Shop
@remote
static func Buy(player: Player)
end
```

## MINT1003 — Missing or misplaced `player: Player`

A client-to-server remote must declare `player: Player` as its first parameter. The engine supplies the real sender, so the generated client stub omits it and a client cannot spoof it.

**Fix:** Declare `player: Player` first in the handler.

```
@remote
static func Buy(itemId: string)
end
```

## MINT1004 — Unsupported remote parameter type

Only numbers, strings, booleans, Vector2/Vector3/CFrame/Color3, shared enums and structs, literals, optionals and arrays of those can cross the network. Instances, tables, functions and `any` cannot.

**Fix:** Send a supported type; to send an object, send its id and look it up on the receiver.

```
@remote
static func Give(player: Player, part: Instance)
end
```

## MINT1005 — Enum or struct parameter is not shared

A remote parameter names an enum or struct that lives on a one-sided module, so the other side cannot see its values.

**Fix:** Move the enum or struct into a shared file.

```
@server
enum Rarity  -- see the local file below
...
```

## MINT1006 — Invalid `@remote(...)` argument

An argument to `@remote(...)` is unknown or ill-typed. Accepted arguments are `to`, `reliable`, `rate`, `window`, `timeout`, and one nested table per parameter for limits.

**Fix:** Use a supported argument; per-parameter limits are written `count = { min = 1, max = 99 }`.

```
@remote(to = everyone)
static func Show(text: string)
end
```

## MINT1007 — Duplicate remote name

A `@server` and a `@client` class share a `className` and both declare a remote with the same function name, so the transport name is ambiguous.

**Fix:** Rename one of the two remote functions.

```
@server className Shop: static func Buy
@client className Shop: static func Buy
```

## MINT1008 — Return type on a server-to-client remote

A server-to-client remote cannot return a value: the client cannot send a result back, and Mint never implements `InvokeClient`.

**Fix:** Remove the return type; client-to-server remotes are the ones that may return.

```
@remote(to = player)
static func Ask(text: string): number
end
```

## MINT1009 — `to` on a client-to-server remote

`to` selects the recipient of a server-to-client call. A client-to-server call always targets the server.

**Fix:** Remove `to`, or make the class `@client` if the direction is wrong.

```
@server
@remote(to = all)
static func Buy(player: Player)
end
```

## MINT1010 — Non-remote member used on an opposite-side class

A file references a class from the opposite side and uses a member that is not a remote. Only the remote functions of an opposite-side class are callable.

**Fix:** Call a remote, or move the shared value into a shared module.

```
local prices = Shop.Prices  -- Prices is not @remote
```

## MINT1011 — Opposite-side class used as a type

Only an opposite-side class's remote functions are available through its facade; the class type itself lives on the other side.

**Fix:** Use the class only for remote calls, or move the shared type into a shared module.

```
local s: Shop = nil
```

## MINT1013 — `player` declared on a server-to-client remote

A server-to-client handler runs with no sender to report: the recipient is chosen by the caller, not the engine.

**Fix:** Remove `player`; the server-side stub in the facade takes the target player.

```
@client
@remote
static func Show(player: Player, text: string)
end
```

## MINT1014 — Optional return type on a request remote

The generated stub already returns `T?`, where nil means timeout, validation failure or handler error. Declaring `T?` would produce `T??`.

**Fix:** Declare `: T` and rely on the stub's optional result.

```
@remote
static func Get(player: Player, id: string): string?
end
```

## MINT1101 — Remote without parameter limits

A string or array parameter uses the configured default limit (`remoteMaxString`, `remoteMaxArray`). This is a warning: the default is applied, but an explicit limit documents intent.

**Fix:** Set an explicit limit: `ids = { maxCount = 16 }`.

```
@remote
static func Send(player: Player, ids: {string})
end
```

## MINT1201 — `@replicated` on an unsupported member

`@replicated` marks an instance `var` field, or a class header for options. It cannot be used on a `private var`, a `static var`, or a function.

**Fix:** Move `@replicated` to a public instance `var`, or drop the annotation.

```
@replicated private var hp: number = 100
```

## MINT1202 — Replicated class is not `@server`

Replication flows from the server to clients, so a class with replicated fields must be an explicit `@server` class.

**Fix:** Mark the class `@server`, or remove `@replicated`.

```
@client
className EnemyView

@replicated var hp: number = 100
```

## MINT1203 — Unsupported replicated field type

A replicated field crosses the wire, so its type must be one the transport can send: number, string, boolean, Vector2/3, CFrame, Color3, a shared enum or struct, an optional, or an array of these. Fields without an explicit type cannot be replicated either, because the client needs the type to validate what it receives.

**Fix:** Give the field a supported explicit type, or send an id and look the object up on the client instead.

```
@replicated var target: Enemy = nil
```

## MINT1204 — Too many replicated fields

A class may replicate at most 32 fields including inherited ones, because the wire format sends a 32-bit field mask.

**Fix:** Group related fields into a struct, or split the class.

```
# a 33rd replicated field
@replicated var extra: number = 0
```

## MINT1205 — `@replicated` combined with `@ready`

`@ready var` is created by a server call that returns a value, so it has no value at construction time and cannot be part of the create message.

**Fix:** Use a plain `@replicated var`, or keep the `@ready` field unreplicated.

```
@replicated @ready var config: Config = load()
```

## MINT1206 — External write to a replicated field

Only the declaring class can write a replicated field reliably: an outside write is not instrumented, so the client would keep a stale value until the debug auditor notices.

**Fix:** Move the write into a method of the declaring class, and have callers invoke that method.

```
func Damage(enemy: Enemy)
    enemy.hp -= 10
```

## MINT1207 — Unsupported write form to a replicated field

The compiler instruments assignments, compound assignments, in-place member and index writes, and the mutating `table.*` calls. A multi-assignment that includes a replicated field has no unambiguous place for the dirty mark.

**Fix:** Assign the field on its own line, or wrap the value in a single assignment.

```
hp, x = 1, 2
```

## MINT1208 — Misuse of `replicate(...)`

`replicate(field)` marks a replicated field dirty for the cases the compiler cannot see. It takes exactly one argument, which must be a replicated field of the enclosing class, and it must be used as a statement.

**Fix:** Write `replicate(loot)` with no other arguments, inside the class that declares `loot`.

```
replicate(1)
```

## MINT1209 — Client code writes a replica field

A replica is a read-only view of server state. Writing it on the client cannot change the server, and the next update would overwrite it anyway.

**Fix:** Send an intent to the server with `@remote`, and let the server write the field.

```
@client
func Paint(enemy: Enemy)
    enemy.hp = 0
```

## MINT1210 — Reserved or colliding replica name

The replica API uses `Id`, `Destroyed`, `Added`, `Removed`, `getAll`, `getById` and `onEach`, and every replicated field also gets a `<Field>Changed` signal. A field with one of those names, or one ending in `Changed`, would collide.

**Fix:** Rename the field.

```
@replicated var Id: number = 0
```

## MINT1211 — Bad `@replicated(...)` arguments

The class-level annotation accepts `rate = <hz>` (1 to 120) and `chunk = <objects per snapshot message>` (a whole number, at least 1).

**Fix:** Write `@replicated(rate = 20)` or `@replicated(rate = 20, chunk = 50)`.

```
@replicated(rate = 0)
className Enemy
```

## MINT1212 — Reserved `__r` prefix in user code

The runtime keeps replication bookkeeping on server objects in fields whose names start with `__r`.

**Fix:** Rename the field so it does not start with `__r`.

```
@replicated var __rshadow: number = 0
```

## MINT1213 — Duplicate replication class key

A class's wire key is a 32-bit FNV-1a hash of its qualified name. Two replicated classes hashing to the same key would be indistinguishable on the wire.

**Fix:** Rename one of the classes.

```
# two class names hashing to the same 32-bit key
@replicated var hp: number = 100
```

## MINT1214 — Possible external write to a replicated field

Replication Warning: this assignment targets a field name that is replicated somewhere in the project, and the receiver's type could not be determined. It may be a harmless write to an unrelated object.

**Fix:** Write the field only from its declaring class, or ignore this warning if the receiver is not that class.

```
func Touch(other)
    other.hp = 0
```

## MINT1215 — Class-level snapshot chunk is ignored

The per-class chunk option is stored in replication IR but is not enforced by the snapshot sender. The project-wide replicationSnapshotChunk applies instead.

**Fix:** Remove the class-level chunk option and set replicationSnapshotChunk in mint.config.

```
@replicated(rate = 20, chunk = 5)
```

## MINT1301 — Component is a reserved base name

Component is reserved as the compile-time composition base and cannot be a project className.

**Fix:** Choose another className. Tagged instance binding continues to use @component and ComponentService.

```
className Component
```

## MINT1302 — Tagged binding on a Component mixin

The component annotation binds tagged Roblox instances and is distinct from a compile-time Component mixin.

**Fix:** Remove @component from the mixin and use it on a normal host class instead.

```
@component("Enemy")
extends Component
```

## MINT1303 — Replicated field in a Component mixin

Replicated fields use host-specific bit positions; a separately compiled component cannot instrument them safely.

**Fix:** Declare the replicated field on the host and mutate it through a requires func implemented by the host.

```
extends Component
@replicated var hp: number = 100
```

## MINT1304 — Invalid component use

A use target must name a visible Component mixin or a relative path to one.

**Fix:** Use a visible extends Component file.

```
use NotAComponent
```

## MINT1305 — Requirement outside a Component

Only Component mixins may declare requires var or requires func.

**Fix:** Move the requirement into a Component.

```
requires var owner: Instance
```

## MINT1306 — Component cycle or nesting limit

Components cannot form a use cycle or nest more than two levels.

**Fix:** Break the cycle or flatten the use graph.

```
use A  -- A uses this component
```

## MINT1307 — Component member collision

Flattened public component members must not collide with host, parent, or sibling members.

**Fix:** Rename one of the conflicting members.

```
use Health  -- both Health and host declare hp
```

## MINT1308 — Unsatisfied Component requirement

A host must provide every component requirement with its declared signature.

**Fix:** Provide a public member with the required type and signature.

```
requires var owner: Instance
```

## MINT1309 — Component writes a host replicated field

Separately compiled component writes cannot mark a host-specific replication bit safely. Escaping `self` and accesses to required non-scalar replicated fields are also conservatively rejected because mutable aliases could write without instrumentation (D109).

**Fix:** Use a requires func implemented by the host to update its replicated field.

```
requires var hp: number  -- do not write hp if the host replicates it
```

## MINT1312 — Component cannot be subclassed

A Component is composed with use, not inherited as a parent.

**Fix:** Use the component in a use header.

```
extends Health
```

## MINT1313 — Invalid interface reference

The implements header refers to a missing, invisible, duplicate, or non-interface declaration.

**Fix:** Name each visible interface once.

```
implements Damageable
```

## MINT1314 — Interface signature mismatch

A required interface method or signal is missing or its parameter or return types do not match.

**Fix:** Provide a public instance member with the required signature.

```
func Hit(amount: number): boolean
```

## MINT1315 — Invalid owned field or delegate

An owned field has an unsupported host, an unresolvable delegated class, a missing or non-public delegate, an inherited collision, or a signature type that is not visible.

**Fix:** Declare the owned object on an ordinary class, initialize delegates from a visible class and choose visible public methods and types.

```
has inventory := Inventory.new() delegates Add
```

## MINT1401 — System cannot be pooled

A System is a singleton, not a pool of class instances.

**Fix:** Remove pooled from the System header.

```
extends System
pooled 5
```

## MINT1402 — System cannot have instance tags

A System is a singleton and does not have instance tags.

**Fix:** Remove tags, dynamic tags or tracked tags from the System header.

```
extends System
tags Enemy
```

## MINT1403 — Non-server System shutdown handler

System shutdown is a server-only phase driven by BindToClose; shared Systems also run on the client.

**Fix:** Move the shutdown handler to a server System or remove it.

```
@client
extends System
on Shutdown()
end
```

## MINT1404 — System has no implicit self

A System is a singleton whose members are static, not instance members.

**Fix:** Use bare member names rather than self in a System.

```
extends System
func Tick()
    print(self.hp)
end
```

## MINT1405 — System cannot be subclassed

A System is a singleton, not an inheritable class.

**Fix:** Declare an independent System or share state through a separate System or signal.

```
extends ScoreSystem
```

## MINT1406 — System is a reserved base name

System is reserved as the singleton base and cannot be a project className.

**Fix:** Choose a different className.

```
className System
```

## MINT1407 — System initialization dependency

A System _init runs at module load and cannot reference another System.

**Fix:** Move cross-System work into _ready, which runs in dependency order.

```
func _init() OtherSystem.Start() end
```

## MINT1408 — System override

Systems have no inherited instance methods to override.

**Fix:** Remove override or use an ordinary class.

```
extends System
override func Run()
end
```

## MINT1409 — System instance operation

Systems are module-level singletons and do not have new or Destroy instance operations.

**Fix:** Use the System module directly, and rename any member that conflicts with an instance operation.

```
ScoreSystem.new()
```

## MINT1501 — Invalid binding view

A binding view has an invalid target, side, host, constructor, pool, or reserved member.

**Fix:** Use @bind with one replicated class on an unpooled client Object; _init takes no parameters and target is reserved.

```
@client
@bind(Enemy)
className EnemyView
```

## MINT9001 — Runtime or vendor unavailable

A required runtime module or owner-supplied vendor library is missing.

**Fix:** Restore the required vendor source and license, or fix the runtime manifest.

```
-- missing Trove when a class needs maid
```

## Location fixtures

The `round3_diagnostic_matrix` test runs real diagnostic fixtures and checks
their code, line and column against expected values. It fails if any catalog
entry is not exercised; see that test for the fixtures.

103 catalog codes are subject to this check.
