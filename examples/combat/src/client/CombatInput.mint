--!strict
@client
className CombatInput
var Attacks: number = 0

on Input.Attack(pressed: boolean)
    if pressed then
        Attacks += 1
    end
end

func Configure()
    local bindings: {EnumItem} = { Enum.KeyCode.F, Enum.UserInputType.MouseButton1, Enum.KeyCode.ButtonX }
    Input.bind("Attack", bindings, true)
end
