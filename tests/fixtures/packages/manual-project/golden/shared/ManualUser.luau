--!strict
local __mint_Object = require(script.Parent.Mint.Object); local ManualUser = {} :: any; ManualUser.__index = ManualUser; ManualUser.__mint = true; ManualUser.Destroy = __mint_Object.Destroy; ManualUser.HasTag = __mint_Object.HasTag;
local RunService = game:GetService("RunService");
function ManualUser.IsRunning(self: ManualUserInternal): boolean
    return RunService:IsRunning()
end
-- [mint] generated
export type ManualUser = { Destroy: (self: ManualUser) -> (), HasTag: (self: ManualUser, tag: string) -> boolean, IsRunning: (self: ManualUser) -> boolean }
type ManualUserInternal = ManualUser & {  }
-- [mint:debug]
ManualUser.__debug = true
function ManualUser.new(): ManualUser
    local self = (setmetatable({  } :: any, ManualUser) :: any) :: ManualUserInternal
    -- [mint:debug]
    (self :: any).__creationTrace = debug.traceback("Mint instance created", 2)
    return self
end
function ManualUser.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == ManualUser or (type(mt) == "table" and mt.__parent == ManualUser)
end
function ManualUser.cast(obj: any): ManualUser?
    if ManualUser.is(obj) then return obj :: ManualUser end
    return nil
end
type ManualUserClass = { new: () -> ManualUser, is: (obj: any) -> boolean, cast: (obj: any) -> ManualUser?, Destroy: (self: ManualUser) -> (), HasTag: (self: ManualUser, tag: string) -> boolean, IsRunning: (self: ManualUser) -> boolean }
-- [mint:explain]
do local g: any = _G; if type(g) == "table" then local facts = g.__mintFacts or {}; g.__mintFacts = facts; facts[debug.info(1, "s")] = {class="ManualUser",file="src/ManualUser.mint",side="shared",lines=6,parent=nil,fields={},methods={{"IsRunning","4","6"}}} end end
return ManualUser :: ManualUserClass
