--!strict
local __mint_Pool = require(script.Parent.Mint.Pool); local __mint_Object = require(script.Parent.Mint.Object); local __mint_Maid = require(script.Parent.Mint.Maid); local __mint_Signal = require(script.Parent.Mint.Signal); local __mint_Mint = require(script.Parent.Mint.Mint); local Pooled = {} :: any; Pooled.__index = Pooled; Pooled.__mint = true; Pooled.Destroy = __mint_Object.Destroy; Pooled.HasTag = __mint_Object.HasTag; Pooled.AddTag = __mint_Object.AddTag; Pooled.RemoveTag = __mint_Object.RemoveTag; Pooled.__tags = {}; Pooled.__tags["Enemy"] = true; Pooled.__trackedTags = {}; Pooled.__trackedTags["Enemy"] = true;





local function __def_Values(): {number} return {1} end


function Pooled._init(self: PooledInternal, __mint_generation: number)
    self.Value = __mint_generation
end
function Pooled._destroy(self: PooledInternal) if rawget(self :: any, "__destroying") and (getmetatable(self :: any) :: any)._destroy ~= Pooled._destroy then rawset(self :: any, "__parentDestroyCalled", true) end;
    self.cleanup += 1
end
function Pooled.__on_Changed_0(self: PooledInternal, value: number)
    self.Value += value
end

Pooled.__pool = __mint_Pool.new(2)
function Pooled.Destroy(self: any)
    if rawget(self, "__destroyed") then
        if Pooled.__debug then warn("double Destroy on pooled Pooled") end
        return
    end
    local __thread = rawget(self, "__mintReadyThread")
    if type(__thread) == "thread" and __thread ~= coroutine.running() and coroutine.status(__thread) == "suspended" then task.cancel(__thread) end
    __mint_Object.Destroy(self)
    if rawget(self, "__destroyed") then Pooled.__pool:Put(self) end
end
-- [mint] generated
export type Pooled = { Value: number, Values: {number}, cleanup: number, Destroy: (self: Pooled) -> (), HasTag: (self: Pooled, tag: string) -> boolean, AddTag: (self: Pooled, tag: string) -> (), RemoveTag: (self: Pooled, tag: string) -> (), Changed: __mint_Signal.Signal<number>, _init: (self: Pooled, __mint_generation: number) -> (), _destroy: (self: Pooled) -> () }
type PooledInternal = Pooled & { maid: __mint_Maid.Maid }
function Pooled.new(__mint_generation: number): Pooled
    local self = (setmetatable(Pooled.__pool:Take(), Pooled) :: any) :: PooledInternal
    self.Value = 10
    self.Values = __def_Values()
    self.cleanup = 0
    self.Changed = __mint_Signal.new()
    local __mint_generation_ = rawget(self :: any, "__mintGeneration");
    (self :: any).__signals = { self.Changed :: any }
    self.maid = __mint_Maid.new() :: any
    self:_init(__mint_generation)
    if rawget(self :: any, "__mintGeneration") ~= __mint_generation_ or rawget(self :: any, "__destroyed") then return self end
    if not rawget(self :: any, "__destroyed") then __mint_Mint.trackObject(self) end
    local __mint_ready_thread = task.spawn(function()
        if not __mint_Object.is(self) or rawget(self :: any, "__destroyed") then return end
        if rawget(self :: any, "__mintGeneration") ~= __mint_generation_ then return end
        self.maid:Connect((self.Changed :: any), function(...) if not __mint_Object.is(self) or rawget(self :: any, "__destroyed") or rawget(self :: any, "__destroying") or rawget(self :: any, "__mintGeneration") ~= __mint_generation_ then return end; Pooled.__on_Changed_0(self, ...) end)
    end)
    if rawget(self :: any, "__mintGeneration") == __mint_generation_ and not rawget(self :: any, "__destroyed") then rawset(self :: any, "__mintReadyThread", __mint_ready_thread) elseif coroutine.status(__mint_ready_thread) == "suspended" then task.cancel(__mint_ready_thread) end
    return self
end
function Pooled.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Pooled or (type(mt) == "table" and mt.__parent == Pooled)
end
function Pooled.cast(obj: any): Pooled?
    if Pooled.is(obj) then return obj :: Pooled end
    return nil
end
type PooledClass = { new: (__mint_generation: number) -> Pooled, is: (obj: any) -> boolean, cast: (obj: any) -> Pooled?, Destroy: (self: Pooled) -> (), HasTag: (self: Pooled, tag: string) -> boolean, AddTag: (self: Pooled, tag: string) -> (), RemoveTag: (self: Pooled, tag: string) -> (), _init: (self: Pooled, __mint_generation: number) -> (), _destroy: (self: Pooled) -> () }
return Pooled :: PooledClass
