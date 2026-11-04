--!strict
className Warrior
static var count := 0
private static var hidden := 1
static var initial: number = count + hidden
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
    count += hidden
end
func Damage(amount: number)
    hp -= amount
    BonusHeal()
end
