@server
@replicated
className Enemy
use Health

@replicated var hp: number = 100

func SetHp(value: number)
    hp = value
end
