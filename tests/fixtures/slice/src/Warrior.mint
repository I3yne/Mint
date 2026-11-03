--!strict
className Warrior
static var count := 0
var hp := 100
private var secret: number = 2
var enabled := true
var bonus: number = math.abs(-3)
func _init(start: number)
    hp = start
end
func Heal(amount: number = 5)
    hp += amount
end
func SetEnabled(value: boolean = true)
    enabled = value
end
private func BonusHeal()
    hp += 5
end
static func BumpCount()
    count += 1
end
func Damage(amount: number)
    hp -= amount
    BonusHeal()
end
