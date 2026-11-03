--!strict
local Helper = {} :: any; Helper.__index = Helper;
local SCALE = 3
local function double(value: number): number
    return value * 2
end
local function __def_x() return double(SCALE) end
function Helper.Get(self: HelperInternal): number
    return self.x
end
-- [mint] generated
export type Helper = { x: number, Get: (self: Helper) -> number }
type HelperInternal = Helper & {  }
function Helper.new(): Helper
    local self = (setmetatable({ x = __def_x() } :: any, Helper) :: any) :: HelperInternal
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
type HelperClass = { new: () -> Helper, is: (obj: any) -> boolean, cast: (obj: any) -> Helper?, Get: (self: Helper) -> number }
return Helper :: HelperClass
