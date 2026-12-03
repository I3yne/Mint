--!strict
local __mint_Object = require(script.Parent.Parent.Mint.Object); local ServiceUser = {} :: any; ServiceUser.__index = ServiceUser; ServiceUser.__mint = true; ServiceUser.Destroy = __mint_Object.Destroy; ServiceUser.HasTag = __mint_Object.HasTag;
local Players = game:GetService("Players"); local RunService = game:GetService("RunService");
function ServiceUser.IsRunning(self: ServiceUserInternal): boolean
    return RunService:IsRunning()
end
-- [mint] generated
export type ServiceUser = { Destroy: (self: ServiceUser) -> (), HasTag: (self: ServiceUser, tag: string) -> boolean, IsRunning: (self: ServiceUser) -> boolean }
type ServiceUserInternal = ServiceUser & {  }
-- [mint:debug]
ServiceUser.__debug = true
function ServiceUser.new(): ServiceUser
    local self = (setmetatable({  } :: any, ServiceUser) :: any) :: ServiceUserInternal
    -- [mint:debug]
    (self :: any).__creationTrace = debug.traceback("Mint instance created", 2)
    return self
end
function ServiceUser.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == ServiceUser or (type(mt) == "table" and mt.__parent == ServiceUser)
end
function ServiceUser.cast(obj: any): ServiceUser?
    if ServiceUser.is(obj) then return obj :: ServiceUser end
    return nil
end
type ServiceUserClass = { new: () -> ServiceUser, is: (obj: any) -> boolean, cast: (obj: any) -> ServiceUser?, Destroy: (self: ServiceUser) -> (), HasTag: (self: ServiceUser, tag: string) -> boolean, IsRunning: (self: ServiceUser) -> boolean }
-- [mint:explain]
do local g: any = _G; if type(g) == "table" then local facts = g.__mintFacts or {}; g.__mintFacts = facts; facts[debug.info(1, "s")] = {class="ServiceUser",file="src/common/ServiceUser.mint",side="shared",lines=6,parent=nil,fields={},methods={{"IsRunning","4","6"}}} end end
return ServiceUser :: ServiceUserClass
