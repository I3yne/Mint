local __mint_Signal = require("./Mint/Signal"); local __mint_Maid = require("./Mint/Maid"); local SharedSystem = {} :: any; SharedSystem.Ping = __mint_Signal.new(); SharedSystem.maid = __mint_Maid.new(); 

SharedSystem.count = 0

function SharedSystem.__mint_handler_0()
    SharedSystem.count += 1
end
function SharedSystem._ready()
    SharedSystem.count += 10
end

export type SharedSystem = { count: number, Ping: __mint_Signal.Signal<>, _ready: () -> () }
function SharedSystem.__mint_cleanup() SharedSystem.maid:Destroy() end
function SharedSystem.__mint_phase_Startup() SharedSystem._ready() end
function SharedSystem.__mint_phase_Shutdown() local __mint_ok, __mint_error = pcall(function()  end); SharedSystem.__mint_cleanup(); if not __mint_ok then error(__mint_error, 0) end end
SharedSystem.maid:Connect((SharedSystem.Ping :: any), function(...) SharedSystem.__mint_handler_0(...) end)
return SharedSystem :: SharedSystem
