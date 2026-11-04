--!strict
local SharedHelper = require(script.Parent.Mint.SharedHelper); local __mint_parent = require(script.Parent.Demo); type __MintParent = __mint_parent.Demo; local __mint_Object = require(script.Parent.Mint.Object); local __mint_Maid = require(script.Parent.Mint.Maid); local Child = {} :: any; Child.__index = Child; Child.__parent = __mint_parent; for __k, __v in pairs((__mint_parent :: any).__methods) do Child[__k] = __v end; Child.__mint = true; Child.Destroy = __mint_Object.Destroy; Child.HasTag = __mint_Object.HasTag; Child.__tags = (__mint_parent :: any).__tags;


function Child.__plugin_init(self: any)
    do
self.Order = { "alpha:init" }

    end
    do
self.Added = SharedHelper.value()
table.insert(self.Order, "beta:init")
self.maid:Add(function() table.insert(self.Order, "maid:clean") end)

    end
end

function Child.__plugin_ready(self: any)
    do
table.insert(self.Order, "alpha:ready")

    end
    do
table.insert(self.Order, "beta:ready")

    end
end

function Child.__plugin_destroy(self: any)
    do
table.insert(self.Order, "beta:destroy")

    end
    do
table.insert(self.Order, "alpha:destroy")

    end
end

function Child.Destroy(self: any)
    if rawget(self, "__destroyed") or rawget(self, "__destroying") or rawget(self, "__mintPluginDestroying") then return end
    rawset(self, "__mintPluginDestroying", true)
    Child.__plugin_destroy(self)
    rawset(self, "__mintPluginDestroying", nil)
    __mint_Object.Destroy(self)
end
-- [mint] generated
export type Child = __MintParent & {  }
type ChildInternal = Child & { maid: __mint_Maid.Maid }
function Child.new(): Child
    local __mint_fields = (__mint_parent :: any).__fields()
    local self = (setmetatable(__mint_fields, Child) :: any) :: ChildInternal
    self.maid = __mint_Maid.new() :: any
    Child.__plugin_init(self)
    if rawget(self :: any, "__destroyed") then return self end
    self:_init()
    task.spawn(function()
        if not __mint_Object.is(self) or rawget(self :: any, "__destroyed") then return end
        Child.__plugin_ready(self)
        self:_ready()
    end)
    return self
end
function Child.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Child or (type(mt) == "table" and mt.__parent == Child)
end
function Child.cast(obj: any): Child?
    if Child.is(obj) then return obj :: Child end
    return nil
end
-- schema fields from plugin template

Child.__pluginMarker = true
-- extra template for Child
type ChildClass = { new: () -> Child, is: (obj: any) -> boolean, cast: (obj: any) -> Child?, Destroy: (self: Child) -> (), HasTag: (self: Child, tag: string) -> boolean, _init: (self: Child) -> (), _ready: (self: Child) -> (), _destroy: (self: Child) -> (), Read: (self: Child) -> number }
return Child :: ChildClass
