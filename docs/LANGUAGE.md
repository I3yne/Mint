# Mint language reference

Mint is Luau with class declarations and a few contextual additions. A `.mint` file declares one class (the default), interface, enum, or struct. Ordinary `.luau` files are copied through. Start with `--!strict`. Headers must precede members, one per line. `service` and `package` may also be written as a block: names separated by commas inside braces, one per line is the documented style, a trailing comma is allowed and an empty block declares nothing (`service { Players, RunService, }`). Most keywords have special meaning only at the beginning of a top-level line; inside bodies `local on = 1` and `string.match` are still ordinary Luau.

## Classes

```luau
--!strict
@server
className Player
extends Actor
service Players, RunService
tags Player, Alive
dynamic tags
tracked tags Player, Alive
pooled 32

local MAX = 100
var Health: number = MAX
var Speed := 12
private var Secret: string = "hidden"
static var Count: number = 0
reactive var Energy: number = 10
@ready var Greeting: string = "ready"
signal Hurt(amount: number)

func _init(start: number = 100)
    Health = start
end
func Damage(amount: number)
    Health -= amount
    Hurt:Fire(amount)
end
private func Clamp(value: number): number
    return math.clamp(value, 0, MAX)
end
static func Total(): number
    return Count
end
func _destroy()
    print("cleaning up")
end
```

The example illustrates forms, not a complete game. `className` (or `name`) sets the class name, otherwise the filename is used. `@server` and `@client` select a side; default is configured in `mint.config`. `extends` accepts one class. Headers and annotations are optional. `var x := expression` infers simple literal and known Roblox constructor types; use an explicit type for other expressions, especially tables. Modifiers follow `private`, `static`, `reactive` order. Declarations (`var` types and initializers, `func` / `signal` / `on` parameter lists and return types, `type` and `export type` aliases, `local` / `const` statements, and `struct` / `interface` members) may span multiple lines wherever Luau allows them, and generated Luau preserves source line numbers. Public instance fields and methods appear in the exported type (`export type <ClassName> = { ... }`, plus `export type <FileStem> = <ClassName>` when `className` differs from the file stem); private ones do not. A file named `init.mint` compiles to `<dir>/init.luau` following Rojo and Luau's directory-module convention (`<dir>.mint` and `<dir>/init.mint` on the same side report `MINT0101`). Top-level locals, local functions, types and imports are Luau. A top-level local function cannot access class members; use a private func instead.

Use `Player.new(...)`; arguments come from `_init`, including inherited `_init` if not overridden. Bare field reads and assignments mean `self.Health`; bare method calls mean `self:Damage(...)`. Locals, parameters and loop variables cannot shadow members. Static members work from static functions; instance members cannot. Use `super.Method(...)` (not `super:Method(...)`) for parent calls. A bare method cannot be used as a value; wrap it in a closure. Automatic imports resolve uniquely named project classes and known services; dependencies and sides are checked. A server-only class cannot be referenced from shared/client code and vice versa.

`_init` runs synchronously. `_ready` and `@ready var` run in the asynchronous ready phase; `Destroy()` calls `_destroy`, disconnects managed handlers and cleans the maid. Call `Destroy` on every object. `maid` is available when needed; add cleanup tasks to it. The generated `Class.is(value)` checks class ancestry; `Class.cast(value)` returns the value or nil. In bodies `value is Class` is equivalent to `Class.is(value)` (complex operands need parentheses). For `if x is Class then` and `elseif` with a simple local or parameter and a visible class/interface, Mint also inserts a same-line typed shadow in that branch. A branch that assigns `x` (including in a nested closure) skips the shadow and warns MINT0331 so assignment semantics stay unchanged. Replica facades do not provide `is` or narrowing. Other expression forms do not narrow.

`pooled` optionally specifies capacity. A destroyed object can be reused and its defaults and lifecycle state reset. Never retain or use a reference after Destroy: it can alias a new occupant. Existing running callbacks may still hold a stale reference. Debug mode detects some misuse but cannot make stale references safe.

## Owned fields and interfaces

An ordinary class can own a value and forward selected public methods:

```luau
has inventory := Inventory.new() delegates Add, Remove
```

Each construction creates its own value. The host's `Destroy` runs host and
component destruction hooks, then destroys owned values, then cleans signals and
`maid`. Pooled hosts receive fresh owned values on reuse. A `has` without
`delegates` is also allowed. Delegated initializers currently must be a visible
`Class.new(...)`; forwarded method signatures and their types must be visible to
the host. Private and lifecycle methods cannot be delegated. Invalid ownership
or delegation reports `MINT1315`.

Interfaces declare contracts without implementations:

```luau
interface Damageable
func TakeDamage(amount: number)
signal Died()
end
```

