@server
className ProbeLoadC
static var active: boolean = false
static var total: number = 0
static var samples: number = 0
static var misordered: number = 0
static var seenFrame: number = 0

on Heartbeat(dt: number)
    if not active then
        return
    end
    if ProbeLoadA.frame == seenFrame then
        misordered += 1
        return
    end
    seenFrame = ProbeLoadA.frame
    total += os.clock() - ProbeLoadA.startedAt
    samples += 1
end
