@client
extends System
className Hud
var score: number = 0
var wave: number = 0
var phase: string = "Lobby"
var ready: boolean = false
var screen: ScreenGui? = nil
var scoreLabel: TextLabel? = nil
var waveLabel: TextLabel? = nil
var phaseLabel: TextLabel? = nil
func Render()
    if scoreLabel then scoreLabel.Text = "Score: " .. tostring(score) end
    if waveLabel then waveLabel.Text = "Wave: " .. tostring(wave) end
    if phaseLabel then phaseLabel.Text = "Match: " .. phase end
end
func MakeLabel(parent: ScreenGui, text: string, y: number): TextLabel
    local label = Instance.new("TextLabel")
    label.Name = text
    label.Size = UDim2.new(0, 240, 0, 32)
    label.Position = UDim2.new(0, 20, 0, y)
    label.BackgroundTransparency = 1
    label.TextColor3 = Color3.new(1, 1, 1)
    label.TextSize = 22
    label.TextXAlignment = Enum.TextXAlignment.Left
    label.Text = text
    label.Parent = parent
    return label
end
on Startup()
    local gui = Instance.new("ScreenGui")
    gui.Name = "MintArenaHud"
    gui.ResetOnSpawn = false
    gui.Parent = game:GetService("Players").LocalPlayer:WaitForChild("PlayerGui")
    screen = gui
    scoreLabel = MakeLabel(gui, "Score: 0", 20)
    waveLabel = MakeLabel(gui, "Wave: 0", 56)
    phaseLabel = MakeLabel(gui, "Match: Lobby", 92)
    ScoreSystem.ScoreChanged:Connect(function(new: number)
        score = new
        Render()
    end)
    ScoreSystem.WaveChanged:Connect(function(new: number)
        wave = new
        Render()
    end)
    ScoreSystem.PhaseChanged:Connect(function(new: MatchPhase)
        phase = tostring(new)
        Render()
    end)
    ScoreSystem.onReady(function()
        score = ScoreSystem.score
        wave = ScoreSystem.wave
        phase = tostring(ScoreSystem.phase)
        ready = true
        Render()
    end)
end
