# Tags

## The problem

"Give me every enemy that is burning." Without help that is a list you keep by hand, and must not forget to clean when an enemy is destroyed.

## The smallest solution

```mint check id=enemy
--!strict
className Enemy
tags Hostile
dynamic tags
tracked tags Burning

func Ignite()
    AddTag("Burning")
end

func Extinguish()
    RemoveTag("Burning")
end

static func BurningCount(): number
    return #Mint.getTagged("Burning")
end
```

| Header | Meaning |
|---|---|
| `tags Hostile` | every `Enemy` has this tag, always |
| `dynamic tags` | allows `AddTag` and `RemoveTag` |
| `tracked tags Burning` | Mint keeps the set of objects with this tag: `Mint.getTagged("Burning")` |

`HasTag("Burning")` tests one object. A destroyed object leaves every tracked set by itself.

## What it compiles to

```luau generated=enemy
--!strict
local __mint_Object = require(script.Parent.Mint.Object); local __mint_Mint = require(script.Parent.Mint.Mint); local Mint = __mint_Mint; local _ = Mint; local Enemy = {} :: any; Enemy.__index = Enemy; Enemy.__mint = true; Enemy.Destroy = __mint_Object.Destroy; Enemy.HasTag = __mint_Object.HasTag; Enemy.AddTag = __mint_Object.AddTag; Enemy.RemoveTag = __mint_Object.RemoveTag; Enemy.__tags = {}; Enemy.__tags["Hostile"] = true; Enemy.__trackedTags = {}; Enemy.__trackedTags["Burning"] = true;




function Enemy.Ignite(self: EnemyInternal)
    self:AddTag("Burning")
end

function Enemy.Extinguish(self: EnemyInternal)
    self:RemoveTag("Burning")
end

function Enemy.BurningCount(): number
    return #Mint.getTagged("Burning")
end
-- [mint] generated
export type Enemy = { Destroy: (self: Enemy) -> (), HasTag: (self: Enemy, tag: string) -> boolean, AddTag: (self: Enemy, tag: string) -> (), RemoveTag: (self: Enemy, tag: string) -> (), Ignite: (self: Enemy) -> (), Extinguish: (self: Enemy) -> () }
type EnemyInternal = Enemy & {  }
function Enemy.new(): Enemy
    local self = (setmetatable({  } :: any, Enemy) :: any) :: EnemyInternal
    if not rawget(self :: any, "__destroyed") then __mint_Mint.trackObject(self) end
    return self
end
function Enemy.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Enemy or (type(mt) == "table" and mt.__parent == Enemy)
end
function Enemy.cast(obj: any): Enemy?
    if Enemy.is(obj) then return obj :: Enemy end
    return nil
end
type EnemyClass = { new: () -> Enemy, is: (obj: any) -> boolean, cast: (obj: any) -> Enemy?, Destroy: (self: Enemy) -> (), HasTag: (self: Enemy, tag: string) -> boolean, AddTag: (self: Enemy, tag: string) -> (), RemoveTag: (self: Enemy, tag: string) -> (), Ignite: (self: Enemy) -> (), Extinguish: (self: Enemy) -> (), BurningCount: () -> number }
return Enemy :: EnemyClass
```

## Watch for

- **These are not CollectionService tags.** They live on Mint objects, in Luau tables. To react to tags on Roblox instances, use [`@component`](./components#objects-for-tagged-instances).
- **`AddTag` without `dynamic tags` is a build error** ([`MINT0730`](../reference/errors#MINT0730)).
- **Only tracked tags can be queried.** `Mint.getTagged` knows the tags named in some `tracked tags` header.
- **Catch typos.** With `tagsStrict = true` and a `tags = ...` list in `mint.config`, a tag in a header that is not in the list is an error ([`MINT0731`](../reference/errors#MINT0731)). A tag built at run time from a string cannot be checked.
- **A subclass inherits its parent's tags.**

## Verified

Covered by the tests of the gate. Static, dynamic and tracked tags were run in Roblox Studio in the first round of sessions. See the [verification status](../project/verification#tags).
