@server
extends System
className WaveSystem
var enemies: {Enemy} = {}
var elapsed: number = 0
var playing: boolean = false
var automatic: boolean = true
var maxWaves: number = 3
func Spawn()
    local enemy = Enemy.new()
    enemy:SetPosition(Vector3.new(0, 0, -((#enemies + 1) * 5)))
    table.insert(enemies, enemy)
end
func RemoveFirst()
    local enemy = table.remove(enemies, 1)
    if enemy then enemy:Destroy() end
end
func Reset()
    for _, enemy in ipairs(enemies) do
        enemy:Destroy()
    end
    table.clear(enemies)
end
func SetAutomatic(enabled: boolean)
    automatic = enabled
end
func StartNextWave()
    if not playing then return end
    if ScoreSystem.wave >= maxWaves then
        playing = false
        ScoreSystem.FinishWon()
        Reset()
        return
    end
    ScoreSystem.BeginWave()
    Spawn()
end
func WaveCleared()
    if playing and automatic and #enemies == 0 then StartNextWave() end
end
func LoseMatch()
    if not playing then return end
    playing = false
    ScoreSystem.FinishLost()
    Reset()
end
func StartMatch()
    if playing then return end
    Reset()
    PlayerStateSystem.ResetMatchStats()
    playing = true
    elapsed = 0
    ScoreSystem.BeginMatch()
    StartNextWave()
end
func RestartMatch()
    if ScoreSystem.phase ~= MatchPhase.Won and ScoreSystem.phase ~= MatchPhase.Lost then return end
    Reset()
    PlayerStateSystem.ResetMatchStats()
    playing = true
    elapsed = 0
    ScoreSystem.BeginMatch()
    StartNextWave()
end
on Heartbeat(dt: number)
    if not playing then return end
    for _, enemy in ipairs(enemies) do
        enemy:Advance(dt)
        local x = enemy.position.X
        local z = enemy.position.Z
        if math.sqrt(x * x + z * z) <= 1.5 then
            LoseMatch()
            return
        end
    end
end
on Shutdown()
    for _, enemy in ipairs(enemies) do
        enemy:Destroy()
    end
    table.clear(enemies)
end
