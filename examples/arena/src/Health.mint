@server
extends Component
className Health
requires var hp: number
requires func SetHp(value: number)

func Damage(amount: number)
    SetHp(math.max(0, hp - amount))
end
