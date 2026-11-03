--!strict
local ScoreCard = require("./ScoreCard"); type ScoreCard = ScoreCard.ScoreCard; local Checker = {} :: any; Checker.__index = Checker;
function Checker.Check(self: CheckerInternal, value: any): boolean
    return ScoreCard.is(value)
end
-- [mint] generated
export type Checker = { Check: (self: Checker, value: any) -> boolean }
type CheckerInternal = Checker & {  }
function Checker.new(): Checker
    local self = (setmetatable({  } :: any, Checker) :: any) :: CheckerInternal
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
type CheckerClass = { new: () -> Checker, is: (obj: any) -> boolean, cast: (obj: any) -> Checker?, Check: (self: Checker, value: any) -> boolean }
return Checker :: CheckerClass
