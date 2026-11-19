@server
extends System
className LobbySystem
service Players
var started: boolean = false
on Heartbeat(dt: number)
    if not started and #Players:GetPlayers() >= 2 then
        started = true
        WaveSystem.StartMatch()
    end
end
