@server
extends System
className PlayerStateSystem
service Players
var states: {PlayerState} = {}
func Find(userId: number): PlayerState?
    for _, state in ipairs(states) do
        if state.userId == userId then return state end
    end
    return nil
end
func Award(userId: number, amount: number)
    local state = Find(userId)
    if state then state:AddScore(amount) end
end
func ResetMatchStats()
    for _, state in ipairs(states) do state:Reset() end
end
func AddPlayer(player: Player)
    if Find(player.UserId) then return end
    local state = PlayerState.new()
    state:Initialize(player.UserId)
    table.insert(states, state)
end
on Startup()
    for _, player in ipairs(Players:GetPlayers()) do AddPlayer(player) end
end
on Players.PlayerAdded(player: Player)
    AddPlayer(player)
end
on Players.PlayerRemoving(player: Player)
    for index, state in ipairs(states) do
        if state.userId == player.UserId then
            table.remove(states, index)
            state:Destroy()
            break
        end
    end
end
on Shutdown()
    for _, state in ipairs(states) do state:Destroy() end
    table.clear(states)
end
