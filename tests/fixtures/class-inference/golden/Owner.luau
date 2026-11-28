--!strict
local ScoreCard = require("./ScoreCard"); type ScoreCard = ScoreCard.ScoreCard; local __mint_Object = require("./Mint/Object"); local Owner = {} :: any; Owner.__index = Owner; Owner.__mint = true; Owner.Destroy = __mint_Object.Destroy; Owner.HasTag = __mint_Object.HasTag;
local function __def_stats() return ScoreCard.new() end
function Owner.Fresh(self: OwnerInternal): ScoreCard
    return ScoreCard.new()
end
-- [mint] generated
export type Owner = { stats: ScoreCard, Destroy: (self: Owner) -> (), HasTag: (self: Owner, tag: string) -> boolean, Fresh: (self: Owner) -> ScoreCard }
type OwnerInternal = Owner & {  }
-- [mint:debug]
Owner.__debug = true
function Owner.new(): Owner
    local self = (setmetatable({ stats = __def_stats() } :: any, Owner) :: any) :: OwnerInternal
    -- [mint:debug]
    (self :: any).__creationTrace = debug.traceback("Mint instance created", 2)
    return self
end
function Owner.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Owner or (type(mt) == "table" and mt.__parent == Owner)
end
function Owner.cast(obj: any): Owner?
    if Owner.is(obj) then return obj :: Owner end
    return nil
end
type OwnerClass = { new: () -> Owner, is: (obj: any) -> boolean, cast: (obj: any) -> Owner?, Destroy: (self: Owner) -> (), HasTag: (self: Owner, tag: string) -> boolean, Fresh: (self: Owner) -> ScoreCard }
-- [mint:explain]
do local g: any = _G; if type(g) == "table" then local facts = g.__mintFacts or {}; g.__mintFacts = facts; facts[debug.info(1, "s")] = {class="Owner",file="src/Owner.mint",side="shared",lines=6,parent=nil,fields={stats=""},methods={{"Fresh","4","6"}}} end end
return Owner :: OwnerClass
