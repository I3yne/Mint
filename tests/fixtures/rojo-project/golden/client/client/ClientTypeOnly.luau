--!strict
local ScoreCard = require(game:GetService("ReplicatedStorage").SharedContent.common.ScoreCard); type ScoreCard = ScoreCard.ScoreCard; local ClientTypeOnly = {} :: any; ClientTypeOnly.__index = ClientTypeOnly;

function ClientTypeOnly.Get(self: ClientTypeOnlyInternal, card: ScoreCard): number
    local value: ScoreCard = card
    return value.score
end
-- [mint] generated
export type ClientTypeOnly = { Get: (self: ClientTypeOnly, card: ScoreCard) -> number }
type ClientTypeOnlyInternal = ClientTypeOnly & {  }
function ClientTypeOnly.new(): ClientTypeOnly
    local self = (setmetatable({  } :: any, ClientTypeOnly) :: any) :: ClientTypeOnlyInternal
    return self
end
function ClientTypeOnly.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == ClientTypeOnly or (type(mt) == "table" and mt.__parent == ClientTypeOnly)
end
function ClientTypeOnly.cast(obj: any): ClientTypeOnly?
    if ClientTypeOnly.is(obj) then return obj :: ClientTypeOnly end
    return nil
end
type ClientTypeOnlyClass = { new: () -> ClientTypeOnly, is: (obj: any) -> boolean, cast: (obj: any) -> ClientTypeOnly?, Get: (self: ClientTypeOnly, card: ScoreCard) -> number }
return ClientTypeOnly :: ClientTypeOnlyClass
