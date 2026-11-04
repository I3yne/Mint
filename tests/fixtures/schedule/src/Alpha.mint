--!strict
className Alpha
var log: {string} = {}
func _init(destination: {string})
    log = destination
end
on Heartbeat(dt) after Beta
    table.insert(log, "Alpha:" .. dt)
end
