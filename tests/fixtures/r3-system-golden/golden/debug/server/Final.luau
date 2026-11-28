local First = require("./First"); type First = First.First; local Last = require("./Last"); type Last = Last.Last; local __mint_Object = require("../shared/Mint/Object"); local __mint_Schedule = require("../shared/Mint/MintSchedule"); local __mint_Mint = require("../shared/Mint/Mint"); __mint_Mint.configure(__mint_Schedule :: any); local Final = {} :: any; Final.__index = Final; Final.__mint = true; Final.Destroy = __mint_Object.Destroy; Final.HasTag = __mint_Object.HasTag;

function Final.__on_Shutdown_0()
    if false then Last._ready() end
    First.trace ..= "ordinary-shutdown,"
end
-- [mint] generated
export type Final = { Destroy: (self: Final) -> (), HasTag: (self: Final, tag: string) -> boolean }
type FinalInternal = Final & {  }
-- [mint:debug]
Final.__debug = true
__mint_Mint.registerPhase("Shutdown", "Final", Final.__on_Shutdown_0)
function Final.new(): Final
    local self = (setmetatable({  } :: any, Final) :: any) :: FinalInternal
    -- [mint:debug]
    (self :: any).__creationTrace = debug.traceback("Mint instance created", 2)
    return self
end
function Final.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Final or (type(mt) == "table" and mt.__parent == Final)
end
function Final.cast(obj: any): Final?
    if Final.is(obj) then return obj :: Final end
    return nil
end
type FinalClass = { new: () -> Final, is: (obj: any) -> boolean, cast: (obj: any) -> Final?, Destroy: (self: Final) -> (), HasTag: (self: Final, tag: string) -> boolean }
-- [mint:explain]
do local g: any = _G; if type(g) == "table" then local facts = g.__mintFacts or {}; g.__mintFacts = facts; facts[debug.info(1, "s")] = {class="Final",file="src/Final.mint",side="server",lines=6,parent=nil,fields={},methods={{"Shutdown","3","6"}}} end end
return Final :: FinalClass
