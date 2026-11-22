@server
@replicated(rate = 15)
className Enemy
pooled 32
tags Enemy
use Health, Movement
implements Damageable

@replicated var hp: number = 100
@replicated var position: Vector3 = Vector3.new(0, 0, 0)

func SetHp(value: number)
    hp = value
end
func SetPosition(value: Vector3)
    position = value
end
func Advance(dt: number)
    if hp <= 0 then return end
    local x = position.X
    local z = position.Z
    local radiusDistance = math.sqrt(x * x + z * z)
    if radiusDistance > 0.01 then
        local step = math.min(dt * 3, radiusDistance)
        SetPosition(Vector3.new(x - x / radiusDistance * step, position.Y, z - z / radiusDistance * step))
    end
end
