@client
extends System
className ArenaInput
on Startup()
    local fireKeys: {EnumItem} = { Enum.UserInputType.MouseButton1, Enum.KeyCode.ButtonR2 }
    local respawnKeys: {EnumItem} = { Enum.KeyCode.R, Enum.KeyCode.ButtonY }
    Input.bind("Shoot", fireKeys, true)
    Input.bind("Respawn", respawnKeys, true)
    Input.Shoot:Connect(function(pressed: boolean)
        if pressed then
            local camera = workspace.CurrentCamera
            if camera then
                ArenaRemote.Shoot({ direction = camera.CFrame.LookVector })
            end
        end
    end)
    Input.Respawn:Connect(function(pressed: boolean)
        if pressed then ArenaRemote.Respawn() end
    end)
end
