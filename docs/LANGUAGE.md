# Mint language reference

Mint is Luau with class declarations and a few contextual additions. A `.mint` file declares one class (the default), enum, or struct. Ordinary `.luau` files are copied through. Start with `--!strict`. Headers must precede members, one per line. Most keywords have special meaning only at the beginning of a top-level line; inside bodies `local on = 1` and `string.match` are still ordinary Luau.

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

The example illustrates forms, not a complete game. `className` (or `name`) sets the class name, otherwise the filename is used. `@server` and `@client` select a side; default is configured in `mint.config`. `extends` accepts one class. Headers and annotations are optional. `var x := expression` infers simple literal and known Roblox constructor types; use an explicit type for other expressions, especially tables. Modifiers follow `private`, `static`, `reactive` order. Public instance fields and methods appear in the exported type; private ones do not. Top-level locals, local functions, types and imports are Luau. A top-level local function cannot access class members; use a private func instead.

Use `Player.new(...)`; arguments come from `_init`, including inherited `_init` if not overridden. Bare field reads and assignments mean `self.Health`; bare method calls mean `self:Damage(...)`. Locals, parameters and loop variables cannot shadow members. Static members work from static functions; instance members cannot. Use `super.Method(...)` (not `super:Method(...)`) for parent calls. A bare method cannot be used as a value; wrap it in a closure. Automatic imports resolve uniquely named project classes and known services; dependencies and sides are checked. A server-only class cannot be referenced from shared/client code and vice versa.

`_init` runs synchronously. `_ready` and `@ready var` run in the asynchronous ready phase; `Destroy()` calls `_destroy`, disconnects managed handlers and cleans the maid. Call `Destroy` on every object. `maid` is available when needed; add cleanup tasks to it. The generated `Class.is(value)` checks class ancestry; `Class.cast(value)` asserts and returns it. In bodies `value is Class` is equivalent to `Class.is(value)` (complex operands need parentheses). The compiler does not promise automatic type narrowing after `is`.

`pooled` optionally specifies capacity. A destroyed object can be reused and its defaults and lifecycle state reset. Never retain or use a reference after Destroy: it can alias a new occupant. Existing running callbacks may still hold a stale reference. Debug mode detects some misuse but cannot make stale references safe.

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

Own signals and supported service event paths connect in the ready phase and disconnect on destruction. The scheduler shares connections per event and orders class batches using `before`, `after`, and `priority`; cycles are errors. Supported RunService events and sides are listed in `data/events.json` and `data/sides.json`. Startup phases run via the generated per-side bootstrap; see the plan and S07 for ordering and Studio checks. Debug isolates scheduler errors per object; release isolates per batch.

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

Mint imports built-ins when referenced: `Timer.after(seconds, callback)`, `Timer.every(seconds, callback)` (handles support `Cancel`/`Destroy`); `Spring.new(initial, stiffness, damping)` with `Target`, `Position` and `Step(dt)`; `TweenHelper.play(instance, info, goals, maid?)`; `TableUtil` clone/merge/freeze/deepClone/deepFreeze. Timers use a shared Heartbeat, fire on the first frame at or after their delay (never before it), and repeating callbacks run at most once per frame. Timer deadlines are measured with `os.clock`, so a slow frame delays a callback but never makes it fire early. Note that Roblox Studio starves Heartbeat for the first few seconds of a Play session (gaps of 1–2 s), which delays *any* frame-driven timer, including `task.delay`; measure after Play has settled.

Enable `plugins = input, component` in `mint.config`. Client-only `Input.bind(action, inputs, touchButton?)` accepts `{EnumItem}`, with `rebind`, `unbind`, `getBindings`, `touchButton`, `keyLabel`, `clear`, and action signals such as `on Input.Attack(pressed: boolean)`. An action's signal fires `true` once per observed press and `false` once per press that ends, so presses and releases always pair: binding emits nothing, a `Cancel` with no press behind it (unbind, focus loss, a `None` input) emits nothing, and rebind/unbind/clear while pressed emit one release before the binding goes away (D050). `@component("Tag")` on a class with public `_init(instance: Instance)` creates and destroys objects with CollectionService tags; `ComponentService.get(class, instance)` retrieves one. Plugin descriptors can add annotations, fields, modules and lifecycle templates; see `plugins/` and D036–D041. `@remote` needs `plugins = replication`; `@replicated` is reserved, not implemented.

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

## Configuration and diagnostics

`mint.config` uses `key = value`, comma-separated lists and `--` comments. Paths (`src`, `out`, `project`, `cache`), mode, default side, registry behavior, bootstrap, tag policy, analyzer, definitions and plugins are configured there; `mint init` writes defaults. `clientWaitForChild`, `useReadModifier` and `nativeScheduler` are opt-in. **Leave `useReadModifier = false`:** it emits Luau's `read` property modifier, which Studio's analyzer rejects with `read keyword is illegal here` (only luau-lsp's new solver accepts it). `clientWaitForChild = false` is the Studio-verified default; turning it on makes client requires use `:WaitForChild` chains. `nativeScheduler = true` emits `--!native` on the generated Scheduler module only (D051): Studio measured ~17–26% faster release dispatch and ~13% in debug, but it is off by default because the gain is modest, shrinks at 50k instances, and native code costs extra compile time per platform. Turn it on when profiling shows scheduler dispatch is hot. Warnings normally do not fail; use `--deny-warnings` to make them errors. See [ERRORS.md](ERRORS.md) and `mint explain CODE` for fixes. See [DECISIONS.md](DECISIONS.md) for supported limits and upstream vendor warnings.
