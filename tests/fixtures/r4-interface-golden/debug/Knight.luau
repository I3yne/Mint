local __mint_parent = require("./Hero"); type __MintParent = __mint_parent.Hero; local __mint_Object = require("./Mint/Object"); local __mint_Mint = require("./Mint/Mint"); local Knight = {} :: any; Knight.__index = Knight; Knight.__parent = __mint_parent; for __k, __v in pairs((__mint_parent :: any).__methods) do Knight[__k] = __v end; Knight.__mint = true; Knight.Destroy = __mint_Object.Destroy; Knight.HasTag = __mint_Object.HasTag; Knight.__tags = (__mint_parent :: any).__tags;

-- [mint] generated
export type Knight = __MintParent & {  }
type KnightInternal = Knight & {  }
-- [mint:debug]
Knight.__debug = true
__mint_Mint.implement(Knight, {  })
function Knight.new(): Knight
    local __mint_fields = (__mint_parent :: any).__fields()
    local self = (setmetatable(__mint_fields, Knight) :: any) :: KnightInternal
    (self :: any).__signals = { self.Died :: any }
    -- [mint:debug]
    (self :: any).__creationTrace = debug.traceback("Mint instance created", 2)
    return self
end
function Knight.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Knight or (type(mt) == "table" and mt.__parent == Knight)
end
function Knight.cast(obj: any): Knight?
    if Knight.is(obj) then return obj :: Knight end
    return nil
end
type KnightClass = { new: () -> Knight, is: (obj: any) -> boolean, cast: (obj: any) -> Knight?, Destroy: (self: Knight) -> (), HasTag: (self: Knight, tag: string) -> boolean, Hit: (self: Knight, amount: number) -> boolean }
-- [mint:explain]
do local g: any = _G; if type(g) == "table" then local facts = g.__mintFacts or {}; g.__mintFacts = facts; facts[debug.info(1, "s")] = {class="Knight",file="src/Knight.mint",side="shared",lines=2,parent="Hero",fields={},methods={}} end end
return Knight :: KnightClass
