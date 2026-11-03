--!strict
local ScoreCard = {} :: any; ScoreCard.__index = ScoreCard;

function ScoreCard.Get(self: ScoreCardInternal): number
    return self.score
end
-- [mint] generated
export type ScoreCard = { score: number, Get: (self: ScoreCard) -> number }
type ScoreCardInternal = ScoreCard & {  }
function ScoreCard.__fields(): any
    return { score = 4 }
end
ScoreCard.__methods = { Get = ScoreCard.Get }
function ScoreCard.new(): ScoreCard
    local self = (setmetatable(ScoreCard.__fields(), ScoreCard) :: any) :: ScoreCardInternal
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
type ScoreCardClass = { new: () -> ScoreCard, is: (obj: any) -> boolean, cast: (obj: any) -> ScoreCard?, Get: (self: ScoreCard) -> number }
return ScoreCard :: ScoreCardClass
