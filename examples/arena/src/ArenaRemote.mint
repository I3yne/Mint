@server
className ArenaRemote
-- The only client argument is aim direction. Origin and hit selection are server-owned.
@remote(rate = 5, window = 1)
static func Shoot(player: Player, shot: Shot)
    if not WaveSystem.playing or not ArenaMath.IsValidDirection(shot.direction, 0.02) then return end
    local origin = PlayerPositions.Get(player)
    if not origin then return end
    local projectile = Projectile.new()
    for index, enemy in ipairs(WaveSystem.enemies) do
        if enemy.hp > 0 and ArenaMath.RaySphere(origin, shot.direction, enemy.position, 2, 100) then
            enemy:Damage(projectile.damage)
            if enemy.hp <= 0 then
                ScoreSystem.AddScore(1)
                PlayerStateSystem.Award(player.UserId, 1)
                table.remove(WaveSystem.enemies, index)
                enemy:Destroy()
                WaveSystem.WaveCleared()
            end
            break
        end
    end
    projectile:Destroy()
end
@remote(rate = 1, window = 2)
static func Restart(player: Player)
    WaveSystem.RestartMatch()
end
@remote(rate = 1, window = 2)
static func Respawn(player: Player)
    player:LoadCharacterAsync()
end
