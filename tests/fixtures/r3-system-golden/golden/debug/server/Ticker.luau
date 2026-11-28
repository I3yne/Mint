local First = require("./First"); type First = First.First; local __mint_Object = require("../shared/Mint/Object"); local __mint_Schedule = require("../shared/Mint/MintSchedule"); local __mint_Scheduler = require("../shared/Mint/Scheduler"); __mint_Scheduler.configure(__mint_Schedule :: any); local __mint_Mint = require("../shared/Mint/Mint"); __mint_Mint.setLeakReporter(__mint_Scheduler.leakReport); local Ticker = {} :: any; Ticker.__index = Ticker; Ticker.__mint = true; Ticker.Destroy = __mint_Object.Destroy; Ticker.HasTag = __mint_Object.HasTag;

function Ticker.__on_Heartbeat_0(self: TickerInternal, deltaTime: number)
    First.trace ..= "ticker,"
end
-- [mint] generated
export type Ticker = { Destroy: (self: Ticker) -> (), HasTag: (self: Ticker, tag: string) -> boolean }
type TickerInternal = Ticker & {  }
-- [mint:debug]
Ticker.__debug = true
local __mint_batch_0 = __mint_Scheduler.register("Heartbeat", 0, Ticker, "__on_Heartbeat_0", true, "Ticker")
function Ticker.new(): Ticker
    local self = (setmetatable({  } :: any, Ticker) :: any) :: TickerInternal
    -- [mint:debug]
    (self :: any).__creationTrace = debug.traceback("Mint instance created", 2)
    task.spawn(function()
        if not __mint_Object.is(self) or rawget(self :: any, "__destroyed") then return end
        __mint_Scheduler.add(__mint_batch_0, self)
    end)
    return self
end
function Ticker.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Ticker or (type(mt) == "table" and mt.__parent == Ticker)
end
function Ticker.cast(obj: any): Ticker?
    if Ticker.is(obj) then return obj :: Ticker end
    return nil
end
type TickerClass = { new: () -> Ticker, is: (obj: any) -> boolean, cast: (obj: any) -> Ticker?, Destroy: (self: Ticker) -> (), HasTag: (self: Ticker, tag: string) -> boolean }
-- [mint:explain]
do local g: any = _G; if type(g) == "table" then local facts = g.__mintFacts or {}; g.__mintFacts = facts; facts[debug.info(1, "s")] = {class="Ticker",file="src/Ticker.mint",side="server",lines=5,parent=nil,fields={},methods={{"Heartbeat","3","5"}}} end end
return Ticker :: TickerClass
