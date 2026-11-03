--!strict
local ScoreCard = require(game:GetService("ReplicatedStorage").SharedContent.common.ScoreCard); local AliasUser = {} :: any; AliasUser.__index = AliasUser;

type ScoreCard = number
local function __def_card() return ScoreCard.new() end
function AliasUser.Identity(self: AliasUserInternal, value: ScoreCard): number
    return value
end
-- [mint] generated
export type AliasUser = { card: ScoreCard.ScoreCard, Identity: (self: AliasUser, value: ScoreCard) -> number }
type AliasUserInternal = AliasUser & {  }
function AliasUser.new(): AliasUser
    local self = (setmetatable({ card = __def_card() } :: any, AliasUser) :: any) :: AliasUserInternal
    return self
end
function AliasUser.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == AliasUser or (type(mt) == "table" and mt.__parent == AliasUser)
end
function AliasUser.cast(obj: any): AliasUser?
    if AliasUser.is(obj) then return obj :: AliasUser end
    return nil
end
type AliasUserClass = { new: () -> AliasUser, is: (obj: any) -> boolean, cast: (obj: any) -> AliasUser?, Identity: (self: AliasUser, value: ScoreCard) -> number }
return AliasUser :: AliasUserClass
