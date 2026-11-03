--!strict
local Counter = {} :: any; Counter.__index = Counter; local Bump = nil :: any;

function Counter.Increment(self: CounterInternal)
    Bump(self)
end
function Bump(self: CounterInternal)
    self.count += 1
end
function Counter.Get(self: CounterInternal): number
    return self.count
end
-- [mint] generated
export type Counter = { Increment: (self: Counter) -> (), Get: (self: Counter) -> number }
type CounterInternal = Counter & { count: number }
function Counter.new(): Counter
    local self = (setmetatable({ count = 0 } :: any, Counter) :: any) :: CounterInternal
    return self
end
function Counter.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Counter or (type(mt) == "table" and mt.__parent == Counter)
end
function Counter.cast(obj: any): Counter?
    if Counter.is(obj) then return obj :: Counter end
    return nil
end
type CounterClass = { new: () -> Counter, is: (obj: any) -> boolean, cast: (obj: any) -> Counter?, Increment: (self: Counter) -> (), Get: (self: Counter) -> number }
return Counter :: CounterClass
