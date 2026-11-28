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
-- [mint:explain]
do local g: any = _G; if type(g) == "table" then local facts = g.__mintFacts or {}; g.__mintFacts = facts; facts[debug.info(1, "s")] = {class="Last",file="src/Last.mint",side="server",lines=12,parent=nil,fields={},methods={{"_ready","4","6"},{"PostStartup","7","9"},{"Shutdown","10","12"}}} end end
return Last :: Last
