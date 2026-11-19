@client
extends System
className Hud
var score: number = 0
var wave: number = 0
var ready: boolean = false
on Startup()
    ScoreSystem.ScoreChanged:Connect(function(new: number)
        score = new
    end)
    ScoreSystem.WaveChanged:Connect(function(new: number)
        wave = new
    end)
    ScoreSystem.onReady(function()
        score = ScoreSystem.score
        wave = ScoreSystem.wave
        ready = true
    end)
end
