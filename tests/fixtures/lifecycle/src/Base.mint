--!strict
className Base
var order: {string} = {}
@ready var baseReady := 2
@ready var nextReady: number = baseReady + 1

func _init()
    table.insert(order, "init")
end

func _ready()
    assert(baseReady == 2 and nextReady == 3)
    table.insert(order, "ready")
end

func _destroy()
    table.insert(order, "parent")
end
