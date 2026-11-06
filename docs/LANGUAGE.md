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

Enable `plugins = input, component` in `mint.config`. Client-only `Input.bind(action, inputs, touchButton?)` accepts `{EnumItem}`, with `rebind`, `unbind`, `getBindings`, `touchButton`, `keyLabel`, `clear`, and action signals such as `on Input.Attack(pressed: boolean)`. An action's signal fires `true` once per observed press and `false` once per press that ends, so presses and releases always pair: binding emits nothing, a `Cancel` with no press behind it (unbind, focus loss, a `None` input) emits nothing, and rebind/unbind/clear while pressed emit one release before the binding goes away (D050). `@component("Tag")` on a class with public `_init(instance: Instance)` creates and destroys objects with CollectionService tags; `ComponentService.get(class, instance)` retrieves one. Plugin descriptors can add annotations, fields, modules and lifecycle templates; see `plugins/` and D036–D041. `@remote` and `@replicated` are reserved, not implemented.

## Configuration and diagnostics

`mint.config` uses `key = value`, comma-separated lists and `--` comments. Paths (`src`, `out`, `project`, `cache`), mode, default side, registry behavior, bootstrap, tag policy, analyzer, definitions and plugins are configured there; `mint init` writes defaults. `clientWaitForChild`, `useReadModifier` and `nativeScheduler` are opt-in. **Leave `useReadModifier = false`:** it emits Luau's `read` property modifier, which Studio's analyzer rejects with `read keyword is illegal here` (only luau-lsp's new solver accepts it). `clientWaitForChild = false` is the Studio-verified default; turning it on makes client requires use `:WaitForChild` chains. `nativeScheduler = true` emits `--!native` on the generated Scheduler module only (D051): Studio measured ~17–26% faster release dispatch and ~13% in debug, but it is off by default because the gain is modest, shrinks at 50k instances, and native code costs extra compile time per platform. Turn it on when profiling shows scheduler dispatch is hot. Warnings normally do not fail; use `--deny-warnings` to make them errors. See [ERRORS.md](ERRORS.md) and `mint explain CODE` for fixes. See [DECISIONS.md](DECISIONS.md) for supported limits and upstream vendor warnings.
