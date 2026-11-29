# arena

A small complete game, written to find out what Mint is like to use: two players, waves of enemies, shooting, score, win and lose.

It is deliberately small. Hit testing is ray against sphere with no world geometry, there are no models and no UI framework, and it is not an anti-cheat.

## How it is built

| Part | Files | Mint feature |
|---|---|---|
| Match flow | `LobbySystem`, `WaveSystem`, `ScoreSystem`, `PlayerStateSystem` | [Systems](../guide/systems), replicated System fields |
| Enemies | `Enemy`, `Health`, `Movement`, `Damageable` | pooling, [components](../guide/components), an interface, [replicated fields](../guide/replicated-fields) |
| Player state | `PlayerState`, `PlayerStateView` | replicated class, [bound view](../guide/views) |
| Shooting | `ArenaRemote`, `Shot`, `Projectile`, `ArenaMath` | [remotes](../guide/remotes), a struct |
| Client | `ArenaInput`, `EnemyView`, `ClientEffect`, `Hud` | [input](../guide/input), bound views, pooling |

The files named `Probe…` are not part of the game: they are the probes of the Studio sessions.

## The server decides

```mint file=examples/arena/src/ArenaRemote.mint lines=1-24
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
```

The client sends only a direction. The origin is the position the server knows for that player; which enemy is hit is the server's computation; the rate is limited to five shots a second. This is the pattern [Replication and security](../concepts/security) describes.

## A view per enemy

```mint file=examples/arena/src/EnemyView.mint
@client
@bind(Enemy)
className EnemyView
var displayedHp: number = 0
var visual: Part? = nil
func _init()
    displayedHp = target.hp
    local part = Instance.new("Part")
    part.Name = "MintEnemyView"
    part.Shape = Enum.PartType.Ball
    part.Size = Vector3.new(2, 2, 2)
    part.Anchored = true
    part.CanCollide = false
    part.Position = target.position
    part.Parent = workspace
    visual = part
end
on target.HpChanged(new: number, old: number)
    displayedHp = new
end
on Heartbeat(dt: number)
    if visual then
        local current = visual.Position
        local destination = target.position
        local alpha = math.min(dt * 12, 1)
        visual.Position = Vector3.new(
            current.X + (destination.X - current.X) * alpha,
            current.Y + (destination.Y - current.Y) * alpha,
            current.Z + (destination.Z - current.Z) * alpha
        )
    end
end
func _destroy()
    if visual then
        visual:Destroy()
        visual = nil
    end
end
```

One `EnemyView` exists for each replicated `Enemy`. It creates a Part, follows the replicated position with interpolation, and destroys the Part when the enemy is gone.

## Composition

```mint file=examples/arena/src/Health.mint
@server
extends Component
className Health
requires var hp: number
requires func SetHp(value: number)

func Damage(amount: number)
    SetHp(math.max(0, hp - amount))
end
```

`Health` is a component: `Enemy` has `use Health, Movement` and provides `hp` and `SetHp`.

## Run it

```sh
mint build examples/arena
mint check examples/arena
```

`bash scripts/check-r8-arena.sh` plays whole matches headlessly, with two simulated clients and a late joiner.

## Verified

Headless: full matches, leave and rejoin, and negative controls, in Lune. In Roblox Studio the owner ran the arena's **probes** with two clients in a debug build and with one client in a release build: replicated Systems and views in step, view clean-up, late join, System start-up and shutdown order, composition, two replication rates. **Nobody has played it as a game**, and human playtesting is not a criterion of the project. See the [verification status](../project/verification#replication).
