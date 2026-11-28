--!strict
local ScoreCard = require(game:GetService("ReplicatedStorage").SharedContent.common.ScoreCard); type ScoreCard = ScoreCard.ScoreCard; local __mint_Object = require(game:GetService("ReplicatedStorage").SharedContent.Mint.Object); local ClientTypeOnly = {} :: any; ClientTypeOnly.__index = ClientTypeOnly; ClientTypeOnly.__mint = true; ClientTypeOnly.Destroy = __mint_Object.Destroy; ClientTypeOnly.HasTag = __mint_Object.HasTag;

function ClientTypeOnly.Get(self: ClientTypeOnlyInternal, card: ScoreCard): number
    local value: ScoreCard = card
    return value.score
end
-- [mint] generated
export type ClientTypeOnly = { Destroy: (self: ClientTypeOnly) -> (), HasTag: (self: ClientTypeOnly, tag: string) -> boolean, Get: (self: ClientTypeOnly, card: ScoreCard) -> number }
type ClientTypeOnlyInternal = ClientTypeOnly & {  }
-- [mint:debug]
ClientTypeOnly.__debug = true
function ClientTypeOnly.new(): ClientTypeOnly
    local self = (setmetatable({  } :: any, ClientTypeOnly) :: any) :: ClientTypeOnlyInternal
    -- [mint:debug]
    (self :: any).__creationTrace = debug.traceback("Mint instance created", 2)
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
type ClientTypeOnlyClass = { new: () -> ClientTypeOnly, is: (obj: any) -> boolean, cast: (obj: any) -> ClientTypeOnly?, Destroy: (self: ClientTypeOnly) -> (), HasTag: (self: ClientTypeOnly, tag: string) -> boolean, Get: (self: ClientTypeOnly, card: ScoreCard) -> number }
-- [mint:explain]
do local g: any = _G; if type(g) == "table" then local facts = g.__mintFacts or {}; g.__mintFacts = facts; facts[debug.info(1, "s")] = {class="ClientTypeOnly",file="src/client/ClientTypeOnly.mint",side="client",lines=7,parent=nil,fields={},methods={{"Get","4","7"}}} end end
return ClientTypeOnly :: ClientTypeOnlyClass
