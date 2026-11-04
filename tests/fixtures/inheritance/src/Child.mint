--!strict
className Child
extends Base
var bonus := 10
override func Move(amount: number): number
    return super.Move(amount) + bonus
end
func Health(): number
    return hp
end
func AddDefault(value: number = hp)
    hp += value
end
