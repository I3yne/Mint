local __component: any = {}; local __mint_component_0 = require("./Inner"); 



function __component.__phase_0()
    print("outer phase")
end
function __component.Read(self: any): number
    return self.hp
end
function __component.__on_2(self: any, dt: number)
    table.insert(self.trace, "outer tick")
end
function __component._init(self: any)
    table.insert(self.trace, "outer init")
end
function __component._ready(self: any)
    table.insert(self.trace, "outer ready")
end
function __component._destroy(self: any)
    table.insert(self.trace, "outer destroy")
end

export type Outer = __mint_component_0.Inner & { Read: (self: Outer) -> number }
__component.__components = { __mint_component_0 }
__component.__fields = function(self: any)
end
__component.__signalNames = {  }
__component.__tags = { }
__component.__phases = { PreStartup = __component.__phase_0, }
__component.__scheduled = { Heartbeat = __component.__on_2, }
__component.__methods = { Read = __component.Read, }
__component.__init = __component._init
__component.__ready = __component._ready
__component.__destroy = __component._destroy
-- [mint:explain]
do local g: any = _G; if type(g) == "table" then local facts = g.__mintFacts or {}; g.__mintFacts = facts; facts[debug.info(1, "s")] = {class="Outer",file="src/Outer.mint",side="shared",lines=22,parent=nil,fields={},methods={{"PreStartup","5","7"},{"Read","8","10"},{"Heartbeat","11","13","a","dt",""},{"_init","14","16"},{"_ready","17","19"},{"_destroy","20","22"}}} end end
return __component
