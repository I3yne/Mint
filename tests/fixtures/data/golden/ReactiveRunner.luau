--!strict
local State = require(script.Parent.State); type State = State.State; local __mint_Object = require(script.Parent.Mint.Object); local __mint_Signal = require(script.Parent.Mint.Signal); local ReactiveRunner = {} :: any; ReactiveRunner.__index = ReactiveRunner; ReactiveRunner.__mint = true; ReactiveRunner.Destroy = __mint_Object.Destroy; ReactiveRunner.HasTag = __mint_Object.HasTag;
local function __def_state() return State.Idle end
function ReactiveRunner.Change(self: ReactiveRunnerInternal, value: State)
    do local __mint_old = self.state; self.state = value; if self.state ~= __mint_old then if rawget(self :: any, "__reactive_state") then  else self.StateChanged:Fire(self.state, __mint_old :: State) end end end
end
-- [mint] generated
export type ReactiveRunner = { state: State, Destroy: (self: ReactiveRunner) -> (), HasTag: (self: ReactiveRunner, tag: string) -> boolean, StateChanged: __mint_Signal.Signal<State, State>, Change: (self: ReactiveRunner, value: State) -> () }
type ReactiveRunnerInternal = ReactiveRunner & {  }
function ReactiveRunner.new(): ReactiveRunner
    local self = (setmetatable({ state = __def_state(), StateChanged = __mint_Signal.new() } :: any, ReactiveRunner) :: any) :: ReactiveRunnerInternal
    (self :: any).__signals = { self.StateChanged :: any }
    return self
end
function ReactiveRunner.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == ReactiveRunner or (type(mt) == "table" and mt.__parent == ReactiveRunner)
end
function ReactiveRunner.cast(obj: any): ReactiveRunner?
    if ReactiveRunner.is(obj) then return obj :: ReactiveRunner end
    return nil
end
type ReactiveRunnerClass = { new: () -> ReactiveRunner, is: (obj: any) -> boolean, cast: (obj: any) -> ReactiveRunner?, Destroy: (self: ReactiveRunner) -> (), HasTag: (self: ReactiveRunner, tag: string) -> boolean, Change: (self: ReactiveRunner, value: State) -> () }
return ReactiveRunner :: ReactiveRunnerClass