A class or component header can say `implements Damageable`. A concrete host
must provide compatible public instance methods and signals, including inherited
and component-provided members. The host type includes the interface type;
`Damageable.is(value)` and `Damageable.cast(value)` check the runtime marker,
including inherited and component interfaces. Unknown or duplicate interfaces
report `MINT1313`; missing or mismatched members report `MINT1314`. Interfaces
cannot contain fields or method bodies.

## Systems

A System is a singleton module, not an object. Every field and function is static;
use its `className` from another Mint file (imports are automatic):

```luau
--!strict
@server
extends System
className Matchmaker
service Players

private var secret: number = 0
reactive var queued: number = 0
signal RoundStarted(round: number)

func _init()
    queued = 1
end
private func _ready()
    print("matchmaker ready")
end
func Add()
    queued += 1
end
on Heartbeat(dt: number)
    print(dt)
end
on Shutdown()
    print("closing")
end
```

Call `Matchmaker.Add()` or access `Matchmaker.queued`; there is no `new`, `Destroy`,
instance `self`, pooling, tagging, subclassing or `override` for Systems. Private
members do not appear in the public type. Module signals and expression handlers
are supported; the module-level `maid` owns their connections. Reactive changes in
compiled Mint methods and handlers, including `Matchmaker.queued = ...` from another
class or System, fire `QueuedChanged(new, old)` only when the value changes. Writes
in ordinary Luau are not instrumented. Systems may expose server-authoritative
singleton fields using `@replicated` (see **Replicated Systems** below).

`_init` runs synchronously at require time and may not yield or directly reference
another System. During Startup, `_ready` may yield; dependencies' startup completes
before dependents start, and independent Systems run concurrently. A System's own
`on Startup` runs after its `_ready`; `PreStartup` and `PostStartup` keep their phase
semantics. `startupWarnSeconds` controls the warning for a slow phase. `on Heartbeat`
and other RunService events register static handlers in the normal schedule. Errors
are isolated and reported. With `bootstrap = false`, require the generated
`out/<side>/MintLifecycle` module and call `.load()` before your normal manual
`Mint.runPhases(...)`; `.load()` is idempotent, but an unsuccessful setup cannot be
retried because it may already have registered handlers. It does not start replication.

`on Shutdown` is server-only. The server bootstrap registers `game:BindToClose`,
starts independent handlers in separate threads and runs dependency layers in
reverse order. One shared `shutdownTimeout` budget (seconds, default 25) bounds the
whole sequence; Roblox's shutdown limit is approximately 30 seconds. On timeout a
prerequisite layer is not started while a dependent is still running. Shutdown errors
are warned, and the System maid is cleaned even if its handler errors. Client-side
maid cleanup is attached to the generated bootstrap or manual lifecycle module's
`Destroying` event; delivery when a client disconnects still requires Studio
verification. Shared Systems run independently on both sides. Cyclic imports are
MINT0601: extract shared state or communicate by signal, rather than lazy references.
Use `mint build --verbose` for side-specific dependency layers; the same layers are in
`.mint/manifest.json` under `system_startup` (or the configured cache directory).

## Signals, handlers, scheduling and tags

Declare `signal Changed(value: number)` and use `Changed:Fire(value)` or `object.Changed:Connect(callback)`. `reactive var X: T = value` generates `XChanged(new, old)` for supported writes inside methods/handlers. External writes are not instrumented; unsupported write shapes are diagnosed. Guard against reentrant changes.

```luau
on Changed(value: number)
    print(value)
end
on Heartbeat(dt) after OtherClass priority 2
    print(dt)
end
on Players.PlayerAdded(player: Player)
    print(player.Name)
end
on Startup()
    print("started")
end
```

Own signals and supported service event paths connect in the ready phase and disconnect on destruction. The scheduler shares connections per event and orders class batches using `before`, `after`, and `priority` (or `phase`); cycles are errors. Supported RunService events and sides are listed in `data/events.json` and `data/sides.json`. Startup phases run via the generated per-side bootstrap; see the plan and S07 for ordering and Studio checks. Debug isolates scheduler errors per object; release isolates per batch.

`tags A, B` declares static tags. `dynamic tags` enables `AddTag`/`RemoveTag`; `HasTag` tests membership. `tracked tags A, B` makes those tags available through `Mint.getTagged("A")` and tracked change signals. `tagsStrict` and the config `tags` list validate literal names. Dynamic expressions cannot always be checked statically. Instances are removed from tracking on destruction.

## Enum, struct and match

An enum occupies its own file:

```luau
enum CombatState
    Idle
    Fighting
    Defeated
end
```

The generated module exports constants and a string-union type. A struct is also its own file:

```luau
struct DamageRecord
    amount: number = 10
    state: CombatState = CombatState.Fighting
end
```

`DamageRecord.new(25)` uses defaulted trailing arguments. Data files are imported by name like classes. In a function, a match can test an enum, booleans, nil or literals:

