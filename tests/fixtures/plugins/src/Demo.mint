--!strict
@decorate("Boss")
className Demo
@mark("health")
var Value: number = 1
func _init()
    assert(Added == 7)
    table.insert(Order, "user:init")
end
func _ready()
    table.insert(Order, "user:ready")
end
func _destroy()
    table.insert(Order, "user:destroy")
end
@trace("reads") func Read(): number
    return Added + Value
end
