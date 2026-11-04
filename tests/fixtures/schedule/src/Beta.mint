--!strict
className Beta
var log: {string} = {}
func _init(destination: {string})
    log = destination
end
on Heartbeat(dt) priority -1
    table.insert(log, "Beta:" .. dt)
end