```luau
match State
case CombatState.Idle
    print("waiting")
case CombatState.Fighting
    print("active")
case CombatState.Defeated
    print("done")
end
```

Use `else` when the alternatives are not exhaustive. Exhaustive enum matches are checked; debug builds guard unexpected fallthrough. See `examples/combat` for working typed uses.

## Built-ins and plugins

Mint imports built-ins when referenced: `Timer.after(seconds, callback)`, `Timer.every(seconds, callback)` (handles support `Cancel`/`Destroy`); `Spring.new(initial, stiffness, damping)` with `Target`, `Position` and `Step(dt)`; `TweenHelper.play(instance, info, goals, maid?)`. These three names (`Timer`, `Spring`, `TweenHelper`) and the modules of the enabled plugins are the only runtime modules a `.mint` file can name. `TableUtil` (clone, merge, freeze, deepClone, deepFreeze) exists in the runtime but is **not** imported: a file that names it reports `MINT0320` (unknown name); use Luau's `table.clone` and `table.freeze`. Timers use a shared Heartbeat, fire on the first frame at or after their delay (never before it), and repeating callbacks run at most once per frame. Timer deadlines are measured with `os.clock`, so a slow frame delays a callback but never makes it fire early. Note that Roblox Studio starves Heartbeat for the first few seconds of a Play session (gaps of 1–2 s), which delays *any* frame-driven timer, including `task.delay`; measure after Play has settled.

### Component mixins

A reusable mixin declares `extends Component`; a host composes it with `use Health`
(or `use "./Health"`). Components can use other components, to depth two.
Declare `requires var hp: number` or `requires func Die()` for host members;
types must match and public member collisions are errors. Component defaults,
signals and static tags belong to each host; private fields are namespaced.
Component init/ready hooks run before the host in use order; destruction runs
host-first and components in reverse. RunService handlers share the host batch,
with component callbacks first. Phase handlers are module-level, not per-instance.
Components cannot be constructed, subclassed, or declare replicated fields.
A component may read a scalar required replicated field but must call a host
function to write it; mutable required replicated values and escaping `self` are
conservatively rejected to prevent untracked alias writes (D109). Static/ready
component fields, static methods, and dynamic/tracked component tags are not yet
supported; declare them on the host instead. This mixin is distinct from the
`@component` tagged-instance plugin below.

Enable `plugins = input, component` in `mint.config`. Client-only `Input.bind(action, inputs, touchButton?)` accepts `{EnumItem}`, with `rebind`, `unbind`, `getBindings`, `touchButton`, `keyLabel`, `clear`, and action signals such as `on Input.Attack(pressed: boolean)`. An action's signal fires `true` once per observed press and `false` once per press that ends, so presses and releases always pair: binding emits nothing, a `Cancel` with no press behind it (unbind, focus loss, a `None` input) emits nothing, and rebind/unbind/clear while pressed emit one release before the binding goes away (D050). `@component("Tag")` on a class with public `_init(instance: Instance)` creates and destroys objects with CollectionService tags; `ComponentService.get(class, instance)` retrieves one. Plugin descriptors can add annotations, fields, modules and lifecycle templates; see `plugins/` and D036–D041. `@remote` and `@replicated` need `plugins = replication`; see the replicated fields section for the supported rules.

## Client replica bindings

With the `replication` plugin enabled, a client view can bind to each instance of
a replicated server class:

```luau
@client
@bind(Enemy)
className EnemyView

func _init()
    print(target.Id)
end
on target.HpChanged(new, old)
    print(new, old)
end
func _destroy()
    print("view removed")
end
```

`target` is a protected, typed replica; `_init` takes no arguments. Each replica
gets one view, including replicas present before registration. Removal destroys
the view and disconnects its managed handlers. Automatic bootstrap registers
bindings before Startup and the replication Ready handshake. With
`bootstrap = false`, call the client `MintRemotes.load()` to register and start
bindings. Debug leak reports include live views. `MINT1501` reports invalid bind
declarations and writes to the protected target. Binding views currently must be
unpooled root Object classes without components; computed writes to `self` and
escaping `self` are also rejected pending protected-field analysis (D112/D113).

## Remotes

With `plugins = replication`, annotate a `static func` in a `@server` or `@client` class with `@remote`. The class's side decides the direction:

```
@server
className Shop

@remote                                       -- client to server event
static func Buy(player: Player, order: Purchase)
    revenue += PriceOf(order)
end

@remote(timeout = 5)                          -- client to server request
static func GetPrice(player: Player, id: string): Receipt
    return PriceFor(id)
end
```

```
@client
className Hud

@remote                                       -- server to client, to one player
static func ShowMessage(text: string) ... end

@remote(to = all)                             -- server to client, to everyone
static func Announce(text: string) ... end

@remote(to = except)                          -- to everyone but one player
static func AnnounceExcept(text: string) ... end
```

