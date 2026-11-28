--!strict
local __mint_Object = require("./Mint/Object"); local Helper = {} :: any; Helper.__index = Helper; Helper.__mint = true; Helper.Destroy = __mint_Object.Destroy; Helper.HasTag = __mint_Object.HasTag;
local SCALE = 3
local function double(value: number): number
    return value * 2
end
local function __def_x() return double(SCALE) end
function Helper.Get(self: HelperInternal): number
    return self.x
end
-- [mint] generated
export type Helper = { x: number, Destroy: (self: Helper) -> (), HasTag: (self: Helper, tag: string) -> boolean, Get: (self: Helper) -> number }
type HelperInternal = Helper & {  }
-- [mint:debug]
Helper.__debug = true
function Helper.new(): Helper
    local self = (setmetatable({ x = __def_x() } :: any, Helper) :: any) :: HelperInternal
    -- [mint:debug]
    (self :: any).__creationTrace = debug.traceback("Mint instance created", 2)
    return self
end
function Helper.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Helper or (type(mt) == "table" and mt.__parent == Helper)
end
function Helper.cast(obj: any): Helper?
    if Helper.is(obj) then return obj :: Helper end
    return nil
end
type HelperClass = { new: () -> Helper, is: (obj: any) -> boolean, cast: (obj: any) -> Helper?, Destroy: (self: Helper) -> (), HasTag: (self: Helper, tag: string) -> boolean, Get: (self: Helper) -> number }
-- [mint:explain]
do local g: any = _G; if type(g) == "table" then local facts = g.__mintFacts or {}; g.__mintFacts = facts; facts[debug.info(1, "s")] = {class="Helper",file="src/Helper.mint",side="shared",lines=10,parent=nil,fields={x=""},methods={{"Get","8","10"}}} end end
return Helper :: HelperClass
