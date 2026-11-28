--!strict
local World = require("./World"); type World = World.World; local __mint_Object = require("../shared/Mint/Object"); local Worker = {} :: any; Worker.__index = Worker; Worker.__mint = true; Worker.Destroy = __mint_Object.Destroy; Worker.HasTag = __mint_Object.HasTag;

function Worker.Run()
    do local __mint_old = World.score; do local __mint_repold0 = World.score; World.score += 2; if World.score ~= __mint_repold0 then (World :: any).__mint_repmark(World, 0) end end; if World.score ~= __mint_old then if rawget(World :: any, "__reactive_score") then warn("[MINT2103] Mint: suppressed reentrant ScoreChanged") else World.ScoreChanged:Fire(World.score, __mint_old) end end end
    do (World :: any).__mint_repmark(World, 1) end; World.items[1] = 3
end
function Worker.Shadow()
    do
        local World = { score = 3 }
        World.score += 5
    end
end
-- [mint] generated
export type Worker = { Destroy: (self: Worker) -> (), HasTag: (self: Worker, tag: string) -> boolean }
type WorkerInternal = Worker & {  }
-- [mint:debug]
Worker.__debug = true
function Worker.new(): Worker
    local self = (setmetatable({  } :: any, Worker) :: any) :: WorkerInternal
    -- [mint:debug]
    (self :: any).__creationTrace = debug.traceback("Mint instance created", 2)
    return self
end
function Worker.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Worker or (type(mt) == "table" and mt.__parent == Worker)
end
function Worker.cast(obj: any): Worker?
    if Worker.is(obj) then return obj :: Worker end
    return nil
end
type WorkerClass = { new: () -> Worker, is: (obj: any) -> boolean, cast: (obj: any) -> Worker?, Destroy: (self: Worker) -> (), HasTag: (self: Worker, tag: string) -> boolean, Run: () -> (), Shadow: () -> () }
-- [mint:explain]
do local g: any = _G; if type(g) == "table" then local facts = g.__mintFacts or {}; g.__mintFacts = facts; facts[debug.info(1, "s")] = {class="Worker",file="src/Worker.mint",side="server",lines=13,parent=nil,fields={},methods={{"Run","4","7"},{"Shadow","8","13"}}} end end
return Worker :: WorkerClass
