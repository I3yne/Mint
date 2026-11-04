--!strict
@server
className CombatService

on Startup()
    print("Combat is ready")
end

func Spawn(): Combatant
    return Combatant.new()
end
