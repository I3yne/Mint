local __mint_interface_0 = require("./Damageable"); local __mint_Object = require("./Mint/Object"); local __mint_Signal = require("./Mint/Signal"); local __mint_Mint = require("./Mint/Mint"); local Hero = {} :: any; Hero.__index = Hero; Hero.__mint = true; Hero.Destroy = __mint_Object.Destroy; Hero.HasTag = __mint_Object.HasTag;


function Hero.Hit(self: HeroInternal, amount: number): boolean
 return amount > 0
end
-- [mint] generated
export type Hero = __mint_interface_0.Damageable & { Destroy: (self: Hero) -> (), HasTag: (self: Hero, tag: string) -> boolean, Died: __mint_Signal.Signal<string>, Hit: (self: Hero, amount: number) -> boolean }
type HeroInternal = Hero & {  }
-- [mint:debug]
Hero.__debug = true
function Hero.__fields(): any
    return { Died = __mint_Signal.new() }
end
Hero.__methods = { Hit = Hero.Hit, Destroy = Hero.Destroy, HasTag = Hero.HasTag }
__mint_Mint.implement(Hero, { ["Damageable"] = true })
function Hero.new(): Hero
    local self = (setmetatable(Hero.__fields(), Hero) :: any) :: HeroInternal
    (self :: any).__signals = { self.Died :: any }
    -- [mint:debug]
    (self :: any).__creationTrace = debug.traceback("Mint instance created", 2)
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
type HeroClass = { new: () -> Hero, is: (obj: any) -> boolean, cast: (obj: any) -> Hero?, Destroy: (self: Hero) -> (), HasTag: (self: Hero, tag: string) -> boolean, Hit: (self: Hero, amount: number) -> boolean }
-- [mint:explain]
do local g: any = _G; if type(g) == "table" then local facts = g.__mintFacts or {}; g.__mintFacts = facts; facts[debug.info(1, "s")] = {class="Hero",file="src/Hero.mint",side="shared",lines=6,parent=nil,fields={},methods={{"Hit","4","6"}}} end end
return Hero :: HeroClass
