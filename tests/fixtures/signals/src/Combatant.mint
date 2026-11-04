--!strict
className Combatant
signal Hit(amount: number, reason: string)
signal Empty()

func HitNow(amount: number)
    Hit:Fire(amount, "test")
end
