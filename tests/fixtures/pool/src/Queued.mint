--!strict
className Queued
pooled
var ReadyCalls: number = 0
func _ready()
    task.wait(0.03)
    ReadyCalls += 1
end
