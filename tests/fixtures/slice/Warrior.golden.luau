--!strict
local __mint_Object = require(script.Parent.Mint.Object); local Warrior = {} :: any; Warrior.__index = Warrior; Warrior.__mint = true; Warrior.Destroy = __mint_Object.Destroy; Warrior.HasTag = __mint_Object.HasTag; local BonusHeal = nil :: any;
Warrior.count = 0
Warrior.hidden = 1
Warrior.initial = Warrior.count + Warrior.hidden



local function __def_bonus() return math.abs(-3) end
function Warrior._init(self: WarriorInternal, start: number)
    self.hp = start
end
function Warrior.Heal(self: WarriorInternal, __mint_arg_0: number?) if __mint_arg_0 == nil then __mint_arg_0 = 5 end; local amount: number = __mint_arg_0 :: number
    self.hp += amount
end
function Warrior.SetEnabled(self: WarriorInternal, __mint_arg_0: boolean?) if __mint_arg_0 == nil then __mint_arg_0 = true end; local value: boolean = __mint_arg_0 :: boolean
    self.enabled = value
end
function BonusHeal(self: WarriorInternal)
    self.hp += 5
end
function Warrior.BumpCount()
    Warrior.count += Warrior.hidden
end
function Warrior.Damage(self: WarriorInternal, amount: number)
    self.hp -= amount
    BonusHeal(self)
end
-- [mint] generated
export type Warrior = { hp: number, enabled: boolean, bonus: number, Destroy: (self: Warrior) -> (), HasTag: (self: Warrior, tag: string) -> boolean, _init: (self: Warrior, start: number) -> (), Heal: (self: Warrior, amount: number?) -> (), SetEnabled: (self: Warrior, value: boolean?) -> (), Damage: (self: Warrior, amount: number) -> () }
type WarriorInternal = Warrior & { secret: number }
-- [mint:debug]
Warrior.__debug = true
function Warrior.new(start: number): Warrior
    local self = (setmetatable({ hp = 100, secret = 2, enabled = true, bonus = __def_bonus() } :: any, Warrior) :: any) :: WarriorInternal
    -- [mint:debug]
    (self :: any).__creationTrace = debug.traceback("Mint instance created", 2)
    self:_init(start)
    return self
end
function Warrior.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Warrior or (type(mt) == "table" and mt.__parent == Warrior)
end
function Warrior.cast(obj: any): Warrior?
    if Warrior.is(obj) then return obj :: Warrior end
    return nil
end
type WarriorClass = { new: (start: number) -> Warrior, is: (obj: any) -> boolean, cast: (obj: any) -> Warrior?, Destroy: (self: Warrior) -> (), HasTag: (self: Warrior, tag: string) -> boolean, count: number, initial: number, _init: (self: Warrior, start: number) -> (), Heal: (self: Warrior, amount: number?) -> (), SetEnabled: (self: Warrior, value: boolean?) -> (), Damage: (self: Warrior, amount: number) -> (), BumpCount: () -> () }
-- [mint:explain]
do local g: any = _G; if type(g) == "table" then local facts = g.__mintFacts or {}; g.__mintFacts = facts; facts[debug.info(1, "s")] = {class="Warrior",file="src/Warrior.mint",side="shared",lines=28,parent=nil,fields={bonus="",count="",enabled="",hidden="",hp="",initial="",secret=""},methods={{"_init","10","12"},{"Heal","13","15"},{"SetEnabled","16","18"},{"BonusHeal","19","21"},{"BumpCount","22","24"},{"Damage","25","28"}}} end end
return Warrior :: WarriorClass
