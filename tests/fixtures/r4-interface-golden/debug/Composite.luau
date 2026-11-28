local __mint_component_0 = require("./Layer"); local __mint_interface_0 = require("./Damageable"); local __mint_Object = require("./Mint/Object"); local __mint_Signal = require("./Mint/Signal"); local __mint_Mint = require("./Mint/Mint"); local Composite = {} :: any; Composite.__index = Composite; Composite.__mint = true; Composite.Destroy = __mint_Object.Destroy; Composite.HasTag = __mint_Object.HasTag;


function Composite.Hit(self: CompositeInternal, amount: number): boolean
 return amount > 0
end
-- [mint] generated
export type Composite = __mint_component_0.Layer & __mint_interface_0.Damageable & { Destroy: (self: Composite) -> (), HasTag: (self: Composite, tag: string) -> boolean, Died: __mint_Signal.Signal<string>, Hit: (self: Composite, amount: number) -> boolean }
type CompositeInternal = Composite & {  }
-- [mint:debug]
Composite.__debug = true
function Composite.__fields(): any
    return { Died = __mint_Signal.new() }
end
Composite.__methods = { Hit = Composite.Hit, Destroy = Composite.Destroy, HasTag = Composite.HasTag }
__mint_Mint.use(Composite, __mint_component_0)
__mint_Mint.implement(Composite, { ["Damageable"] = true })
local __mint_host_destroy: any = nil
Composite._destroy = function(self: any)
    local root = not rawget(self, "__mintCompositionDestroy")
    if root then rawset(self, "__mintCompositionDestroy", true) end
    if __mint_host_destroy then __mint_host_destroy(self) end
    local parent = rawget(Composite, "__parent")
    local parent_destroy = if parent then rawget(parent, "_destroy") else nil
    if parent_destroy and not rawget(self, "__parentDestroyCalled") then parent_destroy(self); rawset(self, "__parentDestroyCalled", true) end
    if root then __mint_Mint.componentDestroyAll(Composite, self); rawset(self, "__mintCompositionDestroy", nil) end
end
if Composite.__methods then Composite.__methods._destroy = Composite._destroy end
function Composite.new(): Composite
    local self = (setmetatable(Composite.__fields(), Composite) :: any) :: CompositeInternal
    __mint_Mint.componentFields(Composite, self)
    local __mint_signals = { self.Died :: any }
    __mint_Mint.componentSignals(Composite, self, __mint_signals);
    (self :: any).__signals = __mint_signals;
    -- [mint:debug]
    (self :: any).__creationTrace = debug.traceback("Mint instance created", 2)
    __mint_Mint.componentInit(Composite, self)
    task.spawn(function()
        if not __mint_Object.is(self) or rawget(self :: any, "__destroyed") then return end
        __mint_Mint.componentReady(Composite, self)
    end)
    return self
end
function Composite.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Composite or (type(mt) == "table" and mt.__parent == Composite)
end
function Composite.cast(obj: any): Composite?
    if Composite.is(obj) then return obj :: Composite end
    return nil
end
type CompositeClass = { new: () -> Composite, is: (obj: any) -> boolean, cast: (obj: any) -> Composite?, Destroy: (self: Composite) -> (), HasTag: (self: Composite, tag: string) -> boolean, Hit: (self: Composite, amount: number) -> boolean }
-- [mint:explain]
do local g: any = _G; if type(g) == "table" then local facts = g.__mintFacts or {}; g.__mintFacts = facts; facts[debug.info(1, "s")] = {class="Composite",file="src/Composite.mint",side="shared",lines=6,parent=nil,fields={},methods={{"Hit","4","6"}}} end end
return Composite :: CompositeClass