Rules the compiler enforces: the function must be `static` (`MINT1001`); the side must be explicit because a shared default side cannot own a remote (`MINT1002`); a client-to-server handler declares `player: Player` first and a server-to-client handler must not (`MINT1003`, `MINT1013`); parameters are numbers, strings, booleans, `Vector2`/`Vector3`/`CFrame`/`Color3`, shared enums and structs, optionals and arrays of these (`MINT1004`), with the enum or struct shared, not owned by one side (`MINT1005`); `@remote(...)` takes only `to`, `timeout` and `reliable` (`MINT1006`); qualified names are unique (`MINT1007`); a server-to-client handler returns nothing (`MINT1008`); `to` is server-to-client only (`MINT1009`).

Every class with remotes gets `<Class>Remotes.luau` in `out/shared/`, a facade exporting only the stubs, so the analyzer accepts a call with the right argument and return types and rejects everything else. A client file that mentions `Shop` is bound to `ShopRemotes`, not to the server class: calling `Shop.Prices` or `Shop.new()` is `MINT1010`, and using `Shop` as a type is `MINT1011`. The facade is what makes the other side's surface visible without shipping the other side's code.

Registration happens in `out/<side>/MintRemotes.luau`. The bootstrap calls `MintRemotes.load()` before the first startup phase; with `bootstrap = false` call it yourself, once, per side. It is idempotent. A class whose remotes all point away from a side still puts that side's facade in the loader, because that is what creates the remote instances the other side fires at (`Net.declare`, D061).

At runtime `Net` rate-limits per player per remote (`remoteRate` calls per `remoteWindow` seconds, token bucket), validates before calling the handler, and isolates handler errors, so a bad call never reaches user code and a user error never reaches the caller. A violation fires `Net.Violation:Connect(function(player, remote, reason) end)`; Mint never kicks or bans, because the game decides policy. Validation checks types and bounds only — a handler still enforces its own rules (ownership, cooldown, distance), since an exploiter can fire any remote the server exposes. A request returns `nil` on timeout, validation failure or handler error, deliberately without distinguishing them, so a handler should be idempotent. In debug the client also validates before sending and raises at the call site, which points the traceback at your `.mint` line; release trusts the server, which validates anyway. The full list of limits — no replay protection, no ordering guarantee across different remotes, a late-loaded class registering late, and what a timed-out request does — is in `REPLICATION.md` §9a.

Bound a parameter on the annotation itself with a nested table: `@remote(itemId = { maxLen = 32 })`, `@remote(count = { min = 1, max = 99 })`, `@remote(ids = { maxCount = 16 })`. Without one, the configured default applies and `MINT1101` tells you so. A dotted key (`@remote(itemId.maxLen = 32)`) is rejected with the nesting shown in the fix text, because Luau named arguments cannot contain a dot.

Two optional extras. `reliable = false` on a `@remote` puts it on an `UnreliableRemoteEvent`, for state that is re-sent constantly and where a lost packet beats a stale one; the facade, the validators and the arity are unchanged. `Net.dump()` returns a sorted, human-readable report of every registered remote with its rate, timeout and call/reject/error counts, which is what to paste into a bug report; `Net.stats()` is the table form for code.

Configuration: `remoteBackend = remoteevent` (the only backend; `buffer` reports that it is not implemented yet), `remoteFolder = MintRemotes`, `remoteRate = 30`, `remoteWindow = 1`, `remoteMaxString = 200`, `remoteMaxArray = 64`, `remoteTimeout = 10`. See [REPLICATION.md](REPLICATION.md) for the design, the IR and the security checklist, and `examples/shop` for a worked two-class game.

## Replicated fields

With `plugins = replication`, annotate a field in a `@server` class with `@replicated`
and every client receives a read-only copy of it. The class must be explicitly
`@server` (`MINT1202`), the field must not be `private` or `@ready`, and ordinary
instance classes cannot replicate `static` fields (`MINT1201`, `MINT1205`), and its type must be one a remote could carry
(`MINT1203`) — the same set, so a project has one answer to "what can cross the wire".

```
@server
@replicated
className Enemy
pooled 16

@replicated var hp: number = 100
@replicated var state: CombatState = CombatState.Idle
@replicated var position: Vector3 = Vector3.zero
@replicated var loot: { string } = {}

func Damage(amount: number)
    hp -= amount                    -- marked: sends only when the value changed
end

func AddLoot(item: string)
    table.insert(loot, item)        -- the table is the same value...
    replicate(loot)                 -- ...so name it explicitly
end
```

Every assignment the compiler can see is marked for you: `=`, compound assignments,
in-place member and index writes, and `table.insert`/`table.remove` on a replicated
field. A plain assignment is compared before sending, so writing the same value twice
costs one message. A table is mutated in place, so it cannot be compared — that is
what `replicate(field)` is for, and it is accepted only as a statement call naming one
replicated field of this class (`MINT1208`).

