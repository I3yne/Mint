local __mint_Object = require("./Mint/Object"); local Inventory = {} :: any; Inventory.__index = Inventory; Inventory.__mint = true; Inventory.Destroy = __mint_Object.Destroy; Inventory.HasTag = __mint_Object.HasTag;
function Inventory.Add(self: InventoryInternal, item: string, __mint_arg_1: number?): number if __mint_arg_1 == nil then __mint_arg_1 = 2 end; local count: number = __mint_arg_1 :: number
 return count
end
function Inventory._destroy(self: InventoryInternal) if rawget(self :: any, "__destroying") and (getmetatable(self :: any) :: any)._destroy ~= Inventory._destroy then rawset(self :: any, "__parentDestroyCalled", true) end;
 print("owned destroy")
end
-- [mint] generated
export type Inventory = { Destroy: (self: Inventory) -> (), HasTag: (self: Inventory, tag: string) -> boolean, Add: (self: Inventory, item: string, count: number?) -> number, _destroy: (self: Inventory) -> () }
type InventoryInternal = Inventory & {  }
-- [mint:debug]
Inventory.__debug = true
function Inventory.new(): Inventory
    local self = (setmetatable({  } :: any, Inventory) :: any) :: InventoryInternal
    -- [mint:debug]
    (self :: any).__creationTrace = debug.traceback("Mint instance created", 2)
    return self
end
function Inventory.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Inventory or (type(mt) == "table" and mt.__parent == Inventory)
end
function Inventory.cast(obj: any): Inventory?
    if Inventory.is(obj) then return obj :: Inventory end
    return nil
end
type InventoryClass = { new: () -> Inventory, is: (obj: any) -> boolean, cast: (obj: any) -> Inventory?, Destroy: (self: Inventory) -> (), HasTag: (self: Inventory, tag: string) -> boolean, Add: (self: Inventory, item: string, count: number?) -> number, _destroy: (self: Inventory) -> () }
return Inventory :: InventoryClass
