local __mint_Signal = require("../shared/Mint/Signal"); local __mint_Maid = require("../shared/Mint/Maid"); local ClientSystem = {} :: any; ClientSystem.Ping = __mint_Signal.new(); ClientSystem.maid = __mint_Maid.new(); 


ClientSystem.count = 0

function ClientSystem.__mint_handler_0()
    ClientSystem.count += 1
end
function ClientSystem._ready()
    ClientSystem.count += 10
end

export type ClientSystem = { count: number, Ping: __mint_Signal.Signal<>, _ready: () -> () }
function ClientSystem.__mint_cleanup() ClientSystem.maid:Destroy() end
function ClientSystem.__mint_phase_Startup() ClientSystem._ready() end
function ClientSystem.__mint_phase_Shutdown() local __mint_ok, __mint_error = pcall(function()  end); ClientSystem.__mint_cleanup(); if not __mint_ok then error(__mint_error, 0) end end
ClientSystem.maid:Connect((ClientSystem.Ping :: any), function(...) ClientSystem.__mint_handler_0(...) end)
-- [mint:explain]
do local g: any = _G; if type(g) == "table" then local facts = g.__mintFacts or {}; g.__mintFacts = facts; facts[debug.info(1, "s")] = {class="ClientSystem",file="src/ClientSystem.mint",side="client",lines=11,parent=nil,fields={count=""},methods={{"Ping","6","8"},{"_ready","9","11"}}} end end
return ClientSystem :: ClientSystem
