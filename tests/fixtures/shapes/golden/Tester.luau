--!strict
local __mint_Object = require("./Mint/Object"); local Tester = {} :: any; Tester.__index = Tester; Tester.__mint = true; Tester.Destroy = __mint_Object.Destroy; Tester.HasTag = __mint_Object.HasTag;
function Tester.Check(self: TesterInternal, value: any): boolean
    return Tester.is(value)
end
-- [mint] generated
export type Tester = { Destroy: (self: Tester) -> (), HasTag: (self: Tester, tag: string) -> boolean, Check: (self: Tester, value: any) -> boolean }
type TesterInternal = Tester & {  }
-- [mint:debug]
Tester.__debug = true
function Tester.new(): Tester
    local self = (setmetatable({  } :: any, Tester) :: any) :: TesterInternal
    -- [mint:debug]
    (self :: any).__creationTrace = debug.traceback("Mint instance created", 2)
    return self
end
function Tester.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Tester or (type(mt) == "table" and mt.__parent == Tester)
end
function Tester.cast(obj: any): Tester?
    if Tester.is(obj) then return obj :: Tester end
    return nil
end
type TesterClass = { new: () -> Tester, is: (obj: any) -> boolean, cast: (obj: any) -> Tester?, Destroy: (self: Tester) -> (), HasTag: (self: Tester, tag: string) -> boolean, Check: (self: Tester, value: any) -> boolean }
-- [mint:explain]
do local g: any = _G; if type(g) == "table" then local facts = g.__mintFacts or {}; g.__mintFacts = facts; facts[debug.info(1, "s")] = {class="Tester",file="src/Tester.mint",side="shared",lines=5,parent=nil,fields={},methods={{"Check","3","5","a","value","any"}}} end end
return Tester :: TesterClass
