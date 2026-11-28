--!strict
local __mint_Object = require("./Mint/Object"); local TableValues = {} :: any; TableValues.__index = TableValues; TableValues.__mint = true; TableValues.Destroy = __mint_Object.Destroy; TableValues.HasTag = __mint_Object.HasTag;
local function __def_data() return { x = 1 } end
function TableValues.Set(self: TableValuesInternal, value: number)
    self.data.x = value
end
-- [mint] generated
export type TableValues = { data: { x: number }, Destroy: (self: TableValues) -> (), HasTag: (self: TableValues, tag: string) -> boolean, Set: (self: TableValues, value: number) -> () }
type TableValuesInternal = TableValues & {  }
-- [mint:debug]
TableValues.__debug = true
function TableValues.new(): TableValues
    local self = (setmetatable({ data = __def_data() } :: any, TableValues) :: any) :: TableValuesInternal
    -- [mint:debug]
    (self :: any).__creationTrace = debug.traceback("Mint instance created", 2)
    return self
end
function TableValues.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == TableValues or (type(mt) == "table" and mt.__parent == TableValues)
end
function TableValues.cast(obj: any): TableValues?
    if TableValues.is(obj) then return obj :: TableValues end
    return nil
end
type TableValuesClass = { new: () -> TableValues, is: (obj: any) -> boolean, cast: (obj: any) -> TableValues?, Destroy: (self: TableValues) -> (), HasTag: (self: TableValues, tag: string) -> boolean, Set: (self: TableValues, value: number) -> () }
-- [mint:explain]
do local g: any = _G; if type(g) == "table" then local facts = g.__mintFacts or {}; g.__mintFacts = facts; facts[debug.info(1, "s")] = {class="TableValues",file="src/TableValues.mint",side="shared",lines=6,parent=nil,fields={data=""},methods={{"Set","4","6"}}} end end
return TableValues :: TableValuesClass
