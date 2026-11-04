--!strict
className Pooled
pooled 2
tags Enemy
tracked tags Enemy
dynamic tags
var Value: number = 10
var Values: {number} = {1}
var cleanup: number = 0
signal Changed(value: number)
func _init(__mint_generation: number)
    Value = __mint_generation
end
func _destroy()
    cleanup += 1
end
on Changed(value: number)
    Value += value
end
