--!strict
className Combatant
pooled 8
tags Combatant
dynamic tags
tracked tags Combatant, Enraged
reactive var Health: number = 100
var State: CombatState = CombatState.Idle
var Elapsed: number = 0
signal Hit(amount: number)

func ApplyDamage(record: DamageRecord)
    Health -= record.amount
    if Health <= 0 then
        State = CombatState.Defeated
    else
        State = record.state
    end
    Hit:Fire(record.amount)
end

func Enrage()
    AddTag("Enraged")
end

func Describe(): string
    local description: string = "unknown"
    match State
    case CombatState.Idle
        description = "waiting"
    case CombatState.Fighting
        description = "fighting"
    case CombatState.Defeated
        description = "defeated"
    end
    return description
end

on Heartbeat(dt)
    Elapsed += dt
end
