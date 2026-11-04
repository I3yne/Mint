--!strict
local __mint_Pool = require(script.Parent.Mint.Pool); local __mint_Object = require(script.Parent.Mint.Object); local Queued = {} :: any; Queued.__index = Queued; Queued.__mint = true; Queued.Destroy = __mint_Object.Destroy; Queued.HasTag = __mint_Object.HasTag;


function Queued._ready(self: QueuedInternal)
    task.wait(0.03)
    self.ReadyCalls += 1
end

Queued.__pool = __mint_Pool.new(0)
function Queued.Destroy(self: any)
    if rawget(self, "__destroyed") then
        if Queued.__debug then warn("double Destroy on pooled Queued") end
        return
    end
    local __thread = rawget(self, "__mintReadyThread")
    if type(__thread) == "thread" and __thread ~= coroutine.running() and coroutine.status(__thread) == "suspended" then task.cancel(__thread) end
    __mint_Object.Destroy(self)
    if rawget(self, "__destroyed") then Queued.__pool:Put(self) end
end
-- [mint] generated
export type Queued = { ReadyCalls: number, Destroy: (self: Queued) -> (), HasTag: (self: Queued, tag: string) -> boolean, _ready: (self: Queued) -> () }
type QueuedInternal = Queued & {  }
function Queued.new(): Queued
    local self = (setmetatable(Queued.__pool:Take(), Queued) :: any) :: QueuedInternal
    self.ReadyCalls = 0
    local __mint_generation = rawget(self :: any, "__mintGeneration");
    if rawget(self :: any, "__mintGeneration") ~= __mint_generation or rawget(self :: any, "__destroyed") then return self end
    local __mint_ready_thread = task.spawn(function()
        if not __mint_Object.is(self) or rawget(self :: any, "__destroyed") then return end
        if rawget(self :: any, "__mintGeneration") ~= __mint_generation then return end
        self:_ready()
    end)
    if rawget(self :: any, "__mintGeneration") == __mint_generation and not rawget(self :: any, "__destroyed") then rawset(self :: any, "__mintReadyThread", __mint_ready_thread) elseif coroutine.status(__mint_ready_thread) == "suspended" then task.cancel(__mint_ready_thread) end
    return self
end
function Queued.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Queued or (type(mt) == "table" and mt.__parent == Queued)
end
function Queued.cast(obj: any): Queued?
    if Queued.is(obj) then return obj :: Queued end
    return nil
end
type QueuedClass = { new: () -> Queued, is: (obj: any) -> boolean, cast: (obj: any) -> Queued?, Destroy: (self: Queued) -> (), HasTag: (self: Queued, tag: string) -> boolean, _ready: (self: Queued) -> () }
return Queued :: QueuedClass
