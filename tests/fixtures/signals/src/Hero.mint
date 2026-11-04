--!strict
className Hero
extends Combatant
signal Jumped(height: number)

func Jump(height: number)
    Jumped:Fire(height)
end

on Hit(amount, reason)
    assert(reason == "test")
    total += amount * 10
end

func GetEmitter(): any
    return external
end

on GetEmitter().Ping(value: number)
    total += value * 100
end

on Refer(target)
    total += target.amount
end
