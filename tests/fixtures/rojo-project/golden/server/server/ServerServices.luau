--!strict
local DataStoreService = game:GetService("DataStoreService"); local ServerServices = {} :: any; ServerServices.__index = ServerServices;

local RunService = game:GetService("RunService");
function ServerServices.IsRunning(self: ServerServicesInternal): boolean
    return RunService:IsRunning()
end
function ServerServices.OpenStore(self: ServerServicesInternal)
    local store = DataStoreService:GetDataStore("MintTest")
    print(store)
end
-- [mint] generated
export type ServerServices = { IsRunning: (self: ServerServices) -> boolean, OpenStore: (self: ServerServices) -> () }
type ServerServicesInternal = ServerServices & {  }
function ServerServices.new(): ServerServices
    local self = (setmetatable({  } :: any, ServerServices) :: any) :: ServerServicesInternal
    return self
end
function ServerServices.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == ServerServices or (type(mt) == "table" and mt.__parent == ServerServices)
end
function ServerServices.cast(obj: any): ServerServices?
    if ServerServices.is(obj) then return obj :: ServerServices end
    return nil
end
type ServerServicesClass = { new: () -> ServerServices, is: (obj: any) -> boolean, cast: (obj: any) -> ServerServices?, IsRunning: (self: ServerServices) -> boolean, OpenStore: (self: ServerServices) -> () }
return ServerServices :: ServerServicesClass
