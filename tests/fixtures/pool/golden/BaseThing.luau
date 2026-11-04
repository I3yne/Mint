--!strict
local __mint_Object = require(script.Parent.Mint.Object); local __mint_Maid = require(script.Parent.Mint.Maid); local __mint_Signal = require(script.Parent.Mint.Signal); local BaseThing = {} :: any; BaseThing.__index = BaseThing; BaseThing.__mint = true; BaseThing.Destroy = __mint_Object.Destroy; BaseThing.HasTag = __mint_Object.HasTag;

local function __def_Events() return {} end
function BaseThing._destroy(self: BaseThingInternal) if rawget(self :: any, "__destroying") and (getmetatable(self :: any) :: any)._destroy ~= BaseThing._destroy then rawset(self :: any, "__parentDestroyCalled", true) end;
    self.ParentValue += 1
    table.insert(self.Events, "parent")
end

function BaseThing.__on_Ping_0(self: BaseThingInternal, amount: number)
    self.ParentValue += amount
end
-- [mint] generated
export type BaseThing = { ParentValue: number, Events: {string}, Destroy: (self: BaseThing) -> (), HasTag: (self: BaseThing, tag: string) -> boolean, Ping: __mint_Signal.Signal<number>, _destroy: (self: BaseThing) -> () }
type BaseThingInternal = BaseThing & { maid: __mint_Maid.Maid }
function BaseThing.__fields(): any
    return { ParentValue = 3, Events = __def_Events(), Ping = __mint_Signal.new() }
end
function BaseThing.__readyHandlers(self: BaseThingInternal)
    local __mint_handler_generation = rawget(self :: any, "__mintGeneration")
    self.maid:Connect((self.Ping :: any), function(...) if not __mint_Object.is(self) or rawget(self :: any, "__destroyed") or rawget(self :: any, "__destroying") or rawget(self :: any, "__mintGeneration") ~= __mint_handler_generation then return end; BaseThing.__on_Ping_0(self, ...) end)
end
BaseThing.__methods = { _destroy = BaseThing._destroy, Destroy = BaseThing.Destroy, HasTag = BaseThing.HasTag }
function BaseThing.new(): BaseThing
    local self = (setmetatable(BaseThing.__fields(), BaseThing) :: any) :: BaseThingInternal
    (self :: any).__signals = { self.Ping :: any }
    self.maid = __mint_Maid.new() :: any
    task.spawn(function()
        if not __mint_Object.is(self) or rawget(self :: any, "__destroyed") then return end
        self.maid:Connect((self.Ping :: any), function(...) if not __mint_Object.is(self) or rawget(self :: any, "__destroyed") or rawget(self :: any, "__destroying") then return end; BaseThing.__on_Ping_0(self, ...) end)
    end)
    return self
end
function BaseThing.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == BaseThing or (type(mt) == "table" and mt.__parent == BaseThing)
end
function BaseThing.cast(obj: any): BaseThing?
    if BaseThing.is(obj) then return obj :: BaseThing end
    return nil
end
type BaseThingClass = { new: () -> BaseThing, is: (obj: any) -> boolean, cast: (obj: any) -> BaseThing?, Destroy: (self: BaseThing) -> (), HasTag: (self: BaseThing, tag: string) -> boolean, _destroy: (self: BaseThing) -> () }
return BaseThing :: BaseThingClass
