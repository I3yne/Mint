--!strict
@client
className Controller
var Presses: number = 0
var Releases: number = 0
on Input.Jump(pressed: boolean)
    if pressed then
        Presses += 1
    else
        Releases += 1
    end
end
func Configure()
    local inputs: {EnumItem} = { Enum.KeyCode.Space, Enum.UserInputType.MouseButton1, Enum.KeyCode.ButtonA }
    Input.bind("Jump", inputs, true)
end
func Reconfigure()
    Input.rebind("Jump", { Enum.KeyCode.W })
end
