# Mint diagnostic codes

Generated from `data/errors.json`. Run `mint explain MINT0311` for a specific code.

Every code has a **certainty** (decision D124). `definite`: Mint has established what is wrong, and the entry gives a fix.
`probable`: the reported condition is real but has several possible causes, or the check is a heuristic that is usually right.
`possible`: the reported condition may not be a problem at all. A code that is not `definite` never gives a fix, only the possible causes.

## MINT0001 — Unknown configuration key

The config key is not recognized or its value is invalid.

**Certainty:** definite. Decided by the project's files and settings alone (mint.config, the Rojo project file, the files on disk). There is nothing to guess.

**Fix:** Check spelling and allowed values in mint.config.

```
defautSide = shared
```

## MINT0002 — I/O or project path error

A required file or directory cannot be read, created, or safely used.

**Certainty:** definite. Decided by the project's files and settings alone (mint.config, the Rojo project file, the files on disk). There is nothing to guess.

**Fix:** Check paths, permissions, symlinks, and project layout.

```
src = missing-folder
```

## MINT0003 — Source file is not valid UTF-8

A `.mint` file contains bytes that are not UTF-8, usually because an editor saved it as UTF-16 or a legacy code page. The diagnostic points at the first invalid byte.

**Certainty:** definite. Decided by the project's files and settings alone (mint.config, the Rojo project file, the files on disk). There is nothing to guess.

**Fix:** Save the file as UTF-8 (with or without a byte-order mark).

```
-- a file saved as UTF-16 or Latin-1
```

## MINT0004 — Nesting too deep or expression too long

Brackets and blocks may nest at most 200 levels, and a single expression may hold at most 4000 tokens. The compiler's parser is recursive, so deeper input would exhaust the stack instead of producing a diagnostic.

**Certainty:** definite. The construct is recognised and is outside a documented limit of Mint. The limit is fixed, so the report is exact.

**Fix:** Split the expression or block into smaller named pieces.

```
local x = ((((((( ... 201 levels ... )))))))
```

## MINT0005 — Unknown lint, lint category, level or preset

A `lint.<name> = <level>` line in mint.config, a `lints = <preset>` line, or an inline `-- mint:allow(<name>, "reason")` comment names something Mint does not know. An unknown name is an error rather than ignored, so that a misspelled setting cannot silently leave a check on or off. An inline comment that names a runtime lint is the same error: a runtime lint is reported while the game runs, so there is no source line for the comment to cover; its level is set in mint.config.

**Certainty:** definite. Decided by the project's files and settings alone (mint.config, the Rojo project file, the files on disk). There is nothing to guess.

**Fix:** Use a lint name, lint code or category listed by `mint lints`; a level of allow, warn, deny or forbid; a preset of relaxed, default or strict.

```
lint.netwrok = deny
```

## MINT0006 — Lint directive without a reason

An inline directive is written `-- mint:allow(<lint>, "reason")`. The reason is required and must be a non-empty quoted string, so that a reader of the code can tell why the check was switched off at that place.

**Certainty:** definite. The comment starts with `mint:allow` and does not have the documented form. The form is fixed, so the report is exact.

**Fix:** Write the lint name, a comma, and a quoted reason inside the parentheses.

```
-- mint:allow(yield-in-init)
```

## MINT0007 — A forbidden lint cannot be allowed or lowered

`forbid` is `deny` that nothing more specific may change. When mint.config sets a lint or its category to `forbid`, a `lint.<name>` line that lowers one lint of that category and an inline `-- mint:allow` for it are both errors, wherever they appear.

**Certainty:** definite. Both settings are written in the project and Mint read both; `forbid` is defined as not overridable.

**Fix:** Remove the override and fix what the lint reports, or change `forbid` to `deny` in mint.config if overrides should be possible.

```
lint.network = forbid
lint.remote-default-limit = allow
```

## MINT0101 — Invalid Mint declaration

A declaration, header, modifier, parameter, or feature is malformed or unsupported.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Use the syntax shown in the language reference and the diagnostic.

```
var 123 = 1
```

## MINT0102 — Invalid token or top-level code

The lexer found invalid text, or executable code appeared outside a class method.

**Certainty:** probable. The text cannot be read as a declaration, but an error like this is often caused by something earlier in the file, and Mint cannot tell which.

**Possible causes** (Mint cannot tell which applies):

- an unterminated string or comment, or a character Luau does not accept, on this line
- a statement outside any func; only declarations and `local` statements are allowed at the top level
- a misspelled declaration keyword, or a missing or extra `end` above this line

```
print("outside")
```

## MINT0110 — Duplicate class name

Two visible files declare the same className or data-module name on overlapping sides.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Choose distinct names or non-overlapping sides.

```
className Enemy  -- repeated in two shared files
```

## MINT0111 — Name conflicts with a global

A declared project name collides with a reserved Luau or Roblox global.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Rename the class, enum, or struct.

```
className workspace
```

## MINT0120 — Unknown annotation

An annotation is not recognized by Mint or an enabled plugin.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Remove it or enable the plugin that owns it.

```
@unknown
```

## MINT0121 — Plugin annotation unavailable

The annotation is reserved for a plugin that is not enabled or implemented.

**Certainty:** definite. Decided by the project's files and settings alone (mint.config, the Rojo project file, the files on disk). There is nothing to guess.

**Fix:** Enable the appropriate supported plugin or remove the annotation.

```
@replicated
```

## MINT0201 — Unsupported inheritance depth or cycle

The inheritance chain is cyclic or exceeds the current supported depth.

**Certainty:** definite. The construct is recognised and is outside a documented limit of Mint. The limit is fixed, so the report is exact.

**Fix:** Use an acyclic hierarchy with at most one user-class parent.

```
A extends B, B extends A
```

## MINT0202 — Invalid parent

The parent is missing, invisible, or is a data module rather than a class.

**Certainty:** probable. The parent name did not resolve to a class on this side. Mint knows that the lookup failed, not which name was meant.

**Possible causes** (Mint cannot tell which applies):

- the parent name is misspelled
- the parent class is in a file that is missing or is not under the source directory
- the parent exists but is declared for another side
- the name belongs to an enum, struct or interface, which cannot be extended

```
extends MissingClass
```

## MINT0210 — Inherited member conflict

A field, method, or signal conflicts with an inherited member.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Rename the declaration or use override for a valid parent method.

```
var name: number  -- when parent already has name
```

## MINT0211 — Invalid override

An override has no matching overridable parent method.

**Certainty:** probable. The override did not match a parent method. Mint cannot tell whether the method name, the parent, or the `override` keyword is the mistake.

**Possible causes** (Mint cannot tell which applies):

- the method name is misspelled
- the parent class has no such method, so `override` does not belong here
- the parent method is static (or private) and this one is not

```
override func Missing() end
```

## MINT0212 — Private parent member

A child references a private member belonging to its parent.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Expose a public parent method instead.

```
super.privateMethod()
```

## MINT0301 — Luau parser gap

The body cannot be parsed by Mint’s pinned full-moon parser.

**Certainty:** probable. The body does not parse. Most of the time that is a syntax mistake, but Mint's Luau parser (full-moon 3.0.0) also rejects some newer Luau syntax, and the parser's message does not say which case this is.

**Possible causes** (Mint cannot tell which applies):

- a syntax mistake at or just before the marked position (the usual case)
- newer Luau syntax that Mint's parser does not support yet; such code works in a plain `.luau` module that the class requires

```
func F()
  local x =
end
```

## MINT0310 — Class member captured by a plain helper

A plain local function cannot implicitly capture a Mint instance member.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Use a private func or pass the needed value explicitly.

```
local function helper() return hp end
```

## MINT0311 — Binding shadows a class member

