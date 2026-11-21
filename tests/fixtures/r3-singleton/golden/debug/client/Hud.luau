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
return Hud :: Hud
