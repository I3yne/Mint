@server
extends System
className First
var trace: string = ""
signal Ping()
on Ping()
    trace ..= "ping,"
end
func _init()
    trace ..= "init,"
end
on PreStartup()
    trace ..= "pre,"
end
private func _ready()
    trace ..= "ready,"
    task.wait()
    trace ..= "ready-end,"
end
on Startup()
    trace ..= "startup,"
end
on Heartbeat(deltaTime) after Ticker
    trace ..= tostring(deltaTime) .. ","
end
on RunService.Heartbeat(deltaTime)
    trace ..= "expr,"
end
on Shutdown()
    trace ..= "shutdown,"
end
reactive var score: number = 0
func Add(value: number)
    score += value
end
func Describe(value: State): string
    match value
    case State.Idle
        return "waiting"
    case State.Running
        return "running"
    else
        return "unknown"
    end
end