Two write forms cannot be seen by a source scan: a write through an alias
(`local e = self; e.hp = 1`) and a write from outside the class. In debug the
`replicationAudit` pass finds them and warns once per class and field, naming the
sent and actual values; in release nothing detects them (D067). An unsupported
write form *is* a compile error (`MINT1207`), so the silent cases are only the ones
no scan can reach.

On a client, `Enemy` is the generated facade and its surface is the replica type:
`Enemy.onEach(fn)`, `Enemy.getAll()`, `Enemy.getById(id)` (an `EnemyReplica?`: there
may be no replica with that id, and strict mode reports an unchecked use), `Enemy.count()`, the
`Enemy.Added`/`Enemy.Removed` signals, and on each replica `Id`, the replicated fields
(read-only), one `<Field>Changed(new, old)` per field, and `Destroyed`. There is no
`Enemy.new()` and no server method: those are `MINT1010`. A replica's fields are set
before `Added` fires, and every signal from a batch fires after the whole batch has
been applied, so a handler never sees a half-updated world. A write to a replica
raises at the caller's line in debug. In release a replica is a plain table, so a write
changes only that client's copy: it is not sent to the server, the server never reads
it, and the local value stays until the server next updates that field (the next
update overwrites it). Never trust client memory for server state (see
[REPLICATION_R2.md](REPLICATION_R2.md) §6).

Ids are positive integers assigned by the server. A recycled pooled instance gets a
new id, so a client never sees the old object's updates arrive on the new one.
Annotation option: `@replicated(rate = 20)` per class. `chunk` is accepted in the
class annotation and recorded in IR but is **not enforced per class** (D114).
Explicit `chunk` emits warning MINT1215; use the project-wide
`replicationSnapshotChunk` instead (D118). Project-wide
`replicationRate = 20`, `replicationReport = 0` (debug report interval in seconds), `replicationSnapshotChunk = 50`, `replicationMaxBatchValues =
2000`, `replicationAudit = 5` (see `REPLICATION_R2.md` §10). Batches larger than the
value limit are split on op boundaries, so a message can exceed it only when a single
op does.

Limits, in full: replicated fields are public to every client; there is no interest
filtering; some alias and external writes evade the syntactic diagnostics and are undetectable in release; a replicated table
is sent whole; at most 32 replicated fields per class including inherited ones
(`MINT1204`); transport is one reliable ordered `RemoteEvent` with no prediction or
rollback; ids are server-session local. See [REPLICATION_R2.md](REPLICATION_R2.md) and
`examples/combat` for a worked enemy.

## Replicated Systems

A `@server` System may declare `@replicated var` with `plugins = replication`.
There is one server value and a direct client facade, not an instance collection:

```luau
-- server
@server
extends System
className ScoreSystem
@replicated var score: number = 0
func Add(points: number)
    score += points
end

-- client: Startup can subscribe before replication starts
on Startup()
    ScoreSystem.ScoreChanged:Connect(function(new, old)
        print(new, old)
    end)
    ScoreSystem.onReady(function()
        print(ScoreSystem.score)
    end)
end
```

`ScoreSystem.isReady()` becomes true when its initial Create has arrived and the
join snapshot completes. `onReady` calls a late subscriber immediately. All fields,
signals and readiness methods exist at require time. Before readiness, literal and
shared enum defaults are available; other initializers yield `nil` even when their
field is typed non-nil. Wait for `onReady` before relying on a value. Debug warns
once per field for an early read, and the compiler warns where it can see one
(`MINT1216`, see "Nil safety"). Initial Create does not fire `Changed`; subsequent
changes fire `(new, old)` in wire order. Singleton IDs occupy the reserved range
`2^32 + classKey`; instances use IDs below that range. IR version 3 carries
`singleton` and `singletonId` and matches the runtime spec version.

The server instruments visible System writes, including `ScoreSystem.score += 1`
from another server class or System, and table mutations; `replicate(field)` marks
an otherwise invisible alias mutation. Arbitrary writes through aliases are not
instrumented automatically: debug auditing warns, release cannot detect them.
Obvious client assignments are MINT1209. Debug proxy writes raise at the caller;
in release they modify only that client's local view until the next server update.
Neither the server nor another client sees the local write. No `getAll`, `new` or
`Destroy` exists for a singleton. As with ordinary replicas, clients must not be
trusted and table values are sent in full. Debug and release paths are tested in
Lune; actual Studio network timing remains a Studio verification.

## Nil safety

Mint has no type checker of its own (D123). `mint check` and the editor run luau-lsp on the generated Luau and map what it finds back to `.mint` lines. How much it finds depends on the mode of each file:

