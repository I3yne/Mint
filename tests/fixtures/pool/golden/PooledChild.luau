--!strict
local __mint_Pool = require(script.Parent.Mint.Pool); local __mint_parent = require(script.Parent.BaseThing); type __MintParent = __mint_parent.BaseThing; local __mint_Object = require(script.Parent.Mint.Object); local __mint_Maid = require(script.Parent.Mint.Maid); local PooledChild = {} :: any; PooledChild.__index = PooledChild; PooledChild.__parent = __mint_parent; for __k, __v in pairs((__mint_parent :: any).__methods) do PooledChild[__k] = __v end; PooledChild.__mint = true; PooledChild.Destroy = __mint_Object.Destroy; PooledChild.HasTag = __mint_Object.HasTag; PooledChild.__tags = (__mint_parent :: any).__tags;



function PooledChild._init(self: PooledChildInternal)
    self.maid:Add(function() table.insert(self.Events, "clean") end)
end
function PooledChild._destroy(self: PooledChildInternal) if rawget(self :: any, "__destroying") and (getmetatable(self :: any) :: any)._destroy ~= PooledChild._destroy then rawset(self :: any, "__parentDestroyCalled", true) end;
    self:Destroy()
    table.insert(self.Events, "child")
    __mint_parent._destroy(self)
end

PooledChild.__pool = __mint_Pool.new(0)
function PooledChild.Destroy(self: any)
    if rawget(self, "__destroyed") then
        if PooledChild.__debug then warn("double Destroy on pooled PooledChild") end
        return
    end
    local __thread = rawget(self, "__mintReadyThread")
    if type(__thread) == "thread" and __thread ~= coroutine.running() and coroutine.status(__thread) == "suspended" then task.cancel(__thread) end
    __mint_Object.Destroy(self)
    if rawget(self, "__destroyed") then PooledChild.__pool:Put(self) end
end
-- [mint] generated
export type PooledChild = __MintParent & { ChildValue: number, _init: (self: PooledChild) -> (), _destroy: (self: PooledChild) -> () }
type PooledChildInternal = PooledChild & { maid: __mint_Maid.Maid }
function PooledChild.new(): PooledChild
    local __mint_fields = (__mint_parent :: any).__fields()
    __mint_fields.ChildValue = 4
    local self = (setmetatable(PooledChild.__pool:Take(), PooledChild) :: any) :: PooledChildInternal
    for __key, __value in pairs(__mint_fields :: any) do (self :: any)[__key] = __value end
    local __mint_generation = rawget(self :: any, "__mintGeneration");
    (self :: any).__signals = { self.Ping :: any }
    self.maid = __mint_Maid.new() :: any
    self:_init()
    if rawget(self :: any, "__mintGeneration") ~= __mint_generation or rawget(self :: any, "__destroyed") then return self end
    local __mint_ready_thread = task.spawn(function()
        if not __mint_Object.is(self) or rawget(self :: any, "__destroyed") then return end
        if rawget(self :: any, "__mintGeneration") ~= __mint_generation then return end
        (__mint_parent :: any).__readyHandlers(self)
    end)
    if rawget(self :: any, "__mintGeneration") == __mint_generation and not rawget(self :: any, "__destroyed") then rawset(self :: any, "__mintReadyThread", __mint_ready_thread) elseif coroutine.status(__mint_ready_thread) == "suspended" then task.cancel(__mint_ready_thread) end
    return self
end
function PooledChild.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == PooledChild or (type(mt) == "table" and mt.__parent == PooledChild)
end
function PooledChild.cast(obj: any): PooledChild?
    if PooledChild.is(obj) then return obj :: PooledChild end
    return nil
end
type PooledChildClass = { new: () -> PooledChild, is: (obj: any) -> boolean, cast: (obj: any) -> PooledChild?, Destroy: (self: PooledChild) -> (), HasTag: (self: PooledChild, tag: string) -> boolean, _init: (self: PooledChild) -> (), _destroy: (self: PooledChild) -> () }
return PooledChild :: PooledChildClass
