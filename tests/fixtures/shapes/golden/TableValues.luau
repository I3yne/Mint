--!strict
local TableValues = {} :: any; TableValues.__index = TableValues;
local function __def_data() return { x = 1 } end
function TableValues.Set(self: TableValuesInternal, value: number)
    self.data.x = value
end
-- [mint] generated
export type TableValues = { data: { x: number }, Set: (self: TableValues, value: number) -> () }
type TableValuesInternal = TableValues & {  }
function TableValues.new(): TableValues
    local self = (setmetatable({ data = __def_data() } :: any, TableValues) :: any) :: TableValuesInternal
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
type TableValuesClass = { new: () -> TableValues, is: (obj: any) -> boolean, cast: (obj: any) -> TableValues?, Set: (self: TableValues, value: number) -> () }
return TableValues :: TableValuesClass
