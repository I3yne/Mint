--!strict
local CollectionService = game:GetService("CollectionService"); local __mint_Pool = require(script.Parent.Mint.Pool); local ComponentService = require(script.Parent.Mint.ComponentService); local __mint_Object = require(script.Parent.Mint.Object); local __mint_Maid = require(script.Parent.Mint.Maid); local EnemyComponent = {} :: any; EnemyComponent.__index = EnemyComponent; EnemyComponent.__mint = true; EnemyComponent.Destroy = __mint_Object.Destroy; EnemyComponent.HasTag = __mint_Object.HasTag;



function EnemyComponent._init(self: EnemyComponentInternal, instance: Instance)
    self.Instance = instance
    self.maid:Add(function() instance:SetAttribute("Cleaned", true) end)
    if instance:GetAttribute("DelayInit") then task.wait(0.03) end
    if instance:GetAttribute("RemoveOnInit") then
        CollectionService:RemoveTag(instance, "Enemy")
    end
end

EnemyComponent.__pool = __mint_Pool.new(2)
function EnemyComponent.Destroy(self: any)
    if rawget(self, "__destroyed") then
        if EnemyComponent.__debug then warn("double Destroy on pooled EnemyComponent") end
        return
    end
    local __thread = rawget(self, "__mintReadyThread")
    if type(__thread) == "thread" and __thread ~= coroutine.running() and coroutine.status(__thread) == "suspended" then task.cancel(__thread) end
    __mint_Object.Destroy(self)
    if rawget(self, "__destroyed") then EnemyComponent.__pool:Put(self) end
end
-- [mint] generated
export type EnemyComponent = { Instance: Instance?, Destroy: (self: EnemyComponent) -> (), HasTag: (self: EnemyComponent, tag: string) -> boolean, _init: (self: EnemyComponent, instance: Instance) -> () }
type EnemyComponentInternal = EnemyComponent & { maid: __mint_Maid.Maid }
function EnemyComponent.new(instance: Instance): EnemyComponent
    local self = (setmetatable(EnemyComponent.__pool:Take(), EnemyComponent) :: any) :: EnemyComponentInternal
    self.Instance = nil
    local __mint_generation = rawget(self :: any, "__mintGeneration");
    self.maid = __mint_Maid.new() :: any
    self:_init(instance)
    if rawget(self :: any, "__mintGeneration") ~= __mint_generation or rawget(self :: any, "__destroyed") then return self end
    return self
end
function EnemyComponent.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == EnemyComponent or (type(mt) == "table" and mt.__parent == EnemyComponent)
end
function EnemyComponent.cast(obj: any): EnemyComponent?
    if EnemyComponent.is(obj) then return obj :: EnemyComponent end
    return nil
end
ComponentService.register(EnemyComponent, "Enemy", "EnemyComponent")

type EnemyComponentClass = { new: (instance: Instance) -> EnemyComponent, is: (obj: any) -> boolean, cast: (obj: any) -> EnemyComponent?, Destroy: (self: EnemyComponent) -> (), HasTag: (self: EnemyComponent, tag: string) -> boolean, _init: (self: EnemyComponent, instance: Instance) -> () }
return EnemyComponent :: EnemyComponentClass