- A file whose first line is `--!strict` is checked in strict mode; `--!nonstrict` and `--!nocheck` are passed through the same way.
- A file without a mode comment is checked in **nonstrict** mode, where an unannotated local is `any` and most nil mistakes are not reported.
- `typeStrict = true` in `mint.config` checks every file without a mode comment in strict mode. Mint only forwards the setting (a base `.luaurc` given to luau-lsp); it changes what is reported and no generated code. Default `false`; `mint init` writes `typeStrict = true` and a strict `out/.luaurc` into a new project. For a `typeStrict = true` project a build writes `out/.luaurc` again when it is missing and prints a `note:` line; it never reads or changes one that exists, and a project without the key gets none (D177).

What is reported, measured with luau-lsp 1.70.1 (old solver, and the new one with `analyzerFlags = LuauSolverV2=true`):

| Nil source | Nonstrict | Strict | Report |
|---|---|---|---|
| `Enemy.cast(v)` used unchecked | no | yes | `Value of type 'Enemy?' could be nil` |
| Optional field (`var target: Part? = nil`) used unchecked | old solver only | yes | `Value of type 'Part?' could be nil` |
| Client: `Enemy.getById(id)` used unchecked | no | yes | `Value of type 'EnemyReplica?' could be nil` |
| `part:FindFirstChild("x")` used unchecked | no | yes | `Value of type 'Instance?' could be nil` |
| `workspace:FindFirstChild("x")` used unchecked | no | new solver only | the old solver types it `any` |
| Optional signal parameter used unchecked; `Fire(nil)` for a non-optional parameter | old solver only | yes | `Value of type 'Part?' could be nil`; `Expected this to be 'number', but got 'nil'` |
| Client: replicated System field read before the System is ready | Mint: `MINT1216` | Mint: `MINT1216` | luau-lsp reports nothing; see below |
| `has` field used after `Destroy` | no | no | nothing static; a debug build reports `use after Destroy` when it happens |

What strict mode cannot do: it does not make a declared non-optional type optional (the last two rows), and it reports nothing about a value of type `any`, which includes everything that comes from a parameter without a type.

**`MINT1216`, `replicated-read-before-ready`.** On a client, a `@replicated var` of a System whose initial value is not a literal or a member of a shared enum is `nil` until the System is ready, although its type does not say so (see "Replicated Systems"). Mint warns where client or shared code reads such a field outside these forms:

```luau
ScoreBoard.onReady(function()
    print(ScoreBoard.startedAt)          -- inside an onReady callback
end)
if ScoreBoard.isReady() then ... end     -- inside the then block
if not ScoreBoard.isReady() then return end
print(ScoreBoard.startedAt)              -- after an early return (or break, continue)
while not ScoreBoard.isReady() do task.wait() end
print(ScoreBoard.startedAt)              -- after a loop that waits (also repeat ... until)
```

The rule looks at the text of one body. It does not follow calls: a read in a method that only runs after readiness is reported too, which is why the warning says "possible", lists both possibilities and offers no fix. Not looked at: field initializers, and reads through an alias such as `local board = ScoreBoard`. A field with an optional type, or with a literal or shared enum default, is never reported. Level and inline allow work as for every lint ([LINTS.md](LINTS.md)).

## Errors at run time (debug builds)

Some nil values are only found when the game runs. In a debug build, when a callback that Mint runs raises an error and Mint catches it, Mint prints a report in place of the plain message:

```
[MINT2001] Mint scheduler: a Heartbeat handler of Ticker raised an error
  where: src/Ticker.mint:7, in Ticker.Heartbeat
  error: out/shared/Ticker:7: attempt to index nil with 'ticks'
  possible causes (Mint cannot tell which applies; check each):
    - field `target` is declared `Ticker?` and is read on line 7; `ticks` is a member of that class
  traceback:
    out/shared/Ticker:7 function __on_Heartbeat_0
    out/shared/Mint/Scheduler:83 function dispatch
```

