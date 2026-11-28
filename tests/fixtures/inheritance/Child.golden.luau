--!strict
local __mint_parent = require("./Base"); type __MintParent = __mint_parent.Base; local __mint_Object = require("./Mint/Object"); local Child = {} :: any; Child.__index = Child; Child.__parent = __mint_parent; for __k, __v in pairs((__mint_parent :: any).__methods) do Child[__k] = __v end; Child.__mint = true; Child.Destroy = __mint_Object.Destroy; Child.HasTag = __mint_Object.HasTag; Child.__tags = (__mint_parent :: any).__tags;


function Child.Move(self: ChildInternal, amount: number): number
    return __mint_parent.Move(self, amount) + self.bonus
end
function Child.Health(self: ChildInternal): number
    return self.hp
end
function Child.AddDefault(self: ChildInternal, __mint_arg_0: number?) if __mint_arg_0 == nil then __mint_arg_0 = self.hp end; local value: number = __mint_arg_0 :: number
    self.hp += value
end
-- [mint] generated
export type Child = __MintParent & { bonus: number, Move: (self: Child, amount: number) -> number, Health: (self: Child) -> number, AddDefault: (self: Child, value: number?) -> () }
type ChildInternal = Child & {  }
-- [mint:debug]
Child.__debug = true
function Child.new(start: number): Child
    local __mint_fields = (__mint_parent :: any).__fields()
    __mint_fields.bonus = 10
    local self = (setmetatable(__mint_fields, Child) :: any) :: ChildInternal
    -- [mint:debug]
    (self :: any).__creationTrace = debug.traceback("Mint instance created", 2)
    self:_init(start)
    return self
end
function Child.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Child or (type(mt) == "table" and mt.__parent == Child)
end
function Child.cast(obj: any): Child?
    if Child.is(obj) then return obj :: Child end
    return nil
end
type ChildClass = { new: (start: number) -> Child, is: (obj: any) -> boolean, cast: (obj: any) -> Child?, Destroy: (self: Child) -> (), HasTag: (self: Child, tag: string) -> boolean, _init: (self: Child, start: number) -> (), Twice: (x: number) -> number, Move: (self: Child, amount: number) -> number, Health: (self: Child) -> number, AddDefault: (self: Child, value: number?) -> () }
-- [mint:explain]
do local g: any = _G; if type(g) == "table" then local facts = g.__mintFacts or {}; g.__mintFacts = facts; facts[debug.info(1, "s")] = {class="Child",file="src/Child.mint",side="shared",lines=13,parent="Base",fields={bonus=""},methods={{"Move","5","7"},{"Health","8","10"},{"AddDefault","11","13"}}} end end
return Child :: ChildClass
