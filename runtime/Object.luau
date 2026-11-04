--!strict
-- Base behavior copied into generated class method tables.
local Object = { __name = "Object", __mint = true }
Object.__index = Object

function Object.is(value: any): boolean
    if type(value) ~= "table" then return false end
    local class = getmetatable(value)
    return type(class) == "table" and class.__mint == true
end

function Object.cast(value: any): any?
    return if Object.is(value) then value else nil
end

function Object.Destroy(self: any)
    if rawget(self, "__destroyed") then return end
    local class = getmetatable(self) :: any
    local hook = if type(class) == "table" then rawget(class, "_destroy") else nil
    if hook then hook(self) end
    local parent = if type(class) == "table" then rawget(class, "__parent") else nil
    local parentHook = if type(parent) == "table" then rawget(parent, "_destroy") else nil
    if parentHook and parentHook ~= hook then parentHook(self) end
    local unregister = rawget(self, "__unregister")
    if unregister then unregister(self) end
    local signals = rawget(self, "__signals")
    if signals then for _, signal in signals do signal:Destroy() end end
    local maid = rawget(self, "maid")
    if maid then maid:Clean() end
    self.__destroyed = true
    if type(class) == "table" and rawget(class, "__debug") then
        local trace = rawget(self, "__creationTrace") or "creation traceback unavailable"
        table.clear(self)
        setmetatable(self, {
            __index = function() error("use after Destroy\n" .. trace, 2) end,
            __newindex = function() error("use after Destroy\n" .. trace, 2) end,
        })
    end
end

Object.__methods = { Destroy = Object.Destroy }
return Object
