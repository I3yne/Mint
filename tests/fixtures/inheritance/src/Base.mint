--!strict
className Base
local DEFAULT = 20
static var count := 7
var hp: number = DEFAULT
var stats: { score: number } = { score = 3 }
private var secret := 2
func _init(start: number)
    hp = start
end
func Move(amount: number): number
    hp += amount
    return hp + secret
end
static func Twice(x: number): number
    return x * 2
end