A local, parameter, import, or generated alias conflicts with a Mint member or binding.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Rename the conflicting local or member.

```
var hp := 1
func F(hp: number) end
```

## MINT0312 — Instance method used as a value

An instance method needs an explicit receiver when used as a callback.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Wrap the call in a closure.

```
signal:Connect(Damage)
```

## MINT0313 — Instance member in static context

Static functions and startup phase handlers have no instance.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Use a static member or move the access into an instance func.

```
static func F() return hp end
```

## MINT0314 — Invalid super call

The super expression has an unsupported form or no usable parent.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Call super.Method(...) with dot syntax.

```
super:Move()
```

## MINT0320 — Unknown name

A referenced name cannot be resolved to a local, member, import, service, or global.

**Certainty:** probable. The name is not declared anywhere Mint looked. Mint knows the lookup failed, not what was meant.

**Possible causes** (Mint cannot tell which applies):

- the name is misspelled
- the local, member or class has not been declared
- the class exists but is not visible from this side
- it is a Roblox global or service that Mint's data does not list

```
func F() print(unknownName) end
```

## MINT0330 — Unsupported is operand

An is operand is ambiguous, spans lines, or needs explicit parentheses.

**Certainty:** definite. The construct is recognised and is outside a documented limit of Mint. The limit is fixed, so the report is exact.

**Fix:** Place the complete operand on one line and parenthesize calls.

```
f(x) is Character
```

## MINT0331 — Narrowing skipped for assigned variable

A branch assigns to the tested local or parameter, so introducing a narrowed shadow could change program behavior.

**Certainty:** definite. The construct is recognised and is outside a documented limit of Mint. The limit is fixed, so the report is exact.

**Fix:** Use a separate local for the narrowed value or avoid assigning the tested variable in the branch.

**Lint:** `narrowing-skipped` (category `type`, default `warn`). Its level can be changed; see `docs/LINTS.md`.

```
if x is Enemy then x = nil end
```

## MINT0401 — Field type cannot be inferred

Mint cannot infer a field’s exported type from its initializer.

**Certainty:** definite. The construct is recognised and is outside a documented limit of Mint. The limit is fixed, so the report is exact.

**Fix:** Add an explicit type annotation.

```
var value := someComplexCall()
```

## MINT0410 — Field may be uninitialized

A typed field has no initializer visible to the compiler.

**Certainty:** possible. Mint looks for a default value or an assignment written directly in `_init`. A field assigned by a helper, by a parent class or later in the object's life is reported too.

**Possible causes** (Mint cannot tell which applies):

- the field is read before anything assigns it
- the field is assigned by a helper function or a parent class, which Mint does not follow
- the field is deliberately filled in later and its type should be optional

**Lint:** `uninitialized-field` (category `type`, default `warn`). Its level can be changed; see `docs/LINTS.md`.

```
var score: number
```

## MINT0420 — Yield in _init

A direct yielding call occurs in _init, which should finish promptly.

**Certainty:** probable. Mint recognises yielding calls by name. It does not follow calls into other functions, and a local with the same name as a yielding function would also match.

**Possible causes** (Mint cannot tell which applies):

- `_init` calls a yielding function such as `task.wait` or `:WaitForChild` directly
- a local or member merely shares its name with a yielding function

**Lint:** `yield-in-init` (category `lifecycle`, default `warn`). Its level can be changed; see `docs/LINTS.md`.

```
func _init() task.wait() end
```

## MINT0501 — Ready field used too early

An @ready field is read directly from _init before ready initialization.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Access it from _ready or later.

```
@ready var target := workspace.Part
func _init() print(target) end
```

## MINT0502 — Invalid @ready target

The @ready annotation is applied to something other than a suitable instance field.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Apply @ready to an initialized instance var.

```
@ready func Start() end
```

## MINT0601 — Project dependency cycle

Imports or inheritance create a dependency cycle.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Split shared state into a third System or module, or communicate by signal to break the cycle.

```
A imports B, B imports A
```

## MINT0602 — Invalid Rojo mapping

Generated paths cannot be mapped unambiguously into the DataModel.

**Certainty:** definite. Decided by the project's files and settings alone (mint.config, the Rojo project file, the files on disk). There is nothing to guess.

**Fix:** Map the output paths in the configured Rojo project. If the unmapped file is under a package folder (Packages, ServerPackages, DevPackages, ManualPackages), the help line prints the exact JSON snippet for that folder. `mint packages sync` offers to write the mapping for Packages and ManualPackages only; for the other folders the snippet is read-only help.

```
project = missing.project.json
```

## MINT0603 — Lazy registry Lune warning

Uncached requires in a lazy registry metamethod may yield in Lune.

**Certainty:** possible. Whether an uncached `require` inside a metamethod yields depends on the Lune version and on what the required module does. Mint does not run it.

**Possible causes** (Mint cannot tell which applies):

- a class is first required through the lazy registry while Lune does not allow yielding
- every class is already loaded before the registry is used, in which case nothing goes wrong

**Lint:** `lazy-registry-on-lune` (category `compat`, default `warn`). Its level can be changed; see `docs/LINTS.md`.

```
registry = lazy
```

## MINT0701 — Duplicate scheduled handler

A class has more than one handler for the same scheduled event.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Combine handlers or use distinct events.

```
on Heartbeat() end
on Heartbeat() end
```

## MINT0702 — Missing ordering target

A before/after target has no visible handler for that event and side.

**Certainty:** probable. The ordering target did not resolve to a class with a handler for this event on this side.

**Possible causes** (Mint cannot tell which applies):

- the class name after `before`/`after` is misspelled
- the target class has no handler for this event
- the target's handler runs on the other side

```
on Heartbeat() after Missing
```

## MINT0703 — Ordering cycle

Handler before/after constraints cannot be topologically sorted.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Remove a constraint to break the cycle.

```
A after B, B after A
```

## MINT0710 — Event used on the wrong side

The event is unavailable on the declared side.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Move the handler to the correct side.

```
@server
on RenderStepped(dt) end
```

## MINT0711 — Yield in a per-frame handler

A direct yield in a RunService handler may delay dispatch.

**Certainty:** probable. Mint recognises yielding calls by name. It does not follow calls into other functions, and a local with the same name as a yielding function would also match.

**Possible causes** (Mint cannot tell which applies):

- the handler calls a yielding function such as `task.wait` directly
- a local or member merely shares its name with a yielding function

**Lint:** `yield-in-frame-handler` (category `performance`, default `warn`). Its level can be changed; see `docs/LINTS.md`.

```
on Heartbeat(dt) task.wait() end
```

## MINT0712 — Signal conflicts with an event

A signal name is reserved for an exposed event.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Rename the signal.

```
signal Heartbeat()
```

## MINT0720 — Reactive multi-assignment

A reactive field is assigned as part of a multiple assignment.

**Certainty:** definite. The construct is recognised and is outside a documented limit of Mint. The limit is fixed, so the report is exact.

**Fix:** Split the assignment into individual statements.

```
health, x = 1, 2
```

## MINT0721 — Unsupported reactive field type

A reactive field is static or its type is not a supported scalar, vector, or enum.

**Certainty:** definite. The construct is recognised and is outside a documented limit of Mint. The limit is fixed, so the report is exact.

**Fix:** Use a supported instance field type.

```
reactive var items: {number} = {}
```

## MINT0722 — Dynamic reactive assignment

A dynamic self[key] write may bypass reactive notifications.

**Certainty:** definite. The construct is recognised and is outside a documented limit of Mint. The limit is fixed, so the report is exact.

**Fix:** Use a named field assignment.

```
self[key] = value
```

## MINT0730 — Dynamic tag API not enabled

