--!strict
local __mint_Object = require("./Mint/Object"); local Unicode = {} :: any; Unicode.__index = Unicode; Unicode.__mint = true; Unicode.Destroy = __mint_Object.Destroy; Unicode.HasTag = __mint_Object.HasTag;

function Unicode.Read(self: UnicodeInternal): string
    return `สวัสดี {self.name}`
end
-- [mint] generated
export type Unicode = { name: string, Destroy: (self: Unicode) -> (), HasTag: (self: Unicode, tag: string) -> boolean, Read: (self: Unicode) -> string }
type UnicodeInternal = Unicode & {  }
-- [mint:debug]
Unicode.__debug = true
function Unicode.new(): Unicode
    local self = (setmetatable({ name = "mint" } :: any, Unicode) :: any) :: UnicodeInternal
    -- [mint:debug]
    (self :: any).__creationTrace = debug.traceback("Mint instance created", 2)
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
type UnicodeClass = { new: () -> Unicode, is: (obj: any) -> boolean, cast: (obj: any) -> Unicode?, Destroy: (self: Unicode) -> (), HasTag: (self: Unicode, tag: string) -> boolean, Read: (self: Unicode) -> string }
-- [mint:explain]
do local g: any = _G; if type(g) == "table" then local facts = g.__mintFacts or {}; g.__mintFacts = facts; facts[debug.info(1, "s")] = {class="Unicode",file="src/Unicode.mint",side="shared",lines=6,parent=nil,fields={name=""},methods={{"Read","4","6"}}} end end
return Unicode :: UnicodeClass
