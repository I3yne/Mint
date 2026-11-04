--!strict
className Combatant
signal Hit(amount: number, reason: string)
signal Empty()
signal Refer(target: Payload)

func HitNow(amount: number)
    Hit:Fire(amount, "test")
end

var total := 0
var external: any

func _init(source: any)
    self.external = source
end

on Hit(amount, reason)
    assert(reason == "test")
    total += amount
end
