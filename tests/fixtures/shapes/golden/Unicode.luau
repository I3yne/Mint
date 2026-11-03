--!strict
local Unicode = {} :: any; Unicode.__index = Unicode;

function Unicode.Read(self: UnicodeInternal): string
    return `สวัสดี {self.name}`
end
-- [mint] generated
export type Unicode = { name: string, Read: (self: Unicode) -> string }
type UnicodeInternal = Unicode & {  }
function Unicode.new(): Unicode
    local self = (setmetatable({ name = "mint" } :: any, Unicode) :: any) :: UnicodeInternal
    return self
end
function Unicode.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Unicode or (type(mt) == "table" and mt.__parent == Unicode)
end
function Unicode.cast(obj: any): Unicode?
    if Unicode.is(obj) then return obj :: Unicode end
    return nil
end
type UnicodeClass = { new: () -> Unicode, is: (obj: any) -> boolean, cast: (obj: any) -> Unicode?, Read: (self: Unicode) -> string }
return Unicode :: UnicodeClass
