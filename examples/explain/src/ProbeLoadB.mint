@server
className ProbeLoadB
var travelled: number = 0

on Heartbeat(dt: number)
    travelled += dt
end
