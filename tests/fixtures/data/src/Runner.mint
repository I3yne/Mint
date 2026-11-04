--!strict
className Runner
var state: State = State.Idle
func Set(value: State)
    state = value
end
func Make(): Hit
    return Hit.new("target")
end
func Describe(): string
    match state
    case State.Idle
        return "waiting"
    case State.Run, State.Jump
        return "moving"
    end
    return "unreachable"
end
