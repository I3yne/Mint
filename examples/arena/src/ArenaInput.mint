@client
extends System
className ArenaInput
on Startup()
    local fireKeys: {EnumItem} = { Enum.UserInputType.MouseButton1, Enum.KeyCode.ButtonR2 }
    local restartKeys: {EnumItem} = { Enum.KeyCode.R, Enum.KeyCode.ButtonY }
    Input.bind("Shoot", fireKeys, true)
    Input.bind("Restart", restartKeys, true)
    Input.Shoot:Connect(function(pressed: boolean)
        if pressed then
            local camera = workspace.CurrentCamera
            if camera then
                local direction = camera.CFrame.LookVector
                ClientEffect.new():Play(camera.CFrame.Position, direction)
                ArenaRemote.Shoot({ direction = direction })
            end
        end
    end)
    Input.Restart:Connect(function(pressed: boolean)
        if pressed then ArenaRemote.Restart() end
    end)
end