AddTag or RemoveTag is used on a class without dynamic tags.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Add dynamic tags to the receiver class header.

```
func F() self:AddTag("Enemy") end
```

## MINT0731 — Undeclared strict tag

A statically checked tag is absent from the tags list while tagsStrict is enabled.

**Certainty:** probable. The tag is not in the `tags` list. Mint cannot tell a typing mistake from a tag that has not been listed yet.

**Possible causes** (Mint cannot tell which applies):

- the tag is misspelled here
- the tag is new and has not been added to `tags` in mint.config

```
tagsStrict = true; tags = Enemy  -- then use Flying
```

## MINT0810 — Non-exhaustive enum match

A match with no else omits members of its known enum.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Add the missing cases or an else arm.

```
match state
case State.Idle
end
```

## MINT0811 — Invalid match case

A case is malformed, misplaced, or names an unknown known-enum member.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Use valid qualified enum members and valid case/else ordering.

```
case Idle
```

## MINT0901 — Side-incompatible reference

A referenced class or service is not visible on this side.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Move the reference or change the dependency side.

```
-- reference a server class from a client class
```

## MINT0902 — Side-incompatible reference

A referenced class or service is not visible on this side.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Move the reference or change the dependency side.

```
-- reference a client class from a server class
```

## MINT0903 — Shared or cross-side dependency

A shared module or class references a side-specific dependency.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Make the dependency shared or use the correct side.

```
-- shared class references a server-only class
```

## MINT0904 — Conflicting side annotations

A file declares multiple or conflicting sides.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Choose one side annotation.

```
@server
@client
```

## MINT0905 — Missing side annotation

defaultSide is none and the class has no side annotation.

**Certainty:** definite. Decided by the project's files and settings alone (mint.config, the Rojo project file, the files on disk). There is nothing to guess.

**Fix:** Add @server or @client, or change defaultSide.

```
defaultSide = none  -- class has no side
```

## MINT1001 — Remote on a non-static function

`@remote` applies only to a `static func`. Instance methods cannot be remotes, because the receiving side has no instance to call them on.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Declare the function as `static func`, or remove `@remote`.

```
@remote
func Buy(player: Player)
end
```

## MINT1002 — Remote needs an explicit class side

A class with `@remote` members must carry `@server` or `@client` in its header, even when `defaultSide` would supply one. A shared class cannot own a remote because neither direction is defined.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Add `@server` or `@client` to the class header.

```
className Shop
@remote
static func Buy(player: Player)
end
```

## MINT1003 — Missing or misplaced `player: Player`

A client-to-server remote must declare `player: Player` as its first parameter. The engine supplies the real sender, so the generated client stub omits it and a client cannot spoof it.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Declare `player: Player` first in the handler.

```
@remote
static func Buy(itemId: string)
end
```

## MINT1004 — Unsupported remote parameter type

Only numbers, strings, booleans, Vector2/Vector3/CFrame/Color3, shared enums and structs, literals, optionals and arrays of those can cross the network. Instances, tables, functions and `any` cannot.

**Certainty:** definite. The construct is recognised and is outside a documented limit of Mint. The limit is fixed, so the report is exact.

**Fix:** Send a supported type; to send an object, send its id and look it up on the receiver.

```
@remote
static func Give(player: Player, part: Instance)
end
```

## MINT1005 — Enum or struct parameter is not shared

A remote parameter names an enum or struct that lives on a one-sided module, so the other side cannot see its values.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Move the enum or struct into a shared file.

```
@server
enum Rarity  -- see the local file below
...
```

## MINT1006 — Invalid `@remote(...)` argument

An argument to `@remote(...)` is unknown or ill-typed. Accepted arguments are `to`, `reliable`, `rate`, `window`, `timeout`, and one nested table per parameter for limits.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Use a supported argument; per-parameter limits are written `count = { min = 1, max = 99 }`.

```
@remote(to = everyone)
static func Show(text: string)
end
```

## MINT1007 — Duplicate remote name

A `@server` and a `@client` class share a `className` and both declare a remote with the same function name, so the transport name is ambiguous.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Rename one of the two remote functions.

```
@server className Shop: static func Buy
@client className Shop: static func Buy
```

## MINT1008 — Return type on a server-to-client remote

A server-to-client remote cannot return a value: the client cannot send a result back, and Mint never implements `InvokeClient`.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Remove the return type; client-to-server remotes are the ones that may return.

```
@remote(to = player)
static func Ask(text: string): number
end
```

## MINT1009 — `to` on a client-to-server remote

`to` selects the recipient of a server-to-client call. A client-to-server call always targets the server.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Remove `to`, or make the class `@client` if the direction is wrong.

```
@server
@remote(to = all)
static func Buy(player: Player)
end
```

## MINT1010 — Non-remote member used on an opposite-side class

A file references a class from the opposite side and uses a member that is not a remote. Only the remote functions of an opposite-side class are callable.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Call a remote, or move the shared value into a shared module.

```
local prices = Shop.Prices  -- Prices is not @remote
```

## MINT1011 — Opposite-side class used as a type

Only an opposite-side class's remote functions are available through its facade; the class type itself lives on the other side.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Use the class only for remote calls, or move the shared type into a shared module.

```
local s: Shop = nil
```

## MINT1013 — `player` declared on a server-to-client remote

A server-to-client handler runs with no sender to report: the recipient is chosen by the caller, not the engine.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Remove `player`; the server-side stub in the facade takes the target player.

```
@client
@remote
static func Show(player: Player, text: string)
end
```

## MINT1014 — Optional return type on a request remote

The generated stub already returns `T?`, where nil means timeout, validation failure or handler error. Declaring `T?` would produce `T??`.

**Certainty:** definite. The construct is recognised and is outside a documented limit of Mint. The limit is fixed, so the report is exact.

**Fix:** Declare `: T` and rely on the stub's optional result.

```
@remote
static func Get(player: Player, id: string): string?
end
```

## MINT1101 — Remote without parameter limits

A string or array parameter uses the configured default limit (`remoteMaxString`, `remoteMaxArray`). This is a warning: the default is applied, but an explicit limit documents intent.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Set an explicit limit: `ids = { maxCount = 16 }`.

**Lint:** `remote-default-limit` (category `network`, default `warn`). Its level can be changed; see `docs/LINTS.md`.

```
@remote
static func Send(player: Player, ids: {string})
end
```

## MINT1201 — `@replicated` on an unsupported member

`@replicated` marks an instance `var` field, or a class header for options. It cannot be used on a `private var`, a `static var`, or a function.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Move `@replicated` to a public instance `var`, or drop the annotation.

```
@replicated private var hp: number = 100
```

## MINT1202 — Replicated class is not `@server`

Replication flows from the server to clients, so a class with replicated fields must be an explicit `@server` class.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Mark the class `@server`, or remove `@replicated`.

```
@client
className EnemyView

@replicated var hp: number = 100
```

## MINT1203 — Unsupported replicated field type

A replicated field crosses the wire, so its type must be one the transport can send: number, string, boolean, Vector2/3, CFrame, Color3, a shared enum or struct, an optional, or an array of these. Fields without an explicit type cannot be replicated either, because the client needs the type to validate what it receives.

**Certainty:** definite. The construct is recognised and is outside a documented limit of Mint. The limit is fixed, so the report is exact.

**Fix:** Give the field a supported explicit type, or send an id and look the object up on the client instead.

```
@replicated var target: Enemy = nil
```

## MINT1204 — Too many replicated fields

A class may replicate at most 32 fields including inherited ones, because the wire format sends a 32-bit field mask.

**Certainty:** definite. The construct is recognised and is outside a documented limit of Mint. The limit is fixed, so the report is exact.

**Fix:** Group related fields into a struct, or split the class.

