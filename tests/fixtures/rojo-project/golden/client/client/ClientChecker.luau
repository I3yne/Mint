--!strict
local ScoreCard = require(game:GetService("ReplicatedStorage").SharedContent.common.ScoreCard); type ScoreCard = ScoreCard.ScoreCard; local __mint_Object = require(game:GetService("ReplicatedStorage").SharedContent.Mint.Object); local ClientChecker = {} :: any; ClientChecker.__index = ClientChecker; ClientChecker.__mint = true; ClientChecker.Destroy = __mint_Object.Destroy; ClientChecker.HasTag = __mint_Object.HasTag;

function ClientChecker.Check(self: ClientCheckerInternal, value: any): boolean
    return ScoreCard.is(value)
end
-- [mint] generated
export type ClientChecker = { Destroy: (self: ClientChecker) -> (), HasTag: (self: ClientChecker, tag: string) -> boolean, Check: (self: ClientChecker, value: any) -> boolean }
type ClientCheckerInternal = ClientChecker & {  }
-- [mint:debug]
ClientChecker.__debug = true
function ClientChecker.new(): ClientChecker
    local self = (setmetatable({  } :: any, ClientChecker) :: any) :: ClientCheckerInternal
    -- [mint:debug]
    (self :: any).__creationTrace = debug.traceback("Mint instance created", 2)
    return self
end
function ClientChecker.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == ClientChecker or (type(mt) == "table" and mt.__parent == ClientChecker)
end
function ClientChecker.cast(obj: any): ClientChecker?
    if ClientChecker.is(obj) then return obj :: ClientChecker end
    return nil
end
type ClientCheckerClass = { new: () -> ClientChecker, is: (obj: any) -> boolean, cast: (obj: any) -> ClientChecker?, Destroy: (self: ClientChecker) -> (), HasTag: (self: ClientChecker, tag: string) -> boolean, Check: (self: ClientChecker, value: any) -> boolean }
-- [mint:explain]
do local g: any = _G; if type(g) == "table" then local facts = g.__mintFacts or {}; g.__mintFacts = facts; facts[debug.info(1, "s")] = {class="ClientChecker",file="src/client/ClientChecker.mint",side="client",lines=6,parent=nil,fields={},methods={{"Check","4","6","a","value","any"}}} end end
return ClientChecker :: ClientCheckerClass
