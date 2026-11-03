--!strict
className Matcher
local State = { Idle = "Idle", Run = "Run" }
var state := "Idle"
func Value(): number
    match state
    case State.Idle
        return 1
    case State.Run
        return 2
    else
        return 3
    end
end