```
# a 33rd replicated field
@replicated var extra: number = 0
```

## MINT1205 — `@replicated` combined with `@ready`

`@ready var` is created by a server call that returns a value, so it has no value at construction time and cannot be part of the create message.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Use a plain `@replicated var`, or keep the `@ready` field unreplicated.

```
@replicated @ready var config: Config = load()
```

## MINT1206 — External write to a replicated field

Only the declaring class can write a replicated field reliably: an outside write is not instrumented, so the client would keep a stale value until the debug auditor notices.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Move the write into a method of the declaring class, and have callers invoke that method.

```
func Damage(enemy: Enemy)
    enemy.hp -= 10
```

## MINT1207 — Unsupported write form to a replicated field

The compiler instruments assignments, compound assignments, in-place member and index writes, and the mutating `table.*` calls. A multi-assignment that includes a replicated field has no unambiguous place for the dirty mark.

**Certainty:** definite. The construct is recognised and is outside a documented limit of Mint. The limit is fixed, so the report is exact.

**Fix:** Assign the field on its own line, or wrap the value in a single assignment.

```
hp, x = 1, 2
```

## MINT1208 — Misuse of `replicate(...)`

`replicate(field)` marks a replicated field dirty for the cases the compiler cannot see. It takes exactly one argument, which must be a replicated field of the enclosing class, and it must be used as a statement.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Write `replicate(loot)` with no other arguments, inside the class that declares `loot`.

```
replicate(1)
```

## MINT1209 — Client code writes a replica field

A replica is a read-only view of server state. Writing it on the client cannot change the server, and the next update would overwrite it anyway.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Send an intent to the server with `@remote`, and let the server write the field.

```
@client
func Paint(enemy: Enemy)
    enemy.hp = 0
```

## MINT1210 — Reserved or colliding replica name

The replica API uses `Id`, `Destroyed`, `Added`, `Removed`, `getAll`, `getById` and `onEach`, and every replicated field also gets a `<Field>Changed` signal. A field with one of those names, or one ending in `Changed`, would collide.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Rename the field.

```
@replicated var Id: number = 0
```

## MINT1211 — Bad `@replicated(...)` arguments

The class-level annotation accepts `rate = <hz>` (1 to 120) and `chunk = <objects per snapshot message>` (a whole number, at least 1).

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Write `@replicated(rate = 20)` or `@replicated(rate = 20, chunk = 50)`.

```
@replicated(rate = 0)
className Enemy
```

## MINT1212 — Reserved `__r` prefix in user code

The runtime keeps replication bookkeeping on server objects in fields whose names start with `__r`.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Rename the field so it does not start with `__r`.

```
@replicated var __rshadow: number = 0
```

## MINT1213 — Duplicate replication class key

A class's wire key is a 32-bit FNV-1a hash of its qualified name. Two replicated classes hashing to the same key would be indistinguishable on the wire.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Rename one of the classes.

```
# two class names hashing to the same 32-bit key
@replicated var hp: number = 100
```

## MINT1214 — Possible external write to a replicated field

Replication Warning: this assignment targets a field name that is replicated somewhere in the project, and the receiver's type could not be determined. It may be a harmless write to an unrelated object.

**Certainty:** possible. The receiver has no type Mint can read, and the field name is replicated in at least one class. Mint cannot tell whether this object is one of those.

**Possible causes** (Mint cannot tell which applies):

- the receiver is an instance of the replicated class, so this write is not sent to clients
- the receiver is an unrelated object that happens to have a field of the same name

**Lint:** `possible-external-replicated-write` (category `network`, default `warn`). Its level can be changed; see `docs/LINTS.md`.

```
func Touch(other)
    other.hp = 0
```

## MINT1215 — Class-level snapshot chunk is ignored

The per-class chunk option is stored in replication IR but is not enforced by the snapshot sender. The project-wide replicationSnapshotChunk applies instead.

**Certainty:** definite. The construct is recognised and is outside a documented limit of Mint. The limit is fixed, so the report is exact.

**Fix:** Remove the class-level chunk option and set replicationSnapshotChunk in mint.config.

**Lint:** `class-snapshot-chunk-ignored` (category `network`, default `warn`). Its level can be changed; see `docs/LINTS.md`.

```
@replicated(rate = 20, chunk = 5)
```

## MINT1216 — Replicated System field may be read before the System is ready

Nil-safety Warning: client code reads a field of a replicated System outside the forms Mint recognises as waiting for readiness. Until the System is ready on that client, the field is nil there: its initial value is not a literal or a member of a shared enum, so Mint cannot copy it into the client facade. The declared type does not allow nil, so luau-lsp reports nothing.

**Certainty:** possible. Mint knows from the declaration that the field is nil on a client before readiness. It does not follow calls, so it cannot tell whether this line runs before or after readiness.

**Possible causes** (Mint cannot tell which applies):

- this line can run before the System is ready on the client; the field is then nil, and the first use of the value fails or carries the nil on
- this line runs only after readiness, for example in a method called from an onReady callback; the field then has its value and nothing is wrong

**Lint:** `replicated-read-before-ready` (category `type`, default `warn`). Its level can be changed; see `docs/LINTS.md`.

```
-- server
@replicated var startedAt: number = os.time()

-- client
on Startup()
    print(ScoreBoard.startedAt + 1)
```

## MINT1301 — Component is a reserved base name

Component is reserved as the compile-time composition base and cannot be a project className.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Choose another className. Tagged instance binding continues to use @component and ComponentService.

```
className Component
```

## MINT1302 — Tagged binding on a Component mixin

The component annotation binds tagged Roblox instances and is distinct from a compile-time Component mixin.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Remove @component from the mixin and use it on a normal host class instead.

```
@component("Enemy")
extends Component
```

## MINT1303 — Replicated field in a Component mixin

Replicated fields use host-specific bit positions; a separately compiled component cannot instrument them safely.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Declare the replicated field on the host and mutate it through a requires func implemented by the host.

```
extends Component
@replicated var hp: number = 100
```

## MINT1304 — Invalid component use

A use target must name a visible Component mixin or a relative path to one.

**Certainty:** probable. The `use` target did not resolve to a Component mixin visible from this class.

**Possible causes** (Mint cannot tell which applies):

- the component name or path is misspelled
- the target is not declared with `extends Component`
- the component is declared for a side this class cannot see

```
use NotAComponent
```

## MINT1305 — Requirement outside a Component

Only Component mixins may declare requires var or requires func.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Move the requirement into a Component.

```
requires var owner: Instance
```

## MINT1306 — Component cycle or nesting limit

Components cannot form a use cycle or nest more than two levels.

**Certainty:** definite. The construct is recognised and is outside a documented limit of Mint. The limit is fixed, so the report is exact.

**Fix:** Break the cycle or flatten the use graph.

```
use A  -- A uses this component
```

## MINT1307 — Component member collision

Flattened public component members must not collide with host, parent, or sibling members.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Rename one of the conflicting members.

```
use Health  -- both Health and host declare hp
```

## MINT1308 — Unsatisfied Component requirement

A host must provide every component requirement with its declared signature.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Provide a public member with the required type and signature.

```
requires var owner: Instance
```

## MINT1309 — Component writes a host replicated field

Separately compiled component writes cannot mark a host-specific replication bit safely. Escaping `self` and accesses to required non-scalar replicated fields are also conservatively rejected because mutable aliases could write without instrumentation (D109).

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Use a requires func implemented by the host to update its replicated field.

```
requires var hp: number  -- do not write hp if the host replicates it
```

## MINT1312 — Component cannot be subclassed

A Component is composed with use, not inherited as a parent.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Use the component in a use header.

```
extends Health
```

## MINT1313 — Invalid interface reference

