--!strict
local __mint_Object = require("./Mint/Object"); local Counter = {} :: any; Counter.__index = Counter; Counter.__mint = true; Counter.Destroy = __mint_Object.Destroy; Counter.HasTag = __mint_Object.HasTag; local Bump = nil :: any;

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
export type Counter = { Destroy: (self: Counter) -> (), HasTag: (self: Counter, tag: string) -> boolean, Increment: (self: Counter) -> (), Get: (self: Counter) -> number }
type CounterInternal = Counter & { count: number }
-- [mint:debug]
Counter.__debug = true
function Counter.new(): Counter
    local self = (setmetatable({ count = 0 } :: any, Counter) :: any) :: CounterInternal
    -- [mint:debug]
    (self :: any).__creationTrace = debug.traceback("Mint instance created", 2)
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
type CounterClass = { new: () -> Counter, is: (obj: any) -> boolean, cast: (obj: any) -> Counter?, Destroy: (self: Counter) -> (), HasTag: (self: Counter, tag: string) -> boolean, Increment: (self: Counter) -> (), Get: (self: Counter) -> number }
-- [mint:explain]
do local g: any = _G; if type(g) == "table" then local facts = g.__mintFacts or {}; g.__mintFacts = facts; facts[debug.info(1, "s")] = {class="Counter",file="src/Counter.mint",side="shared",lines=12,parent=nil,fields={count=""},methods={{"Increment","4","6"},{"Bump","7","9"},{"Get","10","12"}}} end end
return Counter :: CounterClass
