---
translationOf: examples/arena.md
sourceHash: 197b7d0d8379c02b
reviewed: false
---

# arena

เกมขนาดเล็กที่ครบถ้วน เขียนขึ้นเพื่อดูว่าการใช้ Mint เป็นอย่างไร: ผู้เล่นสองคน ศัตรูเป็นระลอก การยิง คะแนน ชนะและแพ้

มันเล็กโดยตั้งใจ การทดสอบการยิงโดนเป็นแบบรังสีกับทรงกลมโดยไม่มีเรขาคณิตของโลก ไม่มีโมเดล ไม่มีเฟรมเวิร์กของ UI และไม่ใช่ระบบป้องกันการโกง

## สร้างอย่างไร {#how-it-is-built}

| ส่วน | ไฟล์ | ความสามารถของ Mint |
|---|---|---|
| ลำดับของแมตช์ | `LobbySystem`, `WaveSystem`, `ScoreSystem`, `PlayerStateSystem` | [System](../guide/systems) และ field ของ System ที่ replicate |
| ศัตรู | `Enemy`, `Health`, `Movement`, `Damageable` | pool, [component](../guide/components), interface และ [field ที่ replicate](../guide/replicated-fields) |
| สถานะของผู้เล่น | `PlayerState`, `PlayerStateView` | class ที่ replicate และ [view ที่ผูกไว้](../guide/views) |
| การยิง | `ArenaRemote`, `Shot`, `Projectile`, `ArenaMath` | [remote](../guide/remotes) และ struct |
| client | `ArenaInput`, `EnemyView`, `ClientEffect`, `Hud` | [input](../guide/input), view ที่ผูกไว้ และ pool |

ไฟล์ที่ชื่อขึ้นต้นด้วย `Probe…` ไม่ใช่ส่วนของเกม: มันคือโค้ดทดสอบของการทดลองใน Studio

## server เป็นผู้ตัดสิน {#the-server-decides}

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

client ส่งเพียงทิศทาง จุดเริ่มคือตำแหน่งที่ server รู้ของผู้เล่นคนนั้น ศัตรูตัวไหนโดนยิงเป็นการคำนวณของ server และอัตราถูกจำกัดไว้ที่ห้านัดต่อวินาที นี่คือรูปแบบที่[replication กับความปลอดภัย](../concepts/security)อธิบายไว้

## view หนึ่งตัวต่อศัตรูหนึ่งตัว {#a-view-per-enemy}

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

มี `EnemyView` หนึ่งตัวสำหรับ `Enemy` ที่ replicate แต่ละตัว มันสร้าง Part ตามตำแหน่งที่ replicate ด้วยการ interpolate และทำลาย Part เมื่อศัตรูหายไป

## การประกอบ {#composition}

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

`Health` เป็น component: `Enemy` มี `use Health, Movement` และจัดเตรียม `hp` กับ `SetHp` ให้

## วิธีรัน {#run-it}

```sh
mint build examples/arena
mint check examples/arena
```

`bash scripts/check-r8-arena.sh` เล่นแมตช์ทั้งแมตช์แบบ headless ด้วย client จำลองสองเครื่องและผู้เข้าร่วมทีหลังหนึ่งราย

## ตรวจสอบแล้ว {#verified}

แบบ headless: แมตช์เต็ม การออกแล้วเข้าใหม่ และการทดสอบเชิงลบ ใน Lune ใน Roblox Studio เจ้าของโปรเจกต์เคยรัน**โค้ดทดสอบ**ของ arena ด้วย client สองเครื่องใน debug build และด้วย client หนึ่งเครื่องใน release build: System ที่ replicate กับ view ที่ตรงกัน การเก็บกวาดของ view การเข้าร่วมทีหลัง ลำดับการเริ่มต้นและการปิดตัวของ System การประกอบ และอัตรา replication สองแบบ **ยังไม่มีใครเล่นมันในฐานะเกม** และการทดสอบเล่นโดยคนไม่ใช่เกณฑ์ของโปรเจกต์ ดู[สถานะการตรวจสอบ](../project/verification#replication)
