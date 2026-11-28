--!strict
local __mint_Object = require(script.Parent.Parent.Mint.Object); local ScoreCard = {} :: any; ScoreCard.__index = ScoreCard; ScoreCard.__mint = true; ScoreCard.Destroy = __mint_Object.Destroy; ScoreCard.HasTag = __mint_Object.HasTag;

function ScoreCard.Get(self: ScoreCardInternal): number
    return self.score
end
-- [mint] generated
export type ScoreCard = { score: number, Destroy: (self: ScoreCard) -> (), HasTag: (self: ScoreCard, tag: string) -> boolean, Get: (self: ScoreCard) -> number }
type ScoreCardInternal = ScoreCard & {  }
-- [mint:debug]
ScoreCard.__debug = true
function ScoreCard.__fields(): any
    return { score = 4 }
end
ScoreCard.__methods = { Get = ScoreCard.Get, Destroy = ScoreCard.Destroy, HasTag = ScoreCard.HasTag }
function ScoreCard.new(): ScoreCard
    local self = (setmetatable(ScoreCard.__fields(), ScoreCard) :: any) :: ScoreCardInternal
    -- [mint:debug]
    (self :: any).__creationTrace = debug.traceback("Mint instance created", 2)
    return self
end
function ScoreCard.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == ScoreCard or (type(mt) == "table" and mt.__parent == ScoreCard)
end
function ScoreCard.cast(obj: any): ScoreCard?
    if ScoreCard.is(obj) then return obj :: ScoreCard end
    return nil
end
type ScoreCardClass = { new: () -> ScoreCard, is: (obj: any) -> boolean, cast: (obj: any) -> ScoreCard?, Destroy: (self: ScoreCard) -> (), HasTag: (self: ScoreCard, tag: string) -> boolean, Get: (self: ScoreCard) -> number }
-- [mint:explain]
do local g: any = _G; if type(g) == "table" then local facts = g.__mintFacts or {}; g.__mintFacts = facts; facts[debug.info(1, "s")] = {class="ScoreCard",file="src/common/ScoreCard.mint",side="shared",lines=6,parent=nil,fields={score=""},methods={{"Get","4","6"}}} end end
return ScoreCard :: ScoreCardClass
