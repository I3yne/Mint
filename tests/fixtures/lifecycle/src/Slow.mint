--!strict
className Slow
var done := false
func _ready()
    task.wait(0.05)
    done = true
end