The implements header refers to a missing, invisible, duplicate, or non-interface declaration.

**Certainty:** probable. The `implements` entry did not resolve to exactly one visible interface.

**Possible causes** (Mint cannot tell which applies):

- the interface name is misspelled
- the interface is listed twice
- the name belongs to a class, enum or struct rather than an interface
- the interface is declared for a side this class cannot see

```
implements Damageable
```

## MINT1314 — Interface signature mismatch

A required interface method or signal is missing or its parameter or return types do not match.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Provide a public instance member with the required signature.

```
func Hit(amount: number): boolean
```

## MINT1315 — Invalid owned field or delegate

An owned field has an unsupported host, an unresolvable delegated class, a missing or non-public delegate, an inherited collision, or a signature type that is not visible.

**Certainty:** probable. An owned field or delegate could not be tied to a class and member. Several different mistakes produce this code; the message says which check failed, not which declaration is wrong.

**Possible causes** (Mint cannot tell which applies):

- the initializer is not a plain `Class.new(...)` of a visible class, so the owned type cannot be inferred
- the delegated member does not exist or is private in the owned class
- the delegated name collides with a member of this class or its parent
- a type in the delegated signature is not visible from this class
- the owned field is declared on a System or a Component rather than an ordinary class

```
has inventory := Inventory.new() delegates Add
```

## MINT1401 — System cannot be pooled

A System is a singleton, not a pool of class instances.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Remove pooled from the System header.

```
extends System
pooled 5
```

## MINT1402 — System cannot have instance tags

A System is a singleton and does not have instance tags.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Remove tags, dynamic tags or tracked tags from the System header.

```
extends System
tags Enemy
```

## MINT1403 — Non-server System shutdown handler

System shutdown is a server-only phase driven by BindToClose; shared Systems also run on the client.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Move the shutdown handler to a server System or remove it.

```
@client
extends System
on Shutdown()
end
```

## MINT1404 — System has no implicit self

A System is a singleton whose members are static, not instance members.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Use bare member names rather than self in a System.

```
extends System
func Tick()
    print(self.hp)
end
```

## MINT1405 — System cannot be subclassed

A System is a singleton, not an inheritable class.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Declare an independent System or share state through a separate System or signal.

```
extends ScoreSystem
```

## MINT1406 — System is a reserved base name

System is reserved as the singleton base and cannot be a project className.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Choose a different className.

```
className System
```

## MINT1407 — System initialization dependency

A System _init runs at module load and cannot reference another System.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Move cross-System work into _ready, which runs in dependency order.

```
func _init() OtherSystem.Start() end
```

## MINT1408 — System override

Systems have no inherited instance methods to override.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Remove override or use an ordinary class.

```
extends System
override func Run()
end
```

## MINT1409 — System instance operation

Systems are module-level singletons and do not have new or Destroy instance operations.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Use the System module directly, and rename any member that conflicts with an instance operation.

```
ScoreSystem.new()
```

## MINT1501 — Invalid binding view

A binding view has an invalid target, side, host, constructor, pool, or reserved member.

**Certainty:** definite. Mint checked a rule of the language against declarations it read completely. Whether the rule is broken does not depend on anything Mint cannot see.

**Fix:** Use @bind with one replicated class on an unpooled client Object; _init takes no parameters and target is reserved.

```
@client
@bind(Enemy)
className EnemyView
```

## MINT1601 — Invalid mapping file

mint-packages.json could not be read: invalid JSON, a duplicate alias, an unknown key, a value of the wrong type, or an alias that is not a valid identifier.

**Certainty:** definite. Decided by the project's files and settings alone (mint-packages.json). There is nothing to guess.

**Fix:** Correct mint-packages.json; the message names the problem and, where possible, the line.

```
{"Promise": "Packages/Promise.lua"}
```

## MINT1602 — Mapped path does not exist

The `$path` of an entry in mint-packages.json does not exist on disk.

**Certainty:** probable. The file names a path that is not there; Mint cannot see whether the package manager has installed it yet, or the path was edited.

**Possible causes** (Mint cannot tell which applies):

- the package manager has not installed it yet (for Wally, run `wally install`)
- the $path in mint-packages.json was edited, or the package was moved or renamed
- the entry names a realm folder the Rojo project does not map

```
{"Promise": {"$path": "Packages/Promise.lua", "source": "wally", "from": "Promise"}}
```

## MINT1603 — Package alias is a Roblox service name

An alias in mint-packages.json is also the name of a Roblox service, so a generated class could not tell the two apart.

**Certainty:** definite. Decided by the file the developer owns and the Roblox service data Mint embeds. There is nothing to guess.

**Fix:** Rename the alias in mint-packages.json to a name that is not a Roblox service.

```
{"Players": {"$path": "Packages/Players.lua", "source": "manual"}}
```

## MINT1604 — Package alias is a class name

An alias in mint-packages.json is also the class name of a .mint class, so a generated class could not tell the two apart.

**Certainty:** definite. Decided by the file the developer owns and the classes in the project. There is nothing to guess.

**Fix:** Rename the alias in mint-packages.json or the class, so the two do not share a name.

```
{"Score": {"$path": "Packages/Score.lua", "source": "manual"}}
```

## MINT1605 — Declared package is not in the mapping file

A `.mint` class declares a package (with `package`) that mint-packages.json does not define, and the build has no other source for the generated require.

