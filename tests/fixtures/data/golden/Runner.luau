--!strict
local Hit = require(script.Parent.Hit); type Hit = Hit.Hit; local State = require(script.Parent.State); type State = State.State; local __mint_Object = require(script.Parent.Mint.Object); local Runner = {} :: any; Runner.__index = Runner; Runner.__mint = true; Runner.Destroy = __mint_Object.Destroy; Runner.HasTag = __mint_Object.HasTag;
local function __def_state() return State.Idle end
function Runner.Set(self: RunnerInternal, value: State)
    self.state = value
end
function Runner.Make(self: RunnerInternal): Hit
    return Hit.new("target")
end
function Runner.Describe(self: RunnerInternal): string
    local __mint_match_0 = self.state
    if __mint_match_0 == "Idle" then
        return "waiting"
    elseif __mint_match_0 == "Run" or __mint_match_0 == "Jump" then
        return "moving"
    end
    return "unreachable"
end
-- [mint] generated
export type Runner = { state: State, Destroy: (self: Runner) -> (), HasTag: (self: Runner, tag: string) -> boolean, Set: (self: Runner, value: State) -> (), Make: (self: Runner) -> Hit, Describe: (self: Runner) -> string }
type RunnerInternal = Runner & {  }
function Runner.new(): Runner
    local self = (setmetatable({ state = __def_state() } :: any, Runner) :: any) :: RunnerInternal
    return self
end
function Runner.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Runner or (type(mt) == "table" and mt.__parent == Runner)
end
function Runner.cast(obj: any): Runner?
    if Runner.is(obj) then return obj :: Runner end
    return nil
end
type RunnerClass = { new: () -> Runner, is: (obj: any) -> boolean, cast: (obj: any) -> Runner?, Destroy: (self: Runner) -> (), HasTag: (self: Runner, tag: string) -> boolean, Set: (self: Runner, value: State) -> (), Make: (self: Runner) -> Hit, Describe: (self: Runner) -> string }
return Runner :: RunnerClass
