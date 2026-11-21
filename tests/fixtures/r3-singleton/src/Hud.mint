--!strict
@client
extends System
className Hud
var initial: number = -1
var ready: boolean = false
var latest: number = -1
var previous: number = -1
on Startup()
    initial = World.score
    World.ScoreChanged:Connect(function(new, old)
        latest = new
        previous = old
    end)
    World.onReady(function()
        ready = true
    end)
end
