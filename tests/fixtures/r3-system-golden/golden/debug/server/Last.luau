local First = require("./First"); type First = First.First; local Last = {} :: any; 


function Last._ready()
    First.trace ..= "dependent,"
end
function Last.__mint_handler_1()
    First.trace ..= "post,"
end
function Last.__mint_handler_2()
    First.trace ..= "last-shutdown,"
end

export type Last = { _ready: () -> () }
function Last.__mint_phase_Startup() Last._ready() end
function Last.__mint_phase_PostStartup() Last.__mint_handler_1() end
function Last.__mint_phase_Shutdown() Last.__mint_handler_2() end
return Last :: Last
