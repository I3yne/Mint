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
return __component
