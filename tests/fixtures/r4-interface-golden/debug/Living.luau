local __component: any = {}; 




export type Living = {  }
__component.__components = {  }
__component.__fields = function(self: any)
end
__component.__signalNames = {  }
__component.__tags = { }
__component.__phases = { }
__component.__scheduled = { }
__component.__methods = { }
-- [mint:explain]
do local g: any = _G; if type(g) == "table" then local facts = g.__mintFacts or {}; g.__mintFacts = facts; facts[debug.info(1, "s")] = {class="Living",file="src/Living.mint",side="shared",lines=4,parent=nil,fields={},methods={}} end end
return __component
