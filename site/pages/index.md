---
layout: home
title: Mint
titleTemplate: Luau with classes, compiled to readable Luau
hero:
  name: Mint
  text: Luau with classes, compiled to Luau you can read
  tagline: A source-to-source compiler for Roblox. You write .mint files; Mint writes the Luau you would have written by hand.
  actions:
    - theme: brand
      text: Get started
      link: ./start/
    - theme: alt
      text: Guides
      link: ./guide/
    - theme: alt
      text: What is verified
      link: ./project/
features:
  - title: Classes, not boilerplate
    details: Fields, methods, signals, lifecycle hooks and frame handlers are declarations. The metatable, the constructor, the type and the cleanup are generated.
  - title: Output you can read and debug
    details: Every source line keeps its line number in the generated Luau, so a traceback in Studio points at the line you wrote.
  - title: Not a type checker
    details: Mint emits Luau and lets luau-lsp check it. Your types are checked on the code that actually runs.
  - title: Honest about what is tested
    details: Every code block on this site is compiled by the project's gate. What has been seen in Roblox Studio and what has not is listed, feature by feature.
---

## What Mint is

- Mint is a compiler. Its input is `.mint` files: Luau plus class declarations, lifecycle hooks, signals, frame handlers, tags, pooling, typed remotes and replicated fields.
- Its output is plain Luau modules and a small runtime, synced into Roblox Studio with Rojo.
- A `.mint` file declares one class. Inside a method you write ordinary Luau.
- `mint check` builds and then runs luau-lsp on the result; errors are mapped back to the `.mint` line.
- It is a personal project, published as-is under the MIT License. No support or stability is promised.

## One class, and what it compiles to

::: code-group

```mint check id=door [Door.mint]
--!strict
@server
className Door

var Open: boolean = false
var Uses: number = 0
signal Toggled(open: boolean)

func Toggle()
    Open = not Open
    Uses += 1
    Toggled:Fire(Open)
end
```

```luau generated=door [Door.luau (generated, release mode)]
--!strict
local __mint_Object = require(game:GetService("ReplicatedStorage").MintShared.Mint.Object); local __mint_Signal = require(game:GetService("ReplicatedStorage").MintShared.Mint.Signal); local Door = {} :: any; Door.__index = Door; Door.__mint = true; Door.Destroy = __mint_Object.Destroy; Door.HasTag = __mint_Object.HasTag;






function Door.Toggle(self: DoorInternal)
    self.Open = not self.Open
    self.Uses += 1
    self.Toggled:Fire(self.Open)
end
-- [mint] generated
export type Door = { Open: boolean, Uses: number, Destroy: (self: Door) -> (), HasTag: (self: Door, tag: string) -> boolean, Toggled: __mint_Signal.Signal<boolean>, Toggle: (self: Door) -> () }
type DoorInternal = Door & {  }
function Door.new(): Door
    local self = (setmetatable({ Open = false, Uses = 0, Toggled = __mint_Signal.new() } :: any, Door) :: any) :: DoorInternal
    (self :: any).__signals = { self.Toggled :: any }
    return self
end
function Door.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Door or (type(mt) == "table" and mt.__parent == Door)
end
function Door.cast(obj: any): Door?
    if Door.is(obj) then return obj :: Door end
    return nil
end
type DoorClass = { new: () -> Door, is: (obj: any) -> boolean, cast: (obj: any) -> Door?, Destroy: (self: Door) -> (), HasTag: (self: Door, tag: string) -> boolean, Toggle: (self: Door) -> () }
return Door :: DoorClass
```

:::

The left tab is the whole source file. The right tab is what `mint build --mode release` wrote for it, unedited. The method is on lines 9 to 13 in both files. The field and signal declarations (lines 5 to 7) became empty lines and come back in the constructor `Door.new`, below your code. Line 2 is long on purpose: everything Mint has to put above your code goes on that one line, so no line of yours moves.

## Status

Mint 0.1.0. The compiler, the runtime modules and the editor support are covered by the tests of the repository's gate. Parts of the runtime behaviour have been run in Roblox Studio by the project's owner and parts have not; the [project pages](./project/) say which.
