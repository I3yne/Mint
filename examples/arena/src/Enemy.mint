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
    local towardCenter = Vector3.new(-position.X, 0, -position.Z)
    if towardCenter.Magnitude > 0.01 then
        SetPosition(position + towardCenter.Unit * math.min(dt * 3, towardCenter.Magnitude))
    end
end
