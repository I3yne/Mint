local __component: any = {}; local __mint_Signal = require("./Mint/Signal"); 



local function __component_default_hp(self: any) return 100 end
function __component.__phase_0()
    print("inner phase")
end
function __component.Hit(self: any)
    do local __mint_old = self.hp; self.hp -= 1; if self.hp ~= __mint_old then if rawget(self :: any, "__reactive_hp") then warn("[MINT2103] Mint: suppressed reentrant HpChanged") else self.HpChanged:Fire(self.hp, __mint_old) end end end
end
function __component.Explode(self: any)
    error("component traceback probe")
end
function __component.__on_3(self: any, dt: number)
    table.insert(self.trace, "inner tick")
end
function __component._init(self: any)
    table.insert(self.trace, "inner init")
end
function __component._ready(self: any)
    table.insert(self.trace, "inner ready")
end
function __component._destroy(self: any)
    table.insert(self.trace, "inner destroy")
end

export type Inner = { hp: number, HpChanged: __mint_Signal.Signal<number, number>, Hit: (self: Inner) -> (), Explode: (self: Inner) -> () }
__component.__components = {  }
__component.__fields = function(self: any)
    self.hp = __component_default_hp(self)
    self.HpChanged = __mint_Signal.new()
end
__component.__signalNames = { "HpChanged" }
__component.__tags = { ["Vital"] = true, }
__component.__phases = { PreStartup = __component.__phase_0, }
__component.__scheduled = { Heartbeat = __component.__on_3, }
__component.__methods = { Hit = __component.Hit, Explode = __component.Explode, }
__component.__init = __component._init
__component.__ready = __component._ready
__component.__destroy = __component._destroy
-- [mint:explain]
do local g: any = _G; if type(g) == "table" then local facts = g.__mintFacts or {}; g.__mintFacts = facts; facts[debug.info(1, "s")] = {class="Inner",file="src/Inner.mint",side="shared",lines=26,parent=nil,fields={hp=""},methods={{"PreStartup","6","8"},{"Hit","9","11"},{"Explode","12","14"},{"Heartbeat","15","17","a","dt",""},{"_init","18","20"},{"_ready","21","23"},{"_destroy","24","26"}}} end end
return __component
