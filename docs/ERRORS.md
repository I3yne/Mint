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

**Fix:** Break the cycle or move shared definitions to another module.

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

## MINT9001 — Runtime or vendor unavailable

A required runtime module or owner-supplied vendor library is missing.

**Fix:** Restore the required vendor source and license, or fix the runtime manifest.

```
-- missing Trove when a class needs maid
```

## Location fixtures

Coverage of location assertions: whether a test checks *which line* a
diagnostic points at, not merely which code it reports. `scripts/gen-errors.py`
rebuilds both lists from the test sources, so they cannot drift.

33 of 48 codes have a location fixture:

```
MINT0001 MINT0002 MINT0101 MINT0102 MINT0120 MINT0121 MINT0202 MINT0210 MINT0211 MINT0301 MINT0310 MINT0311 MINT0312 MINT0313 MINT0314 MINT0320 MINT0330 MINT0401 MINT0410 MINT0501 MINT0502 MINT0603 MINT0712 MINT0720 MINT0721 MINT0722 MINT0730 MINT0731 MINT0810 MINT0811 MINT0904 MINT0905 MINT9001
```

The remaining 15 codes have no location assertion yet. Many
still report a real source span; they simply lack a test pinning it:

```
MINT0110 MINT0111 MINT0201 MINT0212 MINT0420 MINT0601 MINT0602 MINT0701 MINT0702 MINT0703 MINT0710 MINT0711 MINT0901 MINT0902 MINT0903
```
