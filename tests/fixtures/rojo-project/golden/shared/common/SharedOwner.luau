--!strict
local ScoreCard = require(script.Parent.ScoreCard); type ScoreCard = ScoreCard.ScoreCard; local SharedOwner = {} :: any; SharedOwner.__index = SharedOwner;
local function __def_card() return ScoreCard.new() end
-- [mint] generated
export type SharedOwner = { card: ScoreCard }
type SharedOwnerInternal = SharedOwner & {  }
function SharedOwner.new(): SharedOwner
    local self = (setmetatable({ card = __def_card() } :: any, SharedOwner) :: any) :: SharedOwnerInternal
    return self
end
function SharedOwner.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == SharedOwner or (type(mt) == "table" and mt.__parent == SharedOwner)
end
function SharedOwner.cast(obj: any): SharedOwner?
    if SharedOwner.is(obj) then return obj :: SharedOwner end
    return nil
end
type SharedOwnerClass = { new: () -> SharedOwner, is: (obj: any) -> boolean, cast: (obj: any) -> SharedOwner? }
return SharedOwner :: SharedOwnerClass
