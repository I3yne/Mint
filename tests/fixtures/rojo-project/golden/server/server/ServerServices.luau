--!strict
local DataStoreService = game:GetService("DataStoreService"); local __mint_Object = require(game:GetService("ReplicatedStorage").SharedContent.Mint.Object); local ServerServices = {} :: any; ServerServices.__index = ServerServices; ServerServices.__mint = true; ServerServices.Destroy = __mint_Object.Destroy; ServerServices.HasTag = __mint_Object.HasTag;

local RunService = game:GetService("RunService");
function ServerServices.IsRunning(self: ServerServicesInternal): boolean
    return RunService:IsRunning()
end
function ServerServices.OpenStore(self: ServerServicesInternal)
    local store = DataStoreService:GetDataStore("MintTest")
    print(store)
end
-- [mint] generated
export type ServerServices = { Destroy: (self: ServerServices) -> (), HasTag: (self: ServerServices, tag: string) -> boolean, IsRunning: (self: ServerServices) -> boolean, OpenStore: (self: ServerServices) -> () }
type ServerServicesInternal = ServerServices & {  }
-- [mint:debug]
ServerServices.__debug = true
function ServerServices.new(): ServerServices
    local self = (setmetatable({  } :: any, ServerServices) :: any) :: ServerServicesInternal
    -- [mint:debug]
    (self :: any).__creationTrace = debug.traceback("Mint instance created", 2)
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
type ServerServicesClass = { new: () -> ServerServices, is: (obj: any) -> boolean, cast: (obj: any) -> ServerServices?, Destroy: (self: ServerServices) -> (), HasTag: (self: ServerServices, tag: string) -> boolean, IsRunning: (self: ServerServices) -> boolean, OpenStore: (self: ServerServices) -> () }
-- [mint:explain]
do local g: any = _G; if type(g) == "table" then local facts = g.__mintFacts or {}; g.__mintFacts = facts; facts[debug.info(1, "s")] = {class="ServerServices",file="src/server/ServerServices.mint",side="server",lines=11,parent=nil,fields={},methods={{"IsRunning","5","7"},{"OpenStore","8","11"}}} end end
return ServerServices :: ServerServicesClass
