--!strict
className Base
var order: {string} = {}

func _init()
    table.insert(order, "init")
end

func _ready()
    table.insert(order, "ready")
end

func _destroy()
    table.insert(order, "parent")
end
