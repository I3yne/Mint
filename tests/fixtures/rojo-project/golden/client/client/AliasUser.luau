--!strict
local ScoreCard = require(game:GetService("ReplicatedStorage").SharedContent.common.ScoreCard); local __mint_Object = require(game:GetService("ReplicatedStorage").SharedContent.Mint.Object); local AliasUser = {} :: any; AliasUser.__index = AliasUser; AliasUser.__mint = true; AliasUser.Destroy = __mint_Object.Destroy; AliasUser.HasTag = __mint_Object.HasTag;

type ScoreCard = number
local function __def_card() return ScoreCard.new() end
function AliasUser.Identity(self: AliasUserInternal, value: ScoreCard): number
    return value
end
-- [mint] generated
export type AliasUser = { card: ScoreCard.ScoreCard, Destroy: (self: AliasUser) -> (), HasTag: (self: AliasUser, tag: string) -> boolean, Identity: (self: AliasUser, value: ScoreCard) -> number }
type AliasUserInternal = AliasUser & {  }
-- [mint:debug]
AliasUser.__debug = true
function AliasUser.new(): AliasUser
    local self = (setmetatable({ card = __def_card() } :: any, AliasUser) :: any) :: AliasUserInternal
    -- [mint:debug]
    (self :: any).__creationTrace = debug.traceback("Mint instance created", 2)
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
type AliasUserClass = { new: () -> AliasUser, is: (obj: any) -> boolean, cast: (obj: any) -> AliasUser?, Destroy: (self: AliasUser) -> (), HasTag: (self: AliasUser, tag: string) -> boolean, Identity: (self: AliasUser, value: ScoreCard) -> number }
-- [mint:explain]
do local g: any = _G; if type(g) == "table" then local facts = g.__mintFacts or {}; g.__mintFacts = facts; facts[debug.info(1, "s")] = {class="AliasUser",file="src/client/AliasUser.mint",side="client",lines=8,parent=nil,fields={card=""},methods={{"Identity","6","8"}}} end end
return AliasUser :: AliasUserClass
