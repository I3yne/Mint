--!strict
@client
className ClientOnly
var log: {string} = {}
func _init(destination: {string})
    log = destination
end
on Heartbeat(dt) priority -2
    table.insert(log, "ClientOnly:" .. dt)
end
