--!strict
className Base
var order: {string} = {}
@ready var baseReady := 2
@ready var nextReady: number = baseReady + 1

func _init()
    super._init()
    assert(Object.is(self))
    table.insert(order, "init")
    maid:Add(function() table.insert(order, "clean") end)
end

func _ready()
    assert(baseReady == 2 and nextReady == 3)
    table.insert(order, "ready")
end

func _destroy()
    super._destroy()
    table.insert(order, "parent")
end

func IsObject(value: Object): boolean
    return Object.is(value)
end
