@server
extends System
className ProbeLifecycleBase
var ready: boolean = false
var shutdownOrder: {string} = {}
func _ready()
    task.wait(0.1)
    ready = true
end
func Record(name: string)
    table.insert(shutdownOrder, name)
end
on Shutdown()
    Record("base")
    if #shutdownOrder == 2 and shutdownOrder[1] == "dependent" and shutdownOrder[2] == "base" then
        print("RESULT S54-SHUTDOWN: PASS dependent,base")
    else
        print("RESULT S54-SHUTDOWN: FAIL observed=" .. table.concat(shutdownOrder, ",") .. " expected=dependent,base")
    end
end
