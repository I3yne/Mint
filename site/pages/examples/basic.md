# basic

The smallest project with all three sides: one shared class, one server class that owns an object of it, one client class that tests for it.

```text
examples/basic/src/
  common/Score.mint           shared
  server/ScoreManager.mint    @server
  client/ScoreDisplay.mint    @client
```

The directory names are only for the reader. The side comes from the annotation.

## The shared class

```mint file=examples/basic/src/common/Score.mint
--!strict
className Score
var points := 0

func Add(amount: number)
    points += amount
end

func Get(): number
    return points
end
```

`var points := 0` infers `number`. Nothing says where `Score` runs, so it is shared: the server and each client get their own copy of the module, and each side's objects are its own.

## The server class

```mint file=examples/basic/src/server/ScoreManager.mint
--!strict
@server
className ScoreManager
var score := Score.new()

func Award(amount: number): number
    score:Add(amount)
    return score:Get()
end
```

`Score` is used by name; there is no import. `var score := Score.new()` creates one `Score` for every `ScoreManager`.

## The client class

```mint file=examples/basic/src/client/ScoreDisplay.mint
--!strict
@client
className ScoreDisplay

func IsScore(value: any): boolean
    return value is Score
end
```

`value is Score` is a [type test](../reference/language#type-tests).

## What the build writes

The shared class:

```luau generated-file=examples/basic:shared/common/Score.luau
--!strict
local __mint_Object = require(script.Parent.Parent.Mint.Object); local Score = {} :: any; Score.__index = Score; Score.__mint = true; Score.Destroy = __mint_Object.Destroy; Score.HasTag = __mint_Object.HasTag;


function Score.Add(self: ScoreInternal, amount: number)
    self.points += amount
end

function Score.Get(self: ScoreInternal): number
    return self.points
end
-- [mint] generated
export type Score = { points: number, Destroy: (self: Score) -> (), HasTag: (self: Score, tag: string) -> boolean, Add: (self: Score, amount: number) -> (), Get: (self: Score) -> number }
type ScoreInternal = Score & {  }
function Score.new(): Score
    local self = (setmetatable({ points = 0 } :: any, Score) :: any) :: ScoreInternal
    return self
end
function Score.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Score or (type(mt) == "table" and mt.__parent == Score)
end
function Score.cast(obj: any): Score?
    if Score.is(obj) then return obj :: Score end
    return nil
end
type ScoreClass = { new: () -> Score, is: (obj: any) -> boolean, cast: (obj: any) -> Score?, Destroy: (self: Score) -> (), HasTag: (self: Score, tag: string) -> boolean, Add: (self: Score, amount: number) -> (), Get: (self: Score) -> number }
return Score :: ScoreClass
```

## Run it

```sh
mint build examples/basic
mint check examples/basic
```

`examples/basic/run.luau` runs the built classes in Lune; `scripts/check-examples.sh` does all of it.

## Verified

Built, type-checked with both luau-lsp solvers and run in Lune by the gate. This example itself has not been opened in Studio.
