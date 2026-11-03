--!strict
local Defaults = {} :: any; Defaults.__index = Defaults;

function Defaults.Set(self: DefaultsInternal, __mint_arg_0: boolean?) if __mint_arg_0 == nil then __mint_arg_0 = false end; local value: boolean = __mint_arg_0 :: boolean
    self.enabled = value
end
-- [mint] generated
export type Defaults = { enabled: boolean, Set: (self: Defaults, value: boolean?) -> () }
type DefaultsInternal = Defaults & {  }
function Defaults.new(): Defaults
    local self = (setmetatable({ enabled = true } :: any, Defaults) :: any) :: DefaultsInternal
    return self
end
function Defaults.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Defaults or (type(mt) == "table" and mt.__parent == Defaults)
end
function Defaults.cast(obj: any): Defaults?
    if Defaults.is(obj) then return obj :: Defaults end
    return nil
end
type DefaultsClass = { new: () -> Defaults, is: (obj: any) -> boolean, cast: (obj: any) -> Defaults?, Set: (self: Defaults, value: boolean?) -> () }
return Defaults :: DefaultsClass
