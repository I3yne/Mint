--!strict
local Empty = {} :: any; Empty.__index = Empty;
-- [mint] generated
export type Empty = {  }
type EmptyInternal = Empty & {  }
function Empty.new(): Empty
    local self = (setmetatable({  } :: any, Empty) :: any) :: EmptyInternal
    return self
end
function Empty.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Empty or (type(mt) == "table" and mt.__parent == Empty)
end
function Empty.cast(obj: any): Empty?
    if Empty.is(obj) then return obj :: Empty end
    return nil
end
type EmptyClass = { new: () -> Empty, is: (obj: any) -> boolean, cast: (obj: any) -> Empty? }
return Empty :: EmptyClass
