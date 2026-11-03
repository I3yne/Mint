--!strict
local Matcher = {} :: any; Matcher.__index = Matcher;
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
export type Matcher = { state: string, Value: (self: Matcher) -> number }
type MatcherInternal = Matcher & {  }
function Matcher.new(): Matcher
    local self = (setmetatable({ state = "Idle" } :: any, Matcher) :: any) :: MatcherInternal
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
type MatcherClass = { new: () -> Matcher, is: (obj: any) -> boolean, cast: (obj: any) -> Matcher?, Value: (self: Matcher) -> number }
return Matcher :: MatcherClass
