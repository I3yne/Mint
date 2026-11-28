local __mint_component_0 = require("./Armor"); local __mint_parent = require("./Hero"); type __MintParent = __mint_parent.Hero; local __mint_Object = require("./Mint/Object"); local __mint_Mint = require("./Mint/Mint"); local Knight = {} :: any; Knight.__index = Knight; Knight.__parent = __mint_parent; for __k, __v in pairs((__mint_parent :: any).__methods) do Knight[__k] = __v end; Knight.__mint = true; Knight.Destroy = __mint_Object.Destroy; Knight.HasTag = __mint_Object.HasTag; Knight.__tags = (__mint_parent :: any).__tags;


function Knight.Special(self: KnightInternal): number
    return self.hp + self.armor
end
function Knight._destroy(self: KnightInternal) if rawget(self :: any, "__destroying") and (getmetatable(self :: any) :: any)._destroy ~= Knight._destroy then rawset(self :: any, "__parentDestroyCalled", true) end;
    table.insert(self.trace, "knight destroy")
    __mint_parent._destroy(self)
end
-- [mint] generated
export type Knight = __MintParent & __mint_component_0.Armor & { Special: (self: Knight) -> number, _destroy: (self: Knight) -> () }
type KnightInternal = Knight & {  }
-- [mint:debug]
Knight.__debug = true
__mint_Mint.use(Knight, __mint_component_0)
local __mint_host_destroy: any = rawget(Knight, "_destroy")
Knight._destroy = function(self: any)
    local root = not rawget(self, "__mintCompositionDestroy")
    if root then rawset(self, "__mintCompositionDestroy", true) end
    if __mint_host_destroy then __mint_host_destroy(self) end
    local parent = rawget(Knight, "__parent")
    local parent_destroy = if parent then rawget(parent, "_destroy") else nil
    if parent_destroy and not rawget(self, "__parentDestroyCalled") then parent_destroy(self); rawset(self, "__parentDestroyCalled", true) end
    if root then __mint_Mint.componentDestroyAll(Knight, self); rawset(self, "__mintCompositionDestroy", nil) end
end
if Knight.__methods then Knight.__methods._destroy = Knight._destroy end
function Knight.new(): Knight
    local __mint_fields = (__mint_parent :: any).__fields()
    local self = (setmetatable(__mint_fields, Knight) :: any) :: KnightInternal
    __mint_Mint.componentFields(Knight, self)
    local __mint_signals = {  }
    __mint_Mint.componentSignals(Knight, self, __mint_signals);
    (self :: any).__signals = __mint_signals;
    -- [mint:debug]
    (self :: any).__creationTrace = debug.traceback("Mint instance created", 2)
    __mint_Mint.componentInit(Knight, self)
    self:_init()
    task.spawn(function()
        if not __mint_Object.is(self) or rawget(self :: any, "__destroyed") then return end
        (__mint_parent :: any).__scheduleJoin(self)
        __mint_Mint.componentReady(Knight, self)
        self:_ready()
    end)
    return self
end
function Knight.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Knight or (type(mt) == "table" and mt.__parent == Knight)
end
function Knight.cast(obj: any): Knight?
    if Knight.is(obj) then return obj :: Knight end
    return nil
end
type KnightClass = { new: () -> Knight, is: (obj: any) -> boolean, cast: (obj: any) -> Knight?, Destroy: (self: Knight) -> (), HasTag: (self: Knight, tag: string) -> boolean, _init: (self: Knight) -> (), _ready: (self: Knight) -> (), Damage: (self: Knight) -> (), Special: (self: Knight) -> number, _destroy: (self: Knight) -> () }
-- [mint:explain]
do local g: any = _G; if type(g) == "table" then local facts = g.__mintFacts or {}; g.__mintFacts = facts; facts[debug.info(1, "s")] = {class="Knight",file="src/Knight.mint",side="shared",lines=10,parent="Hero",fields={},methods={{"Special","4","6"},{"_destroy","7","10"}}} end end
return Knight :: KnightClass
