local Inventory = require("./Inventory"); type Inventory = Inventory.Inventory; local __mint_Object = require("./Mint/Object"); local __mint_Maid = require("./Mint/Maid"); local __mint_Signal = require("./Mint/Signal"); local Hero = {} :: any; Hero.__index = Hero; Hero.__mint = true; Hero.Destroy = __mint_Object.Destroy; Hero.HasTag = __mint_Object.HasTag;
local function __def_inventory() return Inventory.new() end

function Hero.__on_Ping_0(self: HeroInternal)
 print("ping")
end
function Hero._destroy(self: HeroInternal) if rawget(self :: any, "__destroying") and (getmetatable(self :: any) :: any)._destroy ~= Hero._destroy then rawset(self :: any, "__parentDestroyCalled", true) end;
 print("host destroy")
end
-- [mint] generated
export type Hero = { inventory: Inventory, Destroy: (self: Hero) -> (), HasTag: (self: Hero, tag: string) -> boolean, Ping: __mint_Signal.Signal<>, _destroy: (self: Hero) -> (), Add: (self: Hero, item: string, count: number?) -> number }
type HeroInternal = Hero & { maid: __mint_Maid.Maid }
-- [mint:debug]
Hero.__debug = true
function Hero.Add(self: HeroInternal, item: string, count: number?): number
    return self.inventory:Add(item, count)
end
Hero.__ownedFields = { "inventory" }
function Hero.__fields(): any
    return { inventory = __def_inventory(), Ping = __mint_Signal.new() }
end
function Hero.__readyHandlers(self: HeroInternal)
    self.maid:Connect((self.Ping :: any), function(...) if not __mint_Object.is(self) or rawget(self :: any, "__destroyed") or rawget(self :: any, "__destroying") then return end; Hero.__on_Ping_0(self, ...) end)
end
Hero.__methods = { _destroy = Hero._destroy, Add = Hero.Add, Destroy = Hero.Destroy, HasTag = Hero.HasTag }
function Hero.new(): Hero
    local self = (setmetatable(Hero.__fields(), Hero) :: any) :: HeroInternal
    (self :: any).__signals = { self.Ping :: any }
    self.maid = __mint_Maid.new() :: any
    -- [mint:debug]
    (self :: any).__creationTrace = debug.traceback("Mint instance created", 2)
    task.spawn(function()
        if not __mint_Object.is(self) or rawget(self :: any, "__destroyed") then return end
        self.maid:Connect((self.Ping :: any), function(...) if not __mint_Object.is(self) or rawget(self :: any, "__destroyed") or rawget(self :: any, "__destroying") then return end; Hero.__on_Ping_0(self, ...) end)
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
type HeroClass = { new: () -> Hero, is: (obj: any) -> boolean, cast: (obj: any) -> Hero?, Destroy: (self: Hero) -> (), HasTag: (self: Hero, tag: string) -> boolean, _destroy: (self: Hero) -> (), Add: (self: Hero, item: string, count: number?) -> number }
-- [mint:explain]
do local g: any = _G; if type(g) == "table" then local facts = g.__mintFacts or {}; g.__mintFacts = facts; facts[debug.info(1, "s")] = {class="Hero",file="src/Hero.mint",side="shared",lines=9,parent=nil,fields={inventory=""},methods={{"Ping","4","6"},{"_destroy","7","9"}}} end end
return Hero :: HeroClass
