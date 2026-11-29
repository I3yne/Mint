# How Mint compiles

Mint is a source-to-source compiler: it reads `.mint` files and writes Luau files. It does not interpret anything at run time, and it is not a type checker. This page describes what it writes and the one rule that shapes the output.

## The rule: your lines do not move

Every line of code you write is on the same line number in the generated file.

```mint check id=lamp
--!strict
className Lamp

var Lit: boolean = false
signal Switched(lit: boolean)

func Toggle()
    Lit = not Lit
    Switched:Fire(Lit)
end
```

```luau generated=lamp
--!strict
local __mint_Object = require(script.Parent.Mint.Object); local __mint_Signal = require(script.Parent.Mint.Signal); local Lamp = {} :: any; Lamp.__index = Lamp; Lamp.__mint = true; Lamp.Destroy = __mint_Object.Destroy; Lamp.HasTag = __mint_Object.HasTag;




function Lamp.Toggle(self: LampInternal)
    self.Lit = not self.Lit
    self.Switched:Fire(self.Lit)
end
-- [mint] generated
export type Lamp = { Lit: boolean, Destroy: (self: Lamp) -> (), HasTag: (self: Lamp, tag: string) -> boolean, Switched: __mint_Signal.Signal<boolean>, Toggle: (self: Lamp) -> () }
type LampInternal = Lamp & {  }
function Lamp.new(): Lamp
    local self = (setmetatable({ Lit = false, Switched = __mint_Signal.new() } :: any, Lamp) :: any) :: LampInternal
    (self :: any).__signals = { self.Switched :: any }
    return self
end
function Lamp.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Lamp or (type(mt) == "table" and mt.__parent == Lamp)
end
function Lamp.cast(obj: any): Lamp?
    if Lamp.is(obj) then return obj :: Lamp end
    return nil
end
type LampClass = { new: () -> Lamp, is: (obj: any) -> boolean, cast: (obj: any) -> Lamp?, Destroy: (self: Lamp) -> (), HasTag: (self: Lamp, tag: string) -> boolean, Toggle: (self: Lamp) -> () }
return Lamp :: LampClass
```

`func Toggle()` is on line 7 of the source and `function Lamp.Toggle(` is on line 7 of the output. Its body is on lines 8 and 9 in both.

To keep that true, the compiler does three things:

1. **It edits, it does not reprint.** Your function bodies are not reformatted. The compiler inserts `self.` in front of member names, turns `func` into `function Lamp.`, and leaves everything else as you typed it, comments and spacing included.
2. **What must come before your code goes on lines you already used.** The `require` lines and the class table are written on the line of the `className` header. Declarations that produce no code in place (`var`, `signal`) become empty lines.
3. **Everything else goes after your last line.** The exported type, the constructor `Lamp.new`, `Lamp.is` and `Lamp.cast` follow the marker `-- [mint] generated`.

The consequence is the reason for the rule: when Roblox prints a traceback, `Lamp:8` is line 8 of `Lamp.mint`. You can read an error from Studio without a tool.

For positions the rule cannot keep exactly (a column that moved because `self.` was inserted, or a line in the generated part), the build stores a source map, and `mint map` translates a position:

```sh
mint map out/shared/Lamp.luau:8
```

`mint check` uses the same maps to report luau-lsp's findings at the `.mint` line and column.

## What the pipeline does

1. Reads `mint.config` and finds the source files.
2. Parses the header and the member declarations of each file, and builds an index of all classes with their sides, parents and dependencies.
3. Parses each function body as Luau (with the full-moon parser), resolves the names in it, and collects the edits: `self.` insertions, `is` tests, `match` blocks, instrumented writes.
4. Applies the edits to the original text and adds the generated parts.
5. Writes one Luau file per class into `out/shared`, `out/server` or `out/client`, a registry module per side, and, unless switched off, the bootstrap scripts. It copies the runtime modules the project actually uses into `out/shared/Mint`.
6. Stores schemas, source maps and a manifest in the cache directory (`.mint/`), outside `out/`.

A build reports every independent error in one run and writes nothing if there is any. See [Debugging](../guide/debugging).

## Debug and release

`mode` in `mint.config`, or `--mode` on the command line, chooses between two outputs of the same source.

```luau generated=lamp mode=debug
--!strict
local __mint_Object = require(script.Parent.Mint.Object); local __mint_Signal = require(script.Parent.Mint.Signal); local Lamp = {} :: any; Lamp.__index = Lamp; Lamp.__mint = true; Lamp.Destroy = __mint_Object.Destroy; Lamp.HasTag = __mint_Object.HasTag;




function Lamp.Toggle(self: LampInternal)
    self.Lit = not self.Lit
    self.Switched:Fire(self.Lit)
end
-- [mint] generated
export type Lamp = { Lit: boolean, Destroy: (self: Lamp) -> (), HasTag: (self: Lamp, tag: string) -> boolean, Switched: __mint_Signal.Signal<boolean>, Toggle: (self: Lamp) -> () }
type LampInternal = Lamp & {  }
-- [mint:debug]
Lamp.__debug = true
function Lamp.new(): Lamp
    local self = (setmetatable({ Lit = false, Switched = __mint_Signal.new() } :: any, Lamp) :: any) :: LampInternal
    (self :: any).__signals = { self.Switched :: any }
    -- [mint:debug]
    (self :: any).__creationTrace = debug.traceback("Mint instance created", 2)
    return self
end
function Lamp.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Lamp or (type(mt) == "table" and mt.__parent == Lamp)
end
function Lamp.cast(obj: any): Lamp?
    if Lamp.is(obj) then return obj :: Lamp end
    return nil
end
type LampClass = { new: () -> Lamp, is: (obj: any) -> boolean, cast: (obj: any) -> Lamp?, Destroy: (self: Lamp) -> (), HasTag: (self: Lamp, tag: string) -> boolean, Toggle: (self: Lamp) -> () }
-- [mint:explain]
do local g: any = _G; if type(g) == "table" then local facts = g.__mintFacts or {}; g.__mintFacts = facts; facts[debug.info(1, "s")] = {class="Lamp",file="src/Lamp.mint",side="shared",lines=10,parent=nil,fields={Lit=""},methods={{"Toggle","7","10"}}} end end
return Lamp :: LampClass
```

A debug build adds checks and information: where each object was created (for the leak report), facts about each method for the [runtime error reports](../guide/debugging), protection of replicas against writes, and the levels of the runtime lints. A release build contains none of that. The line rule holds in both.

Both outputs above were written by the compiler when this page was built.

## Types

Mint does not check types. It writes Luau type annotations from your declarations: an exported type per class with its public fields, methods and signals, and a second, internal type that also has the private members. `mint check` then runs luau-lsp on the output.

This has a consequence worth knowing: the types that are checked are those of the code that runs. There is no second type system that could disagree with Luau's.

## What is not preserved

- The generated part after your code has no source line. An error there is reported at the class header.
- A `.luau` file in the source directory is copied, not compiled.
- Columns can shift on a line where the compiler inserted text. Tracebacks have no columns, so this matters only to tools, and they use the source map.
