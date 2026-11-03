--!strict
local ScoreCard = require(game:GetService("ReplicatedStorage").SharedContent.common.ScoreCard); type ScoreCard = ScoreCard.ScoreCard; local ClientChecker = {} :: any; ClientChecker.__index = ClientChecker;

function ClientChecker.Check(self: ClientCheckerInternal, value: any): boolean
    return ScoreCard.is(value)
end
-- [mint] generated
export type ClientChecker = { Check: (self: ClientChecker, value: any) -> boolean }
type ClientCheckerInternal = ClientChecker & {  }
function ClientChecker.new(): ClientChecker
    local self = (setmetatable({  } :: any, ClientChecker) :: any) :: ClientCheckerInternal
    return self
end
function ClientChecker.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == ClientChecker or (type(mt) == "table" and mt.__parent == ClientChecker)
end
function ClientChecker.cast(obj: any): ClientChecker?
    if ClientChecker.is(obj) then return obj :: ClientChecker end
    return nil
end
type ClientCheckerClass = { new: () -> ClientChecker, is: (obj: any) -> boolean, cast: (obj: any) -> ClientChecker?, Check: (self: ClientChecker, value: any) -> boolean }
return ClientChecker :: ClientCheckerClass
