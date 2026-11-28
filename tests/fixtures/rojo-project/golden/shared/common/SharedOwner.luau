--!strict
local ScoreCard = require(script.Parent.ScoreCard); type ScoreCard = ScoreCard.ScoreCard; local __mint_Object = require(script.Parent.Parent.Mint.Object); local SharedOwner = {} :: any; SharedOwner.__index = SharedOwner; SharedOwner.__mint = true; SharedOwner.Destroy = __mint_Object.Destroy; SharedOwner.HasTag = __mint_Object.HasTag;
local function __def_card() return ScoreCard.new() end
-- [mint] generated
export type SharedOwner = { card: ScoreCard, Destroy: (self: SharedOwner) -> (), HasTag: (self: SharedOwner, tag: string) -> boolean }
type SharedOwnerInternal = SharedOwner & {  }
-- [mint:debug]
SharedOwner.__debug = true
function SharedOwner.new(): SharedOwner
    local self = (setmetatable({ card = __def_card() } :: any, SharedOwner) :: any) :: SharedOwnerInternal
    -- [mint:debug]
    (self :: any).__creationTrace = debug.traceback("Mint instance created", 2)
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
type SharedOwnerClass = { new: () -> SharedOwner, is: (obj: any) -> boolean, cast: (obj: any) -> SharedOwner?, Destroy: (self: SharedOwner) -> (), HasTag: (self: SharedOwner, tag: string) -> boolean }
-- [mint:explain]
do local g: any = _G; if type(g) == "table" then local facts = g.__mintFacts or {}; g.__mintFacts = facts; facts[debug.info(1, "s")] = {class="SharedOwner",file="src/common/SharedOwner.mint",side="shared",lines=3,parent=nil,fields={card=""},methods={}} end end
return SharedOwner :: SharedOwnerClass
