local Inventory = require("./Inventory"); type Inventory = Inventory.Inventory; local __mint_parent = require("./Hero"); type __MintParent = __mint_parent.Hero; local __mint_Object = require("./Mint/Object"); local __mint_Maid = require("./Mint/Maid"); local Knight = {} :: any; Knight.__index = Knight; Knight.__parent = __mint_parent; for __k, __v in pairs((__mint_parent :: any).__methods) do Knight[__k] = __v end; Knight.__mint = true; Knight.Destroy = __mint_Object.Destroy; Knight.HasTag = __mint_Object.HasTag; Knight.__tags = (__mint_parent :: any).__tags;

local function __def_extra() return Inventory.new() end
function Knight._destroy(self: KnightInternal) if rawget(self :: any, "__destroying") and (getmetatable(self :: any) :: any)._destroy ~= Knight._destroy then rawset(self :: any, "__parentDestroyCalled", true) end;
 print("child destroy")
 __mint_parent._destroy(self)
end
-- [mint] generated
export type Knight = __MintParent & { extra: Inventory, _destroy: (self: Knight) -> () }
type KnightInternal = Knight & { maid: __mint_Maid.Maid }
-- [mint:debug]
Knight.__debug = true
Knight.__ownedFields = { "extra" }
function Knight.new(): Knight
    local __mint_fields = (__mint_parent :: any).__fields()
    __mint_fields.extra = __def_extra()
    local self = (setmetatable(__mint_fields, Knight) :: any) :: KnightInternal
    (self :: any).__signals = { self.Ping :: any }
    self.maid = __mint_Maid.new() :: any
    -- [mint:debug]
    (self :: any).__creationTrace = debug.traceback("Mint instance created", 2)
    task.spawn(function()
        if not __mint_Object.is(self) or rawget(self :: any, "__destroyed") then return end
        (__mint_parent :: any).__readyHandlers(self)
    end)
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
type KnightClass = { new: () -> Knight, is: (obj: any) -> boolean, cast: (obj: any) -> Knight?, Destroy: (self: Knight) -> (), HasTag: (self: Knight, tag: string) -> boolean, Add: (self: Knight, item: string, count: number?) -> number, _destroy: (self: Knight) -> () }
-- [mint:explain]
do local g: any = _G; if type(g) == "table" then local facts = g.__mintFacts or {}; g.__mintFacts = facts; facts[debug.info(1, "s")] = {class="Knight",file="src/Knight.mint",side="shared",lines=7,parent="Hero",fields={extra=""},methods={{"_destroy","4","7"}}} end end
return Knight :: KnightClass
