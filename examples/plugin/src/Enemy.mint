--!strict
@audit("combat")
className Enemy
var Health: number = 100
func _init()
end
func TakeDamage(amount: number): number
	Health -= amount
	return Health
end
