local __component: any = {}; 

function __component._destroy(self: any)
 print("component destroy")
end

export type Marker = {  }
__component.__components = {  }
__component.__fields = function(self: any)
end
__component.__signalNames = {  }
__component.__tags = { }
__component.__phases = { }
__component.__scheduled = { }
__component.__methods = { }
__component.__destroy = __component._destroy
-- [mint:explain]
do local g: any = _G; if type(g) == "table" then local facts = g.__mintFacts or {}; g.__mintFacts = facts; facts[debug.info(1, "s")] = {class="Marker",file="src/Marker.mint",side="shared",lines=5,parent=nil,fields={},methods={{"_destroy","3","5"}}} end end
return __component
