--!strict
local SharedHelper = require(script.Parent.Mint.SharedHelper); local __mint_Object = require(script.Parent.Mint.Object); local __mint_Maid = require(script.Parent.Mint.Maid); local Demo = {} :: any; Demo.__index = Demo; Demo.__mint = true; Demo.Destroy = __mint_Object.Destroy; Demo.HasTag = __mint_Object.HasTag;



function Demo._init(self: DemoInternal)
    assert(self.Added == 7)
    table.insert(self.Order, "user:init")
end
function Demo._ready(self: DemoInternal)
    table.insert(self.Order, "user:ready")
end
function Demo._destroy(self: DemoInternal) if rawget(self :: any, "__destroying") and (getmetatable(self :: any) :: any)._destroy ~= Demo._destroy then rawset(self :: any, "__parentDestroyCalled", true) end;
    table.insert(self.Order, "user:destroy")
end
function Demo.Read(self: DemoInternal): number
    return self.Added + self.Value
end

function Demo.__plugin_init(self: any)
    do
self.Order = { "alpha:init" }

    end
    do
self.Added = SharedHelper.value()
table.insert(self.Order, "beta:init")
self.maid:Add(function() table.insert(self.Order, "maid:clean") end)

    end
end

function Demo.__plugin_ready(self: any)
    do
table.insert(self.Order, "alpha:ready")

    end
    do
table.insert(self.Order, "beta:ready")

    end
end

function Demo.__plugin_destroy(self: any)
    do
table.insert(self.Order, "beta:destroy")

    end
    do
table.insert(self.Order, "alpha:destroy")

    end
end

function Demo.Destroy(self: any)
    if rawget(self, "__destroyed") or rawget(self, "__destroying") or rawget(self, "__mintPluginDestroying") then return end
    rawset(self, "__mintPluginDestroying", true)
    Demo.__plugin_destroy(self)
    rawset(self, "__mintPluginDestroying", nil)
    __mint_Object.Destroy(self)
end
-- [mint] generated
export type Demo = { Value: number, Order: {string}, Added: number, Destroy: (self: Demo) -> (), HasTag: (self: Demo, tag: string) -> boolean, _init: (self: Demo) -> (), _ready: (self: Demo) -> (), _destroy: (self: Demo) -> (), Read: (self: Demo) -> number }
type DemoInternal = Demo & { maid: __mint_Maid.Maid }
function Demo.__fields(): any
    return { Value = 1, Order = nil, Added = nil }
end
Demo.__methods = { _init = Demo._init, _ready = Demo._ready, _destroy = Demo._destroy, Read = Demo.Read, Destroy = Demo.Destroy, HasTag = Demo.HasTag }
function Demo.new(): Demo
    local self = (setmetatable(Demo.__fields(), Demo) :: any) :: DemoInternal
    self.maid = __mint_Maid.new() :: any
    Demo.__plugin_init(self)
    if rawget(self :: any, "__destroyed") then return self end
    self:_init()
    task.spawn(function()
        if not __mint_Object.is(self) or rawget(self :: any, "__destroyed") then return end
        Demo.__plugin_ready(self)
        self:_ready()
    end)
    return self
end
function Demo.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Demo or (type(mt) == "table" and mt.__parent == Demo)
end
function Demo.cast(obj: any): Demo?
    if Demo.is(obj) then return obj :: Demo end
    return nil
end
-- schema fields from plugin template
-- Value
-- Order
-- Added

Demo.__pluginMarker = true
-- class annotation: "Boss"
-- annotated field: Value "health"
-- annotated method: Read "reads"
-- extra template for Demo
type DemoClass = { new: () -> Demo, is: (obj: any) -> boolean, cast: (obj: any) -> Demo?, Destroy: (self: Demo) -> (), HasTag: (self: Demo, tag: string) -> boolean, _init: (self: Demo) -> (), _ready: (self: Demo) -> (), _destroy: (self: Demo) -> (), Read: (self: Demo) -> number }
return Demo :: DemoClass
