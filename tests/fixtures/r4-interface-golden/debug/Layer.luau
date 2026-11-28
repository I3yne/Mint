local __component: any = {}; local __mint_component_0 = require("./Living"); 



export type Layer = __mint_component_0.Living & {  }
__component.__components = { __mint_component_0 }
__component.__fields = function(self: any)
end
__component.__signalNames = {  }
__component.__tags = { }
__component.__phases = { }
__component.__scheduled = { }
__component.__methods = { }
-- [mint:explain]
do local g: any = _G; if type(g) == "table" then local facts = g.__mintFacts or {}; g.__mintFacts = facts; facts[debug.info(1, "s")] = {class="Layer",file="src/Layer.mint",side="shared",lines=3,parent=nil,fields={},methods={}} end end
return __component
