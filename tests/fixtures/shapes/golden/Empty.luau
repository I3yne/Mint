--!strict
local __mint_Object = require("./Mint/Object"); local Empty = {} :: any; Empty.__index = Empty; Empty.__mint = true; Empty.Destroy = __mint_Object.Destroy; Empty.HasTag = __mint_Object.HasTag;
-- [mint] generated
export type Empty = { Destroy: (self: Empty) -> (), HasTag: (self: Empty, tag: string) -> boolean }
type EmptyInternal = Empty & {  }
-- [mint:debug]
Empty.__debug = true
function Empty.new(): Empty
    local self = (setmetatable({  } :: any, Empty) :: any) :: EmptyInternal
    -- [mint:debug]
    (self :: any).__creationTrace = debug.traceback("Mint instance created", 2)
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
type EmptyClass = { new: () -> Empty, is: (obj: any) -> boolean, cast: (obj: any) -> Empty?, Destroy: (self: Empty) -> (), HasTag: (self: Empty, tag: string) -> boolean }
-- [mint:explain]
do local g: any = _G; if type(g) == "table" then local facts = g.__mintFacts or {}; g.__mintFacts = facts; facts[debug.info(1, "s")] = {class="Empty",file="src/Empty.mint",side="shared",lines=2,parent=nil,fields={},methods={}} end end
return Empty :: EmptyClass