**Certainty:** definite. Decided by the class declaration and the file the developer owns (mint-packages.json, the project's only package source). There is nothing to guess.

**Fix:** Add the alias to mint-packages.json, or run `mint packages sync` if it comes from Wally so Mint writes the entry.

```
package Zoneplus
```

## MINT1606 — Server-realm package used from client or shared code

mint-packages.json marks the package with realm 'server', so only server code may use it.

**Certainty:** definite. Decided by the realm key in the file the developer owns and the side this class declares. There is nothing to guess.

**Fix:** Use a shared package, or move this class to the server side.

```
package FastSpawn
```

## MINT1607 — wally.toml could not be read

wally.toml is not a manifest Mint's reader understands: a parse error, or a TOML construct outside its documented scope (the dependency tables, plus [package] name, version, registry and realm, and [place], which is accepted and ignored).

**Certainty:** definite. Decided by the file the developer owns. There is nothing to guess.

**Fix:** Fix the reported problem in wally.toml; the message names the line.

```
[server_stuff]
```

## MINT1608 — Manual package points inside a Wally-managed folder

A `manual` entry in mint-packages.json has a `$path` whose first component is `Packages/`, `ServerPackages/` or `DevPackages/` — the folders `wally install` deletes and recreates on every run, so the file the entry names may be lost. If the project has no wally.toml, the risk applies only if Wally is ever run there.

**Certainty:** possible. Decided by the file the developer owns and the verified Wally install behaviour (it removes and recreates those folders); Mint cannot see whether or when `wally install` runs.

**Possible causes** (Mint cannot tell which applies):

- `wally install` deletes and recreates the folder's contents when it runs, so the file the $path names may be lost
- the project never runs Wally (there is no wally.toml), so the package is fine as it is

**Lint:** `manual-package-in-wally-folder` (category `project`, default `warn`). Its level can be changed; see `docs/LINTS.md`.

```
{"Greeter": {"$path": "Packages/Greeter.lua", "source": "manual"}}
```

## MINT2001 — A frame handler raised an error

Run time, debug builds only. A handler that the Mint scheduler runs on an engine event (`on Heartbeat`, `on RenderStepped` and the other scheduled events) raised an error. Mint caught it: the other objects and handlers of that event still ran, and the handler runs again on the next event, so the report repeats for as long as the error does. The report gives the `.mint` line, the message of the Luau VM unchanged, the possible causes Mint can see in that method, and the traceback of the raise. A release build has no report: it prints one-line messages that start with `Mint scheduler:` and carry the VM's message.

**Stage:** run time. The runtime prints this code in the output of the running game, in a debug build. The compiler never reports it.

**Certainty:** probable. The error is real: the Luau VM raised it and Mint caught it. Mint does not know its cause. The report lists what the method contains that can produce nil or an unchecked value, and the cause may be none of them.

**Possible causes** (Mint cannot tell which applies):

- a value the code reads is nil at that moment: an optional field, a lookup that found nothing, a parameter the caller left out; the report lists the ones Mint can see in the method
- the handler ran on an object in a state the code does not expect, for example after another handler cleared a field
- the error was raised on purpose with `error` or `assert`; the message is then the author's own and the report says Mint has no hints for it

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

## MINT2002 — A start phase handler raised an error

Run time, debug builds only. An `on PreStartup`, `on Startup` or `on PostStartup` handler raised an error. Mint caught it: the other handlers of the phase still ran, the later phases ran, and startup completed. Whatever the handler would have done after the failing line did not happen. A release build has no report: it prints `Mint <phase> handler <name>: <message>`.

**Stage:** run time. The runtime prints this code in the output of the running game, in a debug build. The compiler never reports it.

**Certainty:** probable. The error is real: the Luau VM raised it and Mint caught it. Mint does not know its cause. The report lists what the method contains that can produce nil or an unchecked value, and the cause may be none of them.

**Possible causes** (Mint cannot tell which applies):

- a value the code reads is nil at that moment: an optional field, a lookup that found nothing, a parameter the caller left out; the report lists the ones Mint can see in the method
- the handler reads something that another class or System sets in a later phase, or in its own handler of the same phase
- the error was raised on purpose with `error` or `assert`; the message is then the author's own and the report says Mint has no hints for it

```
[MINT2002] Mint Startup handler Starter raised an error
  where: src/Starter.mint:5, in Starter.Count
  error: out/shared/Starter:5: attempt to get length of a nil value
  possible causes (Mint cannot tell which applies; check each):
    - parameter `items` of `Count` is declared `{number}?`
  traceback:
    out/shared/Starter:5 function Count
    out/shared/Starter:9 function __on_Startup_0
```

## MINT2003 — The startup of a System raised an error

Run time, debug builds only. The startup callback of a System raised an error. Mint caught it: the other Systems of the same dependency layer still ran, and the layers after it started, including Systems that depend on the one that failed. A release build has no report: it prints `Mint System startup <System>: <message>`.

**Stage:** run time. The runtime prints this code in the output of the running game, in a debug build. The compiler never reports it.

**Certainty:** probable. The error is real: the Luau VM raised it and Mint caught it. Mint does not know its cause. The report lists what the method contains that can produce nil or an unchecked value, and the cause may be none of them.

**Possible causes** (Mint cannot tell which applies):

- a value the code reads is nil at that moment: an optional field, a lookup that found nothing, a parameter the caller left out; the report lists the ones Mint can see in the method
- the System reads a field of another System it does not declare a dependency on, so that System has not started yet
- the error was raised on purpose with `error` or `assert`; the message is then the author's own and the report says Mint has no hints for it

```
[MINT2003] Mint System startup: Waves raised an error
  (then the same lines as in MINT2001: where, error, possible causes or `hints: none`, traceback)
```

## MINT2004 — The shutdown of a System raised an error

Run time, debug builds only. The shutdown callback of a System raised an error. Mint caught it: the other Systems of the layer still shut down, and the layers after it followed. A release build has no report: it prints `Mint System shutdown <System>: <message>`.

**Stage:** run time. The runtime prints this code in the output of the running game, in a debug build. The compiler never reports it.

**Certainty:** probable. The error is real: the Luau VM raised it and Mint caught it. Mint does not know its cause. The report lists what the method contains that can produce nil or an unchecked value, and the cause may be none of them.

**Possible causes** (Mint cannot tell which applies):

- a value the code reads is nil at that moment: an optional field, a lookup that found nothing, a parameter the caller left out; the report lists the ones Mint can see in the method
- the System uses something that is already gone when the server closes, for example an Instance the engine destroyed first
- the error was raised on purpose with `error` or `assert`; the message is then the author's own and the report says Mint has no hints for it

```
[MINT2004] Mint System shutdown: Waves raised an error
  (then the same lines as in MINT2001: where, error, possible causes or `hints: none`, traceback)
```

## MINT2005 — A remote handler raised an error

Run time, debug builds only. The handler of a `@remote` function raised an error, on the server or on a client. Mint caught it: the call ended there, a request returns nil to its caller, the error is counted in `Net.stats()`, and the next call runs the handler again. The arguments had already passed the generated validation, so their types are the declared ones. A release build prints nothing for a handler that raised (decision D067); the count in `Net.stats()` is the release signal.

**Stage:** run time. The runtime prints this code in the output of the running game, in a debug build. The compiler never reports it.

**Certainty:** probable. The error is real: the Luau VM raised it and Mint caught it. Mint does not know its cause. The report lists what the method contains that can produce nil or an unchecked value, and the cause may be none of them.

**Possible causes** (Mint cannot tell which applies):

- a value the code reads is nil at that moment: an optional field, a lookup that found nothing, a parameter the caller left out; the report lists the ones Mint can see in the method
- an argument is valid for its declared type and still not what the handler assumes, for example an id of an object that no longer exists
- the error was raised on purpose with `error` or `assert`; the message is then the author's own and the report says Mint has no hints for it

```
[MINT2005] [mint net] the handler of Shop.Buy raised an error
  (then the same lines as in MINT2001: where, error, possible causes or `hints: none`, traceback)
```

## MINT2006 — A bound view raised an error in its constructor or in Destroy

Run time, debug builds only. A view class bound to a replicated class with `@bind` raised an error while Mint created its view for a replica, or while Mint destroyed the view after the replica was removed. Mint caught it. After a failed constructor there is no view for that replica; after a failed Destroy the view is dropped anyway and whatever its Destroy had not yet cleaned up stays. Other replicas are not affected. A release build has no report: it prints `Mint binding constructor failed: <message>` or `Mint binding destroy failed: <message>`.

**Stage:** run time. The runtime prints this code in the output of the running game, in a debug build. The compiler never reports it.

**Certainty:** probable. The error is real: the Luau VM raised it and Mint caught it. Mint does not know its cause. The report lists what the method contains that can produce nil or an unchecked value, and the cause may be none of them.

**Possible causes** (Mint cannot tell which applies):

- a value the code reads is nil at that moment: an optional field, a lookup that found nothing, a parameter the caller left out; the report lists the ones Mint can see in the method
- the view reads a replicated field of its replica that has no value yet on this client
- the error was raised on purpose with `error` or `assert`; the message is then the author's own and the report says Mint has no hints for it

```
[MINT2006] Mint binding: the constructor of a EnemyView raised an error
  (then the same lines as in MINT2001: where, error, possible causes or `hints: none`, traceback)
```

## MINT2101 — Destroy called twice on a pooled object

Run time. `Destroy` was called on an object of a `pooled` class that was already destroyed. The second call does nothing. In a debug build the level of the lint decides: `allow` prints nothing, `warn` prints the message, `deny` and `forbid` raise it as an error where Mint detected it. The default is `warn`. A release build is silent and the second call does nothing.

**Stage:** run time. The runtime prints this code in the output of the running game, in a debug build. The compiler never reports it.

**Certainty:** probable. The condition is real: the runtime observed it. Why it happened is not known to Mint.

**Possible causes** (Mint cannot tell which applies):

- two owners both destroy the object, for example a System and the object's own timer
- a reference was kept after the first `Destroy`, and the pool may already have handed the object out again to someone else

**Lint:** `double-destroy-pooled` (category `memory`, default `warn`). Its level can be changed; see `docs/LINTS.md`. A runtime lint: the level applies in debug builds, at run time.

```
[MINT2101] double Destroy on pooled Bullet
```

## MINT2102 — Object used after Destroy

Run time. A field of an object was read or written after its `Destroy`, on a class that is not pooled. The message carries the traceback of where the object was created. With `allow` or `warn` a read gives the value the object had when it was destroyed and a write is kept on the dead object, as in a release build; `warn` reports each object once. In a debug build the level of the lint decides: `allow` prints nothing, `warn` prints the message, `deny` and `forbid` raise it as an error where Mint detected it. The default is `deny`. A release build has no check: the fields of a destroyed object stay readable and writable.

**Stage:** run time. The runtime prints this code in the output of the running game, in a debug build. The compiler never reports it.

**Certainty:** probable. The condition is real: the runtime observed it. Why it happened is not known to Mint.

**Possible causes** (Mint cannot tell which applies):

- a reference to the object is still held somewhere after its owner destroyed it, for example in a table or in a closure of a connection
- a callback that was already scheduled (a timer, a deferred signal) ran after the object was destroyed

**Lint:** `use-after-destroy` (category `memory`, default `deny`). Its level can be changed; see `docs/LINTS.md`. A runtime lint: the level applies in debug builds, at run time.

```
[MINT2102] use after Destroy
Mint instance created
<traceback of Enemy.new>
```

## MINT2103 — Reactive field written from its own Changed handler

Run time. While the `Changed` handler of a reactive field was running, the same field was written again. The value is stored; the nested `Changed` signal is not fired, so that the handler does not call itself without end. In a debug build the level of the lint decides: `allow` prints nothing, `warn` prints the message, `deny` and `forbid` raise it as an error at the write inside the handler; the handler stops there, and because a handler runs in the thread of its signal, the first writer goes on. The default is `warn`. A release build suppresses the nested signal silently.

**Stage:** run time. The runtime prints this code in the output of the running game, in a debug build. The compiler never reports it.

**Certainty:** probable. The condition is real: the runtime observed it. Why it happened is not known to Mint.

**Possible causes** (Mint cannot tell which applies):

- the handler clamps or corrects the value it was told about by assigning the field again
- the handler calls a method that writes the field as a side effect

**Lint:** `reentrant-changed` (category `lifecycle`, default `warn`). Its level can be changed; see `docs/LINTS.md`. A runtime lint: the level applies in debug builds, at run time.

```
[MINT2103] Mint: suppressed reentrant HpChanged
```

## MINT2104 — Replicated field changed without instrumentation

Run time. The server-side audit found that a `@replicated` field has a value that differs from the last one sent, and no instrumented write marked it as changed. Clients did not receive the change. The audit then adopts the value, so each class and field is reported once. In a debug build the level of the lint decides: `allow` prints nothing, `warn` prints the message, `deny` and `forbid` raise it as an error where Mint detected it. The default is `warn`. A release build does not run the audit.

**Stage:** run time. The runtime prints this code in the output of the running game, in a debug build. The compiler never reports it.

**Certainty:** probable. The condition is real: the runtime observed it. Why it happened is not known to Mint.

**Possible causes** (Mint cannot tell which applies):

- the field was written through an alias (`local e = enemy; e.hp = 0` in plain Luau that Mint does not compile) or with `rawset`
- a table held in the field was changed in place; Mint sees assignments to the field, not changes inside its value

**Lint:** `replication-desync` (category `network`, default `warn`). Its level can be changed; see `docs/LINTS.md`. A runtime lint: the level applies in debug builds, at run time.

```
[MINT2104] desync: Enemy.hp changed without instrumentation (write via alias or another class?)
```

## MINT2105 — Replicated System field read before the System is ready

Run time. On a client, a `@replicated` field of a System was read before the first snapshot of that System arrived. The read returns the declared literal default, or nil when the field has none. Reported once per field. This is the run-time twin of the compile-time lint `MINT1216`. In a debug build the level of the lint decides: `allow` prints nothing, `warn` prints the message, `deny` and `forbid` raise it as an error where Mint detected it. The default is `warn`. A release build does not check.

**Stage:** run time. The runtime prints this code in the output of the running game, in a debug build. The compiler never reports it.

**Certainty:** probable. The condition is real: the runtime observed it. Why it happened is not known to Mint.

**Possible causes** (Mint cannot tell which applies):

- the read is in `on Startup` or in other code that runs before the server's snapshot arrives
- the read is in a handler that can fire before readiness, for example an input handler

**Lint:** `early-replicated-read` (category `network`, default `warn`). Its level can be changed; see `docs/LINTS.md`. A runtime lint: the level applies in debug builds, at run time.

```
[MINT2105] Mint: reading replicated singleton ScoreBoard.startedAt before onReady
```

## MINT2106 — Client wrote a replicated field

Run time. Client code assigned a field of a replica, or a `@replicated` field of a System facade. Replicated state is owned by the server: the assignment does not reach it, and the next update from the server overwrites it. With `allow` or `warn` the assignment changes the local copy, as in a release build. In a debug build the level of the lint decides: `allow` prints nothing, `warn` prints the message, `deny` and `forbid` raise it as an error where Mint detected it. The default is `deny`. A release build has no check: the assignment changes the local copy until the server's next update.

**Stage:** run time. The runtime prints this code in the output of the running game, in a debug build. The compiler never reports it.

**Certainty:** probable. The condition is real: the runtime observed it. Why it happened is not known to Mint.

**Possible causes** (Mint cannot tell which applies):

- the code was meant to run on the server and runs on the client
- the field holds view state that belongs in the client's own class, not in the replicated one

**Lint:** `replica-write` (category `network`, default `deny`). Its level can be changed; see `docs/LINTS.md`. A runtime lint: the level applies in debug builds, at run time.

```
[MINT2106] replica fields are read-only (server authoritative): cannot assign hp on Enemy #12
```

## MINT2107 — Unknown replication class on the client

Run time. A client received the creation of a replicated object whose class key it does not know, and skipped the object. Reported once per class key, with the classes the client does know. In a debug build the level of the lint decides: `allow` prints nothing, `warn` prints the message, `deny` and `forbid` raise it as an error where Mint detected it. The default is `warn`. A release build skips the object silently.

**Stage:** run time. The runtime prints this code in the output of the running game, in a debug build. The compiler never reports it.

**Certainty:** probable. The condition is real: the runtime observed it. Why it happened is not known to Mint.

**Possible causes** (Mint cannot tell which applies):

- the client's modules are from an older build than the server's
- the replicated class is not required on the client, so its facade never registered

**Lint:** `unknown-replication-class` (category `network`, default `warn`). Its level can be changed; see `docs/LINTS.md`. A runtime lint: the level applies in debug builds, at run time.

```
[MINT2107] Mint: unknown replication class key 7; skipping it. Known classes: Enemy(3), Bullet(4)
```

## MINT2108 — Unknown replication operation

Run time. A replication batch contained an operation code that this build does not know. The length of an unknown operation cannot be known, so the rest of the batch is dropped. In a debug build the level of the lint decides: `allow` prints nothing, `warn` prints the message, `deny` and `forbid` raise it as an error where Mint detected it. The default is `warn`. A release build drops the rest of the batch silently.

**Stage:** run time. The runtime prints this code in the output of the running game, in a debug build. The compiler never reports it.

**Certainty:** probable. The condition is real: the runtime observed it. Why it happened is not known to Mint.

**Possible causes** (Mint cannot tell which applies):

- the client and the server run different builds of the replication runtime
- the batch was not produced by Mint's replication, for example another script fired the same RemoteEvent

**Lint:** `unknown-replication-op` (category `network`, default `warn`). Its level can be changed; see `docs/LINTS.md`. A runtime lint: the level applies in debug builds, at run time.

```
[MINT2108] Mint: unknown replication op 42
```

## MINT2109 — Start phase still running

Run time. A start phase (`PreStartup`, `Startup`, `PostStartup`) has been running for longer than `startupWarnSeconds`. The message names the handlers that have not returned. Startup keeps waiting; the next phase starts only when they return. Reported once per phase. In a debug build the level of the lint decides: `allow` prints nothing, `warn` prints the message, `deny` and `forbid` raise it as an error where Mint detected it. The default is `warn`. A release build prints the same message; the level applies to debug builds only.

**Stage:** run time. The runtime prints this code in the output of the running game, in a debug build. The compiler never reports it.

**Certainty:** probable. The condition is real: the runtime observed it. Why it happened is not known to Mint.

**Possible causes** (Mint cannot tell which applies):

- a handler waits for something that never arrives, for example `WaitForChild` without a timeout on an Instance that does not exist
- a handler does long work on purpose (loading data); the phase is then slow, not stuck

**Lint:** `slow-startup-phase` (category `lifecycle`, default `warn`). Its level can be changed; see `docs/LINTS.md`. A runtime lint: the level applies in debug builds, at run time.

```
[MINT2109] Mint startup phase Startup is still running after 10.00s (waiting on: DataSystem, Waves)
```

## MINT2110 — System startup still running

Run time. The Systems of one dependency layer have been starting for longer than `startupWarnSeconds`. The message names the ones that have not returned; the Systems that depend on them wait. Reported once per layer. In a debug build the level of the lint decides: `allow` prints nothing, `warn` prints the message, `deny` and `forbid` raise it as an error where Mint detected it. The default is `warn`. A release build prints the same message; the level applies to debug builds only.

**Stage:** run time. The runtime prints this code in the output of the running game, in a debug build. The compiler never reports it.

**Certainty:** probable. The condition is real: the runtime observed it. Why it happened is not known to Mint.

**Possible causes** (Mint cannot tell which applies):

- a System's startup waits for something that never arrives
- a System's startup does long work on purpose

**Lint:** `slow-system-startup` (category `lifecycle`, default `warn`). Its level can be changed; see `docs/LINTS.md`. A runtime lint: the level applies in debug builds, at run time.

```
[MINT2110] Mint System startup still running: DataSystem
```

## MINT2111 — System shutdown timed out

Run time. The shutdown of the Systems did not finish within the time limit (25 seconds unless the bootstrap passes another one). Mint stops waiting: the Systems named in the message were still shutting down, and the layers after them did not start to shut down. In a debug build the level of the lint decides: `allow` prints nothing, `warn` prints the message, `deny` and `forbid` raise it as an error where Mint detected it. The default is `warn`. A release build prints the same message; the level applies to debug builds only.

**Stage:** run time. The runtime prints this code in the output of the running game, in a debug build. The compiler never reports it.

**Certainty:** probable. The condition is real: the runtime observed it. Why it happened is not known to Mint.

**Possible causes** (Mint cannot tell which applies):

- a System's shutdown yields for longer than the engine allows a closing server, for example a data store call that retries
- a System's shutdown waits for something that is already gone

**Lint:** `system-shutdown-timeout` (category `lifecycle`, default `warn`). Its level can be changed; see `docs/LINTS.md`. A runtime lint: the level applies in debug builds, at run time.

```
[MINT2111] Mint System shutdown timed out waiting for: DataSystem
```

## MINT2112 — Bootstrap folder did not appear

Run time. `Mint.waitForRoot` waited for a folder of generated modules and it did not appear within the time limit. Requires through that folder fail afterwards. (The generated client bootstrap prints two messages of its own about `ReplicatedStorage` before any module can be loaded; those have no level.) In a debug build the level of the lint decides: `allow` prints nothing, `warn` prints the message, `deny` and `forbid` raise it as an error where Mint detected it. The default is `warn`. A release build prints the same message; the level applies to debug builds only.

**Stage:** run time. The runtime prints this code in the output of the running game, in a debug build. The compiler never reports it.

**Certainty:** probable. The condition is real: the runtime observed it. Why it happened is not known to Mint.

**Possible causes** (Mint cannot tell which applies):

- the Rojo project file does not map the output folder to the place the bootstrap expects
- the place was published or synced without the generated folder

**Lint:** `bootstrap-root-missing` (category `project`, default `warn`). Its level can be changed; see `docs/LINTS.md`. A runtime lint: the level applies in debug builds, at run time.

```
[MINT2112] Mint bootstrap: SharedContent did not appear within 5s; requires through it will fail
```

## MINT2113 — Remote call rejected

Run time. A call of a `@remote` was rejected before it reached the handler: the caller is over the rate limit, or the arguments fail the generated validation. Listeners of `Net.Violation` run in every build and at every level. The message is throttled per player and remote. In a debug build the level of the lint decides: `allow` prints nothing, `warn` prints the message, `deny` and `forbid` raise it as an error where Mint detected it. The default is `warn`. A release build prints nothing; `Net.Violation` still fires.

**Stage:** run time. The runtime prints this code in the output of the running game, in a debug build. The compiler never reports it.

**Certainty:** probable. The condition is real: the runtime observed it. Why it happened is not known to Mint.

**Possible causes** (Mint cannot tell which applies):

- a client sends more calls than the remote's `rate` allows, for example one per frame
- the client and the server were built from different sources, so the argument shapes differ
- a modified client sends arguments the game's own code never would

**Lint:** `remote-violation` (category `network`, default `warn`). Its level can be changed; see `docs/LINTS.md`. A runtime lint: the level applies in debug builds, at run time.

```
[MINT2113] [mint net] Shop.Buy from Player1: rate limit
```

## MINT2114 — Remote never arrived on the client

Run time. A client class has a handler for a server-to-client `@remote`, and the RemoteEvent did not appear within the remote's timeout. The handler is not connected, so messages of that remote are lost on this client. In a debug build the level of the lint decides: `allow` prints nothing, `warn` prints the message, `deny` and `forbid` raise it as an error where Mint detected it. The default is `warn`. A release build does not connect the handler and prints nothing.

**Stage:** run time. The runtime prints this code in the output of the running game, in a debug build. The compiler never reports it.

**Certainty:** probable. The condition is real: the runtime observed it. Why it happened is not known to Mint.

**Possible causes** (Mint cannot tell which applies):

- the server never created the remote, because the class that declares it is not loaded on the server
- the server created it later than the client's timeout

**Lint:** `remote-never-arrived` (category `network`, default `warn`). Its level can be changed; see `docs/LINTS.md`. A runtime lint: the level applies in debug builds, at run time.

```
[MINT2114] [mint net] Hud.Show never arrived; handler not connected
```

## MINT9001 — Runtime or vendor unavailable

A required runtime module or owner-supplied vendor library is missing.

**Certainty:** definite. Decided by the project's files and settings alone (mint.config, the Rojo project file, the files on disk). There is nothing to guess.

**Fix:** Restore the required vendor source and license, or fix the runtime manifest.

```
-- missing Trove when a class needs maid
```

## Location fixtures

The `round3_diagnostic_matrix` test runs real diagnostic fixtures and checks
their code, line and column against expected values. It fails if any catalog
entry is not exercised; see that test for the fixtures.

115 catalog codes are subject to this check. The 20 run-time codes are tested in Lune instead (`tests/runtime/entry_points.test.luau`, `tests/runtime/net.test.luau`, `tests/fixtures/r9-entry`).
