--!strict
className Runner
var state: State = State.Idle
func Set(value: State)
    state = value
end
func Make(): Hit
    return Hit.new("target")
end
