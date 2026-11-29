# Coming from Luau

Mint is Luau with a class system in front. Everything inside a function is Luau: the same syntax, the same types, the same Roblox API. What changes is everything *around* the functions.

## The same class, twice

In Luau:

```luau hand
--!strict
local Counter = {}
Counter.__index = Counter

export type Counter = typeof(setmetatable({} :: { Count: number, Step: number }, Counter))

function Counter.new(step: number): Counter
    local self = setmetatable({ Count = 0, Step = 1 }, Counter)
    self.Step = step
    return self
end

function Counter.Increment(self: Counter)
    self.Count += self.Step
end

function Counter.Destroy(self: Counter)
end

return Counter
```

In Mint:

```mint check id=counter
--!strict
className Counter

var Count: number = 0
var Step: number = 1

func _init(step: number)
    Step = step
end

func Increment()
    Count += Step
end
```

And what Mint makes of it, which is close to what you would have written:

```luau generated=counter
--!strict
local __mint_Object = require(script.Parent.Mint.Object); local Counter = {} :: any; Counter.__index = Counter; Counter.__mint = true; Counter.Destroy = __mint_Object.Destroy; Counter.HasTag = __mint_Object.HasTag;




function Counter._init(self: CounterInternal, step: number)
    self.Step = step
end

function Counter.Increment(self: CounterInternal)
    self.Count += self.Step
end
-- [mint] generated
export type Counter = { Count: number, Step: number, Destroy: (self: Counter) -> (), HasTag: (self: Counter, tag: string) -> boolean, _init: (self: Counter, step: number) -> (), Increment: (self: Counter) -> () }
type CounterInternal = Counter & {  }
function Counter.new(step: number): Counter
    local self = (setmetatable({ Count = 0, Step = 1 } :: any, Counter) :: any) :: CounterInternal
    self:_init(step)
    return self
end
function Counter.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Counter or (type(mt) == "table" and mt.__parent == Counter)
end
function Counter.cast(obj: any): Counter?
    if Counter.is(obj) then return obj :: Counter end
    return nil
end
type CounterClass = { new: (step: number) -> Counter, is: (obj: any) -> boolean, cast: (obj: any) -> Counter?, Destroy: (self: Counter) -> (), HasTag: (self: Counter, tag: string) -> boolean, _init: (self: Counter, step: number) -> (), Increment: (self: Counter) -> () }
return Counter :: CounterClass
```

## What is different

| In Luau you write | In Mint |
|---|---|
| `local X = require(path.to.X)` | nothing; use `X` |
| `local Players = game:GetService("Players")` | `service Players` in the header |
| `self.Count` | `Count` (or `self.Count`; both work) |
| `self:Increment()` | `Increment()` |
| `function Class.new(...)` and `setmetatable` | `func _init(...)` |
| `function Class:Method()` | `func Method()` |
| `function Class.Static()` | `static func Static()` |
| `setmetatable(Child, { __index = Parent })` | `extends Parent` |
| `Parent.Method(self, ...)` | `super.Method(...)` |
| a connection stored and later disconnected | `on Event(...)`, disconnected for you |
| `RunService.Heartbeat:Connect(...)` per object | `on Heartbeat(dt)`, one connection per class |
| a module with state, required in the right order | `extends System` |
| `export type` kept in step with the fields | generated |
| `return Class` | nothing |

## What is the same

- Statements, expressions, operators, string interpolation, `if` expressions, generics in function signatures, `type` aliases at the top of a file.
- Type annotations. Mint does not check them; luau-lsp does, on the generated code, and the errors appear at your lines.
- The Roblox API, `task`, `math`, `table`, and every other global.
- `local function` at the top of a file: an ordinary helper outside the class. It cannot see the object.
- `.luau` files in `src/` are copied to `out/` unchanged, so existing modules can stay as they are.

## What surprises Luau programmers

- **A bare name can be a member.** `Count` in a method is `self.Count`. For that reason a local or parameter must not have the name of a member; the compiler refuses it instead of guessing.
- **One class per file, and the header order matters.** Annotations, `extends`, `className`, then the other header lines, then members.
- **Top-level statements are not allowed.** Code that runs at load belongs in `_init`, `_ready` or an `on Startup()` handler.
- **A method is not a value.** Pass `function() Method() end`, not `Method`.
- **Class names are global to the project.** Two classes with the same name are an error, and so is a class named like a Roblox global.
- **`require` still works** for plain Luau modules that Mint does not know: `local Lib = require(path)` at the top of the file.

## Using Mint classes from Luau, and the reverse

A generated module is an ordinary ModuleScript:

```luau hand
local Counter = require(game.ReplicatedStorage.MintShared.Counter)
local counter = Counter.new(2)
counter:Increment()
```

Two cautions: a write from plain Luau to a `reactive` or `@replicated` field is not seen by Mint, so no signal fires and nothing is sent; and an error in code Mint did not start is reported by the engine, not by Mint's debug reports.

## Moving a project over

One class at a time works. Keep the `.luau` modules in `src/`, convert a module to a `.mint` file when you touch it, and replace its `require` at the call sites with the bare name once the caller is a `.mint` file too. `mint check` after each step.

## Verified

The claim "what you would have written" is checked, not asserted: the generated block above is the compiler's output, refreshed by the gate. Benchmarks of the generated constructor against hand-written ones are in [Performance notes](../concepts/performance).
