@server
@replicated
className Enemy
pooled 32
tags Enemy
use Health, Movement
implements Damageable

@replicated var hp: number = 100

func SetHp(value: number)
    hp = value
end
