--!strict
local __mint_Object = require("./Mint/Object"); local Matcher = {} :: any; Matcher.__index = Matcher; Matcher.__mint = true; Matcher.Destroy = __mint_Object.Destroy; Matcher.HasTag = __mint_Object.HasTag;
local State = { Idle = "Idle", Run = "Run" }

function Matcher.Value(self: MatcherInternal): number
    local __mint_match_0 = self.state
    if __mint_match_0 == State.Idle then
        return 1
    elseif __mint_match_0 == State.Run then
        return 2
    else
        return 3
    end
end
-- [mint] generated
export type Matcher = { state: string, Destroy: (self: Matcher) -> (), HasTag: (self: Matcher, tag: string) -> boolean, Value: (self: Matcher) -> number }
type MatcherInternal = Matcher & {  }
-- [mint:debug]
Matcher.__debug = true
function Matcher.new(): Matcher
    local self = (setmetatable({ state = "Idle" } :: any, Matcher) :: any) :: MatcherInternal
    -- [mint:debug]
    (self :: any).__creationTrace = debug.traceback("Mint instance created", 2)
    return self
end
function Matcher.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Matcher or (type(mt) == "table" and mt.__parent == Matcher)
end
function Matcher.cast(obj: any): Matcher?
    if Matcher.is(obj) then return obj :: Matcher end
    return nil
end
type MatcherClass = { new: () -> Matcher, is: (obj: any) -> boolean, cast: (obj: any) -> Matcher?, Destroy: (self: Matcher) -> (), HasTag: (self: Matcher, tag: string) -> boolean, Value: (self: Matcher) -> number }
-- [mint:explain]
do local g: any = _G; if type(g) == "table" then local facts = g.__mintFacts or {}; g.__mintFacts = facts; facts[debug.info(1, "s")] = {class="Matcher",file="src/Matcher.mint",side="shared",lines=14,parent=nil,fields={state=""},methods={{"Value","5","14"}}} end end
return Matcher :: MatcherClass
