--!strict
local Damageable = require(script.Parent.Damageable); type Damageable = Damageable.Damageable; local Enemy = require(script.Parent.Enemy); type Enemy = Enemy.Enemy; local __mint_Object = require(script.Parent.Mint.Object); local Example = {} :: any; Example.__index = Example; Example.__mint = true; Example.Destroy = __mint_Object.Destroy; Example.HasTag = __mint_Object.HasTag;
function Example.Test(self: ExampleInternal, x: Enemy | Damageable | nil): number
 if Enemy.is(x) then local x = x :: Enemy;
  return x.hp
 elseif Damageable.is(x) then local x = x :: Damageable;
  return x:Hit()
 end
 return 0
end
function Example.Reassign(self: ExampleInternal, x: any)
 if Enemy.is(x) then
  x = nil
 end
end
-- [mint] generated
export type Example = { Destroy: (self: Example) -> (), HasTag: (self: Example, tag: string) -> boolean, Test: (self: Example, x: Enemy | Damageable | nil) -> number, Reassign: (self: Example, x: any) -> () }
type ExampleInternal = Example & {  }
-- [mint:debug]
Example.__debug = true
function Example.new(): Example
    local self = (setmetatable({  } :: any, Example) :: any) :: ExampleInternal
    -- [mint:debug]
    (self :: any).__creationTrace = debug.traceback("Mint instance created", 2)
    return self
end
function Example.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Example or (type(mt) == "table" and mt.__parent == Example)
end
function Example.cast(obj: any): Example?
    if Example.is(obj) then return obj :: Example end
    return nil
end
type ExampleClass = { new: () -> Example, is: (obj: any) -> boolean, cast: (obj: any) -> Example?, Destroy: (self: Example) -> (), HasTag: (self: Example, tag: string) -> boolean, Test: (self: Example, x: Enemy | Damageable | nil) -> number, Reassign: (self: Example, x: any) -> () }
-- [mint:explain]
do local g: any = _G; if type(g) == "table" then local facts = g.__mintFacts or {}; g.__mintFacts = facts; facts[debug.info(1, "s")] = {class="Example",file="src/Example.mint",side="shared",lines=15,parent=nil,fields={},methods={{"Test","3","10","p","x","Enemy | Damageable | nil"},{"Reassign","11","15","a","x","any"}}} end end
return Example :: ExampleClass
