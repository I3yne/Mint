--!strict
local __mint_Pool = require(script.Parent.Mint.Pool); local SharedHelper = require(script.Parent.Mint.SharedHelper); local __mint_parent = require(script.Parent.Demo); type __MintParent = __mint_parent.Demo; local __mint_Object = require(script.Parent.Mint.Object); local __mint_Maid = require(script.Parent.Mint.Maid); local PooledDemo = {} :: any; PooledDemo.__index = PooledDemo; PooledDemo.__parent = __mint_parent; for __k, __v in pairs((__mint_parent :: any).__methods) do PooledDemo[__k] = __v end; PooledDemo.__mint = true; PooledDemo.Destroy = __mint_Object.Destroy; PooledDemo.HasTag = __mint_Object.HasTag; PooledDemo.__tags = (__mint_parent :: any).__tags;



function PooledDemo.__plugin_init(self: any)
    do
self.Order = { "alpha:init" }

    end
    do
self.Added = SharedHelper.value()
table.insert(self.Order, "beta:init")
self.maid:Add(function() table.insert(self.Order, "maid:clean") end)

    end
end

function PooledDemo.__plugin_ready(self: any)
    do
table.insert(self.Order, "alpha:ready")

    end
    do
table.insert(self.Order, "beta:ready")

    end
end

function PooledDemo.__plugin_destroy(self: any)
    do
table.insert(self.Order, "beta:destroy")

    end
    do
table.insert(self.Order, "alpha:destroy")

    end
end

PooledDemo.__pool = __mint_Pool.new(2)
function PooledDemo.Destroy(self: any)
    if rawget(self, "__destroyed") then
        if PooledDemo.__debug then warn("double Destroy on pooled PooledDemo") end
        return
    end
    local __thread = rawget(self, "__mintReadyThread")
    if type(__thread) == "thread" and __thread ~= coroutine.running() and coroutine.status(__thread) == "suspended" then task.cancel(__thread) end
    if rawget(self, "__mintPluginDestroying") then return end
    rawset(self, "__mintPluginDestroying", true)
    PooledDemo.__plugin_destroy(self)
    rawset(self, "__mintPluginDestroying", nil)
    __mint_Object.Destroy(self)
    if rawget(self, "__destroyed") then PooledDemo.__pool:Put(self) end
end
-- [mint] generated
export type PooledDemo = __MintParent & {  }
type PooledDemoInternal = PooledDemo & { maid: __mint_Maid.Maid }
function PooledDemo.new(): PooledDemo
    local __mint_fields = (__mint_parent :: any).__fields()
    local self = (setmetatable(PooledDemo.__pool:Take(), PooledDemo) :: any) :: PooledDemoInternal
    for __key, __value in pairs(__mint_fields :: any) do (self :: any)[__key] = __value end
    local __mint_generation = rawget(self :: any, "__mintGeneration");
    self.maid = __mint_Maid.new() :: any
    PooledDemo.__plugin_init(self)
    if rawget(self :: any, "__mintGeneration") ~= __mint_generation or rawget(self :: any, "__destroyed") then return self end
    self:_init()
    if rawget(self :: any, "__mintGeneration") ~= __mint_generation or rawget(self :: any, "__destroyed") then return self end
    local __mint_ready_thread = task.spawn(function()
        if not __mint_Object.is(self) or rawget(self :: any, "__destroyed") then return end
        if rawget(self :: any, "__mintGeneration") ~= __mint_generation then return end
        PooledDemo.__plugin_ready(self)
        self:_ready()
    end)
    if rawget(self :: any, "__mintGeneration") == __mint_generation and not rawget(self :: any, "__destroyed") then rawset(self :: any, "__mintReadyThread", __mint_ready_thread) elseif coroutine.status(__mint_ready_thread) == "suspended" then task.cancel(__mint_ready_thread) end
    return self
end
function PooledDemo.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == PooledDemo or (type(mt) == "table" and mt.__parent == PooledDemo)
end
function PooledDemo.cast(obj: any): PooledDemo?
    if PooledDemo.is(obj) then return obj :: PooledDemo end
    return nil
end
-- schema fields from plugin template

PooledDemo.__pluginMarker = true
-- extra template for PooledDemo
type PooledDemoClass = { new: () -> PooledDemo, is: (obj: any) -> boolean, cast: (obj: any) -> PooledDemo?, Destroy: (self: PooledDemo) -> (), HasTag: (self: PooledDemo, tag: string) -> boolean, _init: (self: PooledDemo) -> (), _ready: (self: PooledDemo) -> (), _destroy: (self: PooledDemo) -> (), Read: (self: PooledDemo) -> number }
return PooledDemo :: PooledDemoClass
