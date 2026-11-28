@server
className ProbeLoadA
static var startedAt: number = 0
static var frame: number = 0

on Heartbeat(dt: number)
    frame += 1
    startedAt = os.clock()
end
