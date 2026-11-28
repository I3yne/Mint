local RunService = game:GetService("RunService"); local State = require("../shared/State"); type State = State.State; local __mint_Signal = require("../shared/Mint/Signal"); local __mint_Maid = require("../shared/Mint/Maid"); local First = {} :: any; First.Ping = __mint_Signal.new(); First.ScoreChanged = __mint_Signal.new(); First.maid = __mint_Maid.new(); local _ready = nil :: any; 


First.trace = ""

function First.__mint_handler_0()
    First.trace ..= "ping,"
end
function First._init()
    First.trace ..= "init,"
end
function First.__mint_handler_2()
    First.trace ..= "pre,"
end
function _ready()
    First.trace ..= "ready,"
    task.wait()
    First.trace ..= "ready-end,"
end
function First.__mint_handler_4()
    First.trace ..= "startup,"
end
function First.__mint_handler_5(deltaTime: number)
    First.trace ..= tostring(deltaTime) .. ","
end
function First.__mint_handler_6(deltaTime: any)
    First.trace ..= "expr,"
end
function First.__mint_handler_7()
    First.trace ..= "shutdown,"
end
First.score = 0
function First.Add(value: number)
    do local __mint_old = First.score; First.score += value; if First.score ~= __mint_old then if rawget(First :: any, "__reactive_score") then warn("[MINT2103] Mint: suppressed reentrant ScoreChanged") else First.ScoreChanged:Fire(First.score, __mint_old) end end end
end
function First.Describe(value: State): string
    local __mint_match_0 = value
    if __mint_match_0 == "Idle" then
        return "waiting"
    elseif __mint_match_0 == "Running" then
        return "running"
    else
        return "unknown"
    end
end

export type First = { trace: string, score: number, Ping: __mint_Signal.Signal<>, ScoreChanged: __mint_Signal.Signal<number, number>, _init: () -> (), Add: (value: number) -> (), Describe: (value: State) -> string }
function First.__mint_cleanup() First.maid:Destroy() end
function First.__mint_phase_PreStartup() First.__mint_handler_2() end
function First.__mint_phase_Startup() _ready(); First.__mint_handler_4() end
function First.__mint_phase_Shutdown() local __mint_ok, __mint_error = pcall(function() First.__mint_handler_7() end); First.__mint_cleanup(); if not __mint_ok then error(__mint_error, 0) end end
First.__mint_static_handlers = { { event = "Heartbeat", run = First.__mint_handler_5 } }
First.maid:Connect((First.Ping :: any), function(...) First.__mint_handler_0(...) end)
First.maid:Connect((RunService.Heartbeat :: any), function(...) First.__mint_handler_6(...) end)
do local __mint_init = coroutine.create(First._init); local __mint_ok, __mint_error = coroutine.resume(__mint_init); if not __mint_ok then error(__mint_error, 0) end; if coroutine.status(__mint_init) ~= "dead" then coroutine.close(__mint_init); error("System First._init must not yield", 0) end end
-- [mint:explain]
do local g: any = _G; if type(g) == "table" then local facts = g.__mintFacts or {}; g.__mintFacts = facts; facts[debug.info(1, "s")] = {class="First",file="src/First.mint",side="server",lines=45,parent=nil,fields={score="",trace=""},methods={{"Ping","6","8"},{"_init","9","11"},{"PreStartup","12","14"},{"_ready","15","19"},{"Startup","20","22"},{"Heartbeat","23","25","a","deltaTime",""},{"RunService.Heartbeat","26","28","a","deltaTime",""},{"Shutdown","29","31"},{"Add","33","35"},{"Describe","36","45"}}} end end
return First :: First
