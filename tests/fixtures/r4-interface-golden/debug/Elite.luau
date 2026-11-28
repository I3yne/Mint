local __mint_parent = require("./Composite"); type __MintParent = __mint_parent.Composite; local __mint_Object = require("./Mint/Object"); local __mint_Mint = require("./Mint/Mint"); local Elite = {} :: any; Elite.__index = Elite; Elite.__parent = __mint_parent; for __k, __v in pairs((__mint_parent :: any).__methods) do Elite[__k] = __v end; Elite.__mint = true; Elite.Destroy = __mint_Object.Destroy; Elite.HasTag = __mint_Object.HasTag; Elite.__tags = (__mint_parent :: any).__tags;

-- [mint] generated
export type Elite = __MintParent & {  }
type EliteInternal = Elite & {  }
-- [mint:debug]
Elite.__debug = true
__mint_Mint.implement(Elite, {  })
local __mint_host_destroy: any = nil
Elite._destroy = function(self: any)
    local root = not rawget(self, "__mintCompositionDestroy")
    if root then rawset(self, "__mintCompositionDestroy", true) end
    if __mint_host_destroy then __mint_host_destroy(self) end
    local parent = rawget(Elite, "__parent")
    local parent_destroy = if parent then rawget(parent, "_destroy") else nil
    if parent_destroy and not rawget(self, "__parentDestroyCalled") then parent_destroy(self); rawset(self, "__parentDestroyCalled", true) end
    if root then __mint_Mint.componentDestroyAll(Elite, self); rawset(self, "__mintCompositionDestroy", nil) end
end
if Elite.__methods then Elite.__methods._destroy = Elite._destroy end
function Elite.new(): Elite
    local __mint_fields = (__mint_parent :: any).__fields()
    local self = (setmetatable(__mint_fields, Elite) :: any) :: EliteInternal
    __mint_Mint.componentFields(Elite, self)
    local __mint_signals = { self.Died :: any }
    __mint_Mint.componentSignals(Elite, self, __mint_signals);
    (self :: any).__signals = __mint_signals;
    -- [mint:debug]
    (self :: any).__creationTrace = debug.traceback("Mint instance created", 2)
    __mint_Mint.componentInit(Elite, self)
    task.spawn(function()
        if not __mint_Object.is(self) or rawget(self :: any, "__destroyed") then return end
        __mint_Mint.componentReady(Elite, self)
    end)
    return self
end
function Elite.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Elite or (type(mt) == "table" and mt.__parent == Elite)
end
function Elite.cast(obj: any): Elite?
    if Elite.is(obj) then return obj :: Elite end
    return nil
end
type EliteClass = { new: () -> Elite, is: (obj: any) -> boolean, cast: (obj: any) -> Elite?, Destroy: (self: Elite) -> (), HasTag: (self: Elite, tag: string) -> boolean, Hit: (self: Elite, amount: number) -> boolean }
-- [mint:explain]
do local g: any = _G; if type(g) == "table" then local facts = g.__mintFacts or {}; g.__mintFacts = facts; facts[debug.info(1, "s")] = {class="Elite",file="src/Elite.mint",side="shared",lines=2,parent="Composite",fields={},methods={}} end end
return Elite :: EliteClass
