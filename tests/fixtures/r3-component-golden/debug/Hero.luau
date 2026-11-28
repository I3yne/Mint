local __mint_component_0 = require("./Outer"); local __mint_Object = require("./Mint/Object"); local __mint_Schedule = require("./Mint/MintSchedule"); local __mint_Scheduler = require("./Mint/Scheduler"); __mint_Scheduler.configure(__mint_Schedule :: any); local __mint_Mint = require("./Mint/Mint"); __mint_Mint.configure(__mint_Schedule :: any); __mint_Mint.setLeakReporter(__mint_Scheduler.leakReport); local Hero = {} :: any; Hero.__index = Hero; Hero.__mint = true; Hero.Destroy = __mint_Object.Destroy; Hero.HasTag = __mint_Object.HasTag;

local function __def_trace() return {} end
function Hero.__on_PreStartup_0()
    print("host phase")
end
function Hero._init(self: HeroInternal)
    table.insert(self.trace, "host init")
end
function Hero._ready(self: HeroInternal)
    table.insert(self.trace, "host ready")
end
function Hero._destroy(self: HeroInternal) if rawget(self :: any, "__destroying") and (getmetatable(self :: any) :: any)._destroy ~= Hero._destroy then rawset(self :: any, "__parentDestroyCalled", true) end;
    table.insert(self.trace, "host destroy")
end
function Hero.Damage(self: HeroInternal)
    do local __mint_old = self.hp; self.hp -= 2; if self.hp ~= __mint_old then if rawget(self :: any, "__reactive_hp") then warn("[MINT2103] Mint: suppressed reentrant HpChanged") else self.HpChanged:Fire(self.hp, __mint_old) end end end
end
function Hero.__on_Heartbeat_1(self: HeroInternal, dt: number)
    table.insert(self.trace, "host tick")
end
-- [mint] generated
export type Hero = __mint_component_0.Outer & { trace: {string}, Destroy: (self: Hero) -> (), HasTag: (self: Hero, tag: string) -> boolean, _init: (self: Hero) -> (), _ready: (self: Hero) -> (), _destroy: (self: Hero) -> (), Damage: (self: Hero) -> () }
type HeroInternal = Hero & {  }
-- [mint:debug]
Hero.__debug = true
local __mint_component_batches: any = nil
function Hero.__fields(): any
    return { trace = __def_trace() }
end
function Hero.__scheduleJoin(self: HeroInternal)
    __mint_Mint.componentJoin(__mint_Scheduler, __mint_component_batches, self)
end
Hero.__methods = { _init = Hero._init, _ready = Hero._ready, _destroy = Hero._destroy, Damage = Hero.Damage, Destroy = Hero.Destroy, HasTag = Hero.HasTag }
__mint_Mint.use(Hero, __mint_component_0)
__mint_Mint.componentPhases(Hero, "Hero", { PreStartup = Hero.__on_PreStartup_0 })
__mint_component_batches = __mint_Mint.componentSchedule(Hero, __mint_Scheduler, true, "Hero", { Heartbeat = Hero.__on_Heartbeat_1 })
local __mint_host_destroy: any = rawget(Hero, "_destroy")
Hero._destroy = function(self: any)
    local root = not rawget(self, "__mintCompositionDestroy")
    if root then rawset(self, "__mintCompositionDestroy", true) end
    if __mint_host_destroy then __mint_host_destroy(self) end
    local parent = rawget(Hero, "__parent")
    local parent_destroy = if parent then rawget(parent, "_destroy") else nil
    if parent_destroy and not rawget(self, "__parentDestroyCalled") then parent_destroy(self); rawset(self, "__parentDestroyCalled", true) end
    if root then __mint_Mint.componentDestroyAll(Hero, self); rawset(self, "__mintCompositionDestroy", nil) end
end
if Hero.__methods then Hero.__methods._destroy = Hero._destroy end
function Hero.new(): Hero
    local self = (setmetatable(Hero.__fields(), Hero) :: any) :: HeroInternal
    __mint_Mint.componentFields(Hero, self)
    local __mint_signals = {  }
    __mint_Mint.componentSignals(Hero, self, __mint_signals);
    (self :: any).__signals = __mint_signals;
    -- [mint:debug]
    (self :: any).__creationTrace = debug.traceback("Mint instance created", 2)
    __mint_Mint.componentInit(Hero, self)
    self:_init()
    task.spawn(function()
        if not __mint_Object.is(self) or rawget(self :: any, "__destroyed") then return end
        __mint_Mint.componentJoin(__mint_Scheduler, __mint_component_batches, self)
        __mint_Mint.componentReady(Hero, self)
        self:_ready()
    end)
    return self
end
function Hero.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Hero or (type(mt) == "table" and mt.__parent == Hero)
end
function Hero.cast(obj: any): Hero?
    if Hero.is(obj) then return obj :: Hero end
    return nil
end
type HeroClass = { new: () -> Hero, is: (obj: any) -> boolean, cast: (obj: any) -> Hero?, Destroy: (self: Hero) -> (), HasTag: (self: Hero, tag: string) -> boolean, _init: (self: Hero) -> (), _ready: (self: Hero) -> (), _destroy: (self: Hero) -> (), Damage: (self: Hero) -> () }
-- [mint:explain]
do local g: any = _G; if type(g) == "table" then local facts = g.__mintFacts or {}; g.__mintFacts = facts; facts[debug.info(1, "s")] = {class="Hero",file="src/Hero.mint",side="shared",lines=21,parent=nil,fields={trace=""},methods={{"PreStartup","4","6"},{"_init","7","9"},{"_ready","10","12"},{"_destroy","13","15"},{"Damage","16","18"},{"Heartbeat","19","21","a","dt",""}}} end end
return Hero :: HeroClass
