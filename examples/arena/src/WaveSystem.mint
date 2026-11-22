@server
extends System
className WaveSystem
var enemies: {Enemy} = {}
var elapsed: number = 0
var playing: boolean = false
var automatic: boolean = true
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
func StartMatch()
    if playing then return end
    playing = true
    ScoreSystem.BeginWave()
    Spawn()
end
on Heartbeat(dt: number)
    for _, enemy in ipairs(enemies) do
        enemy:Advance(dt)
    end
    if not playing or not automatic then return end
    elapsed += dt
    if elapsed >= 10 then
        elapsed = 0
        ScoreSystem.BeginWave()
        Spawn()
    end
end
on Shutdown()
    for _, enemy in ipairs(enemies) do
        enemy:Destroy()
    end
    table.clear(enemies)
end
