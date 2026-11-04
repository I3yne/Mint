--!strict
className ReactiveRunner
reactive var state: State = State.Idle
func Change(value: State)
    state = value
end