(From a Lune run of `tests/fixtures/r9-entry`. In Studio the text before the line number is the path of the module in the DataModel, for example `ServerScriptService.ServerCode.ProbeTicker:11`, and the whole report is one orange entry in Output with its indentation kept. This was seen in the owner's Round 9 sitting for `MINT2001`, a frame handler on a server; `docs/STUDIO_TODO.md` quotes the Output. The reports `MINT2002` to `MINT2006` have not been seen in Studio.)

- `where` is the `.mint` file, line and method. Generated Luau keeps the line numbers of the source.
- `error` is the message of the Luau VM, unchanged and printed once.
- `possible causes` are facts about that method which the compiler recorded: an optional field read there, `<Class>.cast(...)` or `<Class>.getById(...)` called there, a `FindFirst...` call, a replicated System field that is nil before readiness, a field without an initial value, a field of a pooled class, a parameter that is optional, untyped or `any`. Mint does not know which one applies, or whether any does, and it gives no fix. When the message is one Mint has no pattern for (an `error("...")` of the game's own, for example), or the method has nothing recorded, the report says `hints: none; Mint has no hints for this error`.
- `traceback` is the stack at the raise.

Where it applies:

| Code | Callback | What Mint does after catching the error |
|---|---|---|
| `MINT2001` | a handler of a scheduled engine event (`on Heartbeat` and the like), in a class or a System | the other objects and handlers still run; the handler runs again on the next event, so the report repeats |
| `MINT2002` | `on PreStartup`, `on Startup`, `on PostStartup` | the other handlers and the later phases still run |
| `MINT2003` | the startup of a System | the other Systems of the layer and the later layers still start, also the ones that depend on it |
| `MINT2004` | the shutdown of a System | the other Systems still shut down |
| `MINT2005` | a `@remote` handler | the call ends; a request returns nil; `Net.stats()` counts it |
| `MINT2006` | the constructor or `Destroy` of a `@bind` view | that replica has no view; other replicas are not affected |

`mint explain MINT2001` prints the entry of a code.

Where it does not apply. Mint does not catch these, so the engine prints them as it always has, and no report appears:

- `_init`, field initializers and `_ready`;
- handlers of signals (`on Enemy.Died`), of service events and of timers;
- `_destroy` and cleanup tasks;
- a `Changed` handler of a reactive field, the attach of a `@component`, and the cleanup of a System: Mint catches these to restore its own state and raises the error again unchanged;
- any function called from code that Mint does not start, such as a Script of the game that calls a class method.

A release build has none of this: no `Mint/Explain` module, no recorded facts, and the same one-line messages as before (`Mint scheduler: <message>`, `Mint Startup handler <name>: <message>`, and so on; a `@remote` handler that raises prints nothing in release). An error is never swallowed in either mode: if building the report fails, Mint prints the plain message.

Cost in a debug build, measured in Lune (`scripts/bench-explain.sh`): about 15 KB for `Mint/Explain` once per project and a few hundred bytes per class; nothing per call of a method; a frame handler is called under `xpcall` instead of `pcall`. The report itself is built only when an error is caught. The figures are in `docs/PROGRESS.md` ("R9 M2 note", "R9 M3 note"). In Studio, one run on the owner's machine with 2000 objects: 209 ns per object per frame in a debug build, 79 ns in a release build ("R9 M7 note").

## Runtime lints

Some mistakes in how a program uses Mint can only be seen while the game runs: an object used after `Destroy`, a client that writes replicated state, a start phase that never finishes. The Mint runtime detects fourteen such conditions. Each is a lint of stage `runtime`: it has a code, a name, a category and a level, and `mint lints` lists it with the others.

```
lint.use-after-destroy = warn      -- one lint, by name or by code (lint.MINT2102)
lint.network = deny                -- a whole category, compile-time and runtime lints alike
```

The level is written into a **debug** build when it is built, and the runtime acts on it when the condition occurs:

| Level | In a debug build |
|---|---|
| `allow` | nothing is printed |
| `warn` | one line in the Output: the code, then the message, for example `[MINT2101] double Destroy on pooled Bullet` |
| `deny` | the same text is raised as an error, in the code Mint was running when it saw the condition (the table below says where that is) |
| `forbid` | as `deny`; and a `lint.<name>` line that lowers it is a build error (`MINT0007`) |

A **release** build does not read the levels. It behaves as it did before these conditions had codes, which the last column gives.

| Code | Name | Default | What happened | With `deny`, the error is raised | Release build |
|---|---|---|---|---|---|
| `MINT2101` | `double-destroy-pooled` | warn | `Destroy` on a pooled object that is already destroyed | in the caller of the second `Destroy` | silent; the second call does nothing |
| `MINT2102` | `use-after-destroy` | deny | a field of an unpooled object read or written after `Destroy` | at the line that reads or writes | no check; the fields stay readable and writable |
| `MINT2103` | `reentrant-changed` | warn | a `Changed` handler of a reactive field writes that field; the value is stored and the nested signal is not fired | at the write inside the handler. The handler stops there; it runs in the thread of its signal, so the first writer goes on | silent; the nested signal is not fired |
| `MINT2104` | `replication-desync` | warn | the server audit finds a `@replicated` field that changed without an instrumented write | out of the audit pass; the rest of that pass is skipped | no audit |
| `MINT2105` | `early-replicated-read` | warn | a client reads a `@replicated` System field before the System is ready | in the code that read the field | no check |
| `MINT2106` | `replica-write` | deny | a client assigns a field of a replica or a `@replicated` System field | at the assignment | no check; the local copy changes until the next update |
| `MINT2107` | `unknown-replication-class` | warn | a client receives an object of a class it has no description for | while the batch is applied; the rest of the batch is not applied | the object is skipped silently |
| `MINT2108` | `unknown-replication-op` | warn | a replication batch has an operation code this build does not know | while the batch is read; the batch is dropped either way | the rest of the batch is dropped silently |
| `MINT2109` | `slow-startup-phase` | warn | a start phase runs longer than `startupWarnSeconds` | out of the start sequence: the bootstrap script stops and the later phases do not run | prints the message, without the code |
| `MINT2110` | `slow-system-startup` | warn | Systems of one layer are still starting after `startupWarnSeconds` | out of the start sequence, as above | prints the message, without the code |
| `MINT2111` | `system-shutdown-timeout` | warn | System shutdown did not finish within its time limit | out of the shutdown, which has given up at that point anyway | prints the message, without the code |
| `MINT2112` | `bootstrap-root-missing` | warn | a folder the bootstrap waits for did not appear | out of `Mint.waitForRoot`: the bootstrap script stops | prints the message, without the code |
| `MINT2113` | `remote-violation` | warn | a remote call was rejected (rate limit, invalid arguments) | in the handler of that call, after the `Net.Violation` listeners ran; the call is rejected either way | prints nothing; `Net.Violation` fires |
| `MINT2114` | `remote-never-arrived` | warn | a client handler waited for its remote and it never appeared | in the thread that waited; nothing else changes | the handler is not connected; prints nothing |

For `MINT2105`, `MINT2110`, `MINT2111` and `MINT2112` the `deny` column is read from the runtime source. No test sets a level for these four; the other ten are tested at every level.

What the levels do not do:

- `deny` does not fail a build. The condition does not exist until the game runs.
- With `allow` and `warn`, the two checks that exist only to report (`MINT2102`, `MINT2106`) let the read or write through, so the program behaves as in a release build. `warn` reports a destroyed object once, not at every use.
- An inline `-- mint:allow(...)` cannot name a runtime lint (`MINT0005`): there is no source line for it to cover. Set the level in `mint.config`.
- The presets `relaxed` and `strict` do not change a runtime lint.
- The two messages the generated client bootstrap prints while it waits for `ReplicatedStorage` have no level: they are printed before any Mint module can be loaded.

The message after the code is the text Mint printed before Round 9. `mint explain MINT2104` gives the possible causes of a code; Mint does not know which applies, so it gives no fix.

Verified in Lune: `MINT2101`, `MINT2102`, `MINT2103` and `MINT2109` at every level on code built by `mint`; `MINT2104`, `MINT2106`, `MINT2107`, `MINT2108` and `MINT2113` at every level, and `MINT2114` at `allow` and `warn`, against the runtime module with stand-in services. `MINT2105`, `MINT2110`, `MINT2111` and `MINT2112` go through the same call and are tested only for the message they print as written. Seen in Studio (the owner's Round 9 sitting, a server in Run mode): `MINT2101` at `deny`, raised at the caller, and `MINT2102` at `warn`, one orange entry for two reads. No other runtime lint and no other level has been seen in Studio.

## Per-project syntax

A project can rename Mint's own keywords and use `{ ... }` blocks for Mint declarations through `mint.toml` next to `mint.config`; Luau syntax never changes. For example:

```toml
[syntax]
blocks = "braces"
[syntax.keywords]
className = "kind"
var = "field"
func = "fn"
```

The configuration applies only to that project root, keeps line numbers 1:1 with generated Luau, and is used by both the compiler and `mint lsp`. Renaming a keyword to a Luau reserved word or another Mint keyword is an error on `mint.toml` (`MINT0001`). See [SYNTAX.md](SYNTAX.md) for the full format, the renamable keywords, the brace rules and diagnostics.

## Configuration and diagnostics

`mint.config` uses `key = value`, comma-separated lists and `--` comments. Paths (`src`, `out`, `project`, `cache`), mode, default side, registry behavior, bootstrap, tag policy, analyzer, definitions, `typeStrict` (see "Nil safety") and plugins are configured there; `mint init` writes defaults. `defaultSide = shared | none` is the side of a class without `@server` or `@client`; with `none` every class must name its side (`MINT0905`). `registryName` (default `Classes`) names the generated registry module of each side and must be a valid identifier. `allowFakeVendor` is accepted and read by no code. `clientWaitForChild`, `useReadModifier` and `nativeScheduler` are opt-in. **Leave `useReadModifier = false`:** it emits Luau's `read` property modifier, which Studio's analyzer rejects with `read keyword is illegal here` (only luau-lsp's new solver accepts it). `clientWaitForChild = false` is the Studio-verified default; turning it on makes client requires use `:WaitForChild` chains. `nativeScheduler = true` emits `--!native` on the generated Scheduler module only (D051): Studio measured ~17–26% faster release dispatch and ~13% in debug, but it is off by default because the gain is modest, shrinks at 50k instances, and native code costs extra compile time per platform. Turn it on when profiling shows scheduler dispatch is hot. Warnings normally do not fail; use `--deny-warnings` to make them errors. See [ERRORS.md](ERRORS.md) and `mint explain CODE` for fixes. See [DECISIONS.md](DECISIONS.md) for supported limits and upstream vendor warnings.
