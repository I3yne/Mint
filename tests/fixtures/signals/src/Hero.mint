--!strict
className Hero
extends Combatant
signal Jumped(height: number)

func Jump(height: number)
    Jumped:Fire(height)
end
