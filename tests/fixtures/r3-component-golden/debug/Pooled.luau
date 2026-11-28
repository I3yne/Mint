local __mint_Pool = require("./Mint/Pool"); local __mint_component_0 = require("./Outer"); local __mint_Object = require("./Mint/Object"); local __mint_Schedule = require("./Mint/MintSchedule"); local __mint_Scheduler = require("./Mint/Scheduler"); __mint_Scheduler.configure(__mint_Schedule :: any); local __mint_Mint = require("./Mint/Mint"); __mint_Mint.setLeakReporter(__mint_Scheduler.leakReport); local Pooled = {} :: any; Pooled.__index = Pooled; Pooled.__mint = true; Pooled.Destroy = __mint_Object.Destroy; Pooled.HasTag = __mint_Object.HasTag;


local function __def_trace(): {string} return {} end

Pooled.__pool = __mint_Pool.new(1)
function Pooled.Destroy(self: any)
    if rawget(self, "__destroyed") then
        if Pooled.__debug then warn("[MINT2101] double Destroy on pooled Pooled") end
        return
    end
    local __thread = rawget(self, "__mintReadyThread")
    if type(__thread) == "thread" and __thread ~= coroutine.running() and coroutine.status(__thread) == "suspended" then task.cancel(__thread) end
    __mint_Object.Destroy(self)
    if rawget(self, "__destroyed") then Pooled.__pool:Put(self) end
end
-- [mint] generated
export type Pooled = __mint_component_0.Outer & { trace: {string}, Destroy: (self: Pooled) -> (), HasTag: (self: Pooled, tag: string) -> boolean }
type PooledInternal = Pooled & {  }
-- [mint:debug]
Pooled.__debug = true
local __mint_component_batches: any = nil
__mint_Mint.use(Pooled, __mint_component_0)
__mint_Mint.componentPhases(Pooled, "Pooled", {  })
__mint_component_batches = __mint_Mint.componentSchedule(Pooled, __mint_Scheduler, true, "Pooled", {  })
local __mint_host_destroy: any = nil
Pooled._destroy = function(self: any)
    local root = not rawget(self, "__mintCompositionDestroy")
    if root then rawset(self, "__mintCompositionDestroy", true) end
    if __mint_host_destroy then __mint_host_destroy(self) end
    local parent = rawget(Pooled, "__parent")
    local parent_destroy = if parent then rawget(parent, "_destroy") else nil
    if parent_destroy and not rawget(self, "__parentDestroyCalled") then parent_destroy(self); rawset(self, "__parentDestroyCalled", true) end
    if root then __mint_Mint.componentDestroyAll(Pooled, self); rawset(self, "__mintCompositionDestroy", nil) end
end
if Pooled.__methods then Pooled.__methods._destroy = Pooled._destroy end
function Pooled.new(): Pooled
    local self = (setmetatable(Pooled.__pool:Take(), Pooled) :: any) :: PooledInternal
    self.trace = __def_trace()
    local __mint_generation = rawget(self :: any, "__mintGeneration");
    __mint_Mint.componentFields(Pooled, self)
    local __mint_signals = {  }
    __mint_Mint.componentSignals(Pooled, self, __mint_signals);
    (self :: any).__signals = __mint_signals;
    -- [mint:debug]
    (self :: any).__creationTrace = debug.traceback("Mint instance created", 2)
    __mint_Mint.componentInit(Pooled, self)
    if rawget(self :: any, "__mintGeneration") ~= __mint_generation or rawget(self :: any, "__destroyed") then return self end
    local __mint_ready_thread = task.spawn(function()
        if not __mint_Object.is(self) or rawget(self :: any, "__destroyed") then return end
        if rawget(self :: any, "__mintGeneration") ~= __mint_generation then return end
        __mint_Mint.componentJoin(__mint_Scheduler, __mint_component_batches, self)
        __mint_Mint.componentReady(Pooled, self)
    end)
    if rawget(self :: any, "__mintGeneration") == __mint_generation and not rawget(self :: any, "__destroyed") then rawset(self :: any, "__mintReadyThread", __mint_ready_thread) elseif coroutine.status(__mint_ready_thread) == "suspended" then task.cancel(__mint_ready_thread) end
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
type PooledClass = { new: () -> Pooled, is: (obj: any) -> boolean, cast: (obj: any) -> Pooled?, Destroy: (self: Pooled) -> (), HasTag: (self: Pooled, tag: string) -> boolean }
-- [mint:explain]
do local g: any = _G; if type(g) == "table" then local facts = g.__mintFacts or {}; g.__mintFacts = facts; facts[debug.info(1, "s")] = {class="Pooled",file="src/Pooled.mint",side="shared",lines=4,parent=nil,fields={trace=""},methods={}} end end
return Pooled :: PooledClass
