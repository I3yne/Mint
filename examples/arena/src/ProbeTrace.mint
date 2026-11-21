@server
extends System
className ProbeTrace
var events: {string} = {}
func Reset()
    table.clear(events)
end
func Mark(value: string)
    table.insert(events, value)
end
