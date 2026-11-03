--!strict
local ScoreCard = {} :: any; ScoreCard.__index = ScoreCard;

-- [mint] generated
export type ScoreCard = { score: number }
type ScoreCardInternal = ScoreCard & {  }
function ScoreCard.new(): ScoreCard
    local self = (setmetatable({ score = 4 } :: any, ScoreCard) :: any) :: ScoreCardInternal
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
type ScoreCardClass = { new: () -> ScoreCard, is: (obj: any) -> boolean, cast: (obj: any) -> ScoreCard? }
return ScoreCard :: ScoreCardClass
