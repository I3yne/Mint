--!strict
local Initialised = {} :: any; Initialised.__index = Initialised;

function Initialised._init(self: InitialisedInternal, valueIn: number)
    self.value = valueIn
end
function Initialised.Get(self: InitialisedInternal): number
    return self.value
end
-- [mint] generated
export type Initialised = { value: number, _init: (self: Initialised, valueIn: number) -> (), Get: (self: Initialised) -> number }
type InitialisedInternal = Initialised & {  }
function Initialised.new(valueIn: number): Initialised
    local self = (setmetatable({ value = nil } :: any, Initialised) :: any) :: InitialisedInternal
    self:_init(valueIn)
    return self
end
function Initialised.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Initialised or (type(mt) == "table" and mt.__parent == Initialised)
end
function Initialised.cast(obj: any): Initialised?
    if Initialised.is(obj) then return obj :: Initialised end
    return nil
end
type InitialisedClass = { new: (valueIn: number) -> Initialised, is: (obj: any) -> boolean, cast: (obj: any) -> Initialised?, _init: (self: Initialised, valueIn: number) -> (), Get: (self: Initialised) -> number }
return Initialised :: InitialisedClass
