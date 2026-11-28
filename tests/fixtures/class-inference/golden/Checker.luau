--!strict
local ScoreCard = require("./ScoreCard"); type ScoreCard = ScoreCard.ScoreCard; local __mint_Object = require("./Mint/Object"); local Checker = {} :: any; Checker.__index = Checker; Checker.__mint = true; Checker.Destroy = __mint_Object.Destroy; Checker.HasTag = __mint_Object.HasTag;
function Checker.Check(self: CheckerInternal, value: any): boolean
    return ScoreCard.is(value)
end
-- [mint] generated
export type Checker = { Destroy: (self: Checker) -> (), HasTag: (self: Checker, tag: string) -> boolean, Check: (self: Checker, value: any) -> boolean }
type CheckerInternal = Checker & {  }
-- [mint:debug]
Checker.__debug = true
function Checker.new(): Checker
    local self = (setmetatable({  } :: any, Checker) :: any) :: CheckerInternal
    -- [mint:debug]
    (self :: any).__creationTrace = debug.traceback("Mint instance created", 2)
    return self
end
function Checker.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Checker or (type(mt) == "table" and mt.__parent == Checker)
end
function Checker.cast(obj: any): Checker?
    if Checker.is(obj) then return obj :: Checker end
    return nil
end
type CheckerClass = { new: () -> Checker, is: (obj: any) -> boolean, cast: (obj: any) -> Checker?, Destroy: (self: Checker) -> (), HasTag: (self: Checker, tag: string) -> boolean, Check: (self: Checker, value: any) -> boolean }
-- [mint:explain]
do local g: any = _G; if type(g) == "table" then local facts = g.__mintFacts or {}; g.__mintFacts = facts; facts[debug.info(1, "s")] = {class="Checker",file="src/Checker.mint",side="shared",lines=5,parent=nil,fields={},methods={{"Check","3","5","a","value","any"}}} end end
return Checker :: CheckerClass
