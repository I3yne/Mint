--!strict
local World = require("../shared/WorldReplica"); type World = World.WorldReplica; local Hud = {} :: any; 


Hud.initial = -1
Hud.ready = false
Hud.latest = -1
Hud.previous = -1
function Hud.__mint_handler_0()
    Hud.initial = World.score
    World.ScoreChanged:Connect(function(new, old)
        Hud.latest = new
        Hud.previous = old
    end)
    World.onReady(function()
        Hud.ready = true
    end)
end

export type Hud = { initial: number, ready: boolean, latest: number, previous: number }
function Hud.__mint_phase_Startup() Hud.__mint_handler_0() end
-- [mint:explain]
do local g: any = _G; if type(g) == "table" then local facts = g.__mintFacts or {}; g.__mintFacts = facts; facts[debug.info(1, "s")] = {class="Hud",file="src/Hud.mint",side="client",lines=18,parent=nil,fields={initial="",latest="",previous="",ready=""},methods={{"Startup","9","18"}}} end end
return Hud :: Hud
