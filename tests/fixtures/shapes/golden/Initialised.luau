--!strict
local __mint_Object = require("./Mint/Object"); local Initialised = {} :: any; Initialised.__index = Initialised; Initialised.__mint = true; Initialised.Destroy = __mint_Object.Destroy; Initialised.HasTag = __mint_Object.HasTag;

function Initialised._init(self: InitialisedInternal, valueIn: number)
    self.value = valueIn
end
function Initialised.Get(self: InitialisedInternal): number
    return self.value
end
-- [mint] generated
export type Initialised = { value: number, Destroy: (self: Initialised) -> (), HasTag: (self: Initialised, tag: string) -> boolean, _init: (self: Initialised, valueIn: number) -> (), Get: (self: Initialised) -> number }
type InitialisedInternal = Initialised & {  }
-- [mint:debug]
Initialised.__debug = true
function Initialised.new(valueIn: number): Initialised
    local self = (setmetatable({ value = nil } :: any, Initialised) :: any) :: InitialisedInternal
    -- [mint:debug]
    (self :: any).__creationTrace = debug.traceback("Mint instance created", 2)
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
type InitialisedClass = { new: (valueIn: number) -> Initialised, is: (obj: any) -> boolean, cast: (obj: any) -> Initialised?, Destroy: (self: Initialised) -> (), HasTag: (self: Initialised, tag: string) -> boolean, _init: (self: Initialised, valueIn: number) -> (), Get: (self: Initialised) -> number }
-- [mint:explain]
do local g: any = _G; if type(g) == "table" then local facts = g.__mintFacts or {}; g.__mintFacts = facts; facts[debug.info(1, "s")] = {class="Initialised",file="src/Initialised.mint",side="shared",lines=9,parent=nil,fields={value=""},methods={{"_init","4","6"},{"Get","7","9"}}} end end
return Initialised :: InitialisedClass
