@client
@bind(Enemy)
className EnemyView
var displayedHp: number = 0
func _init()
    displayedHp = target.hp
end
on target.HpChanged(new: number, old: number)
    displayedHp = new
end
