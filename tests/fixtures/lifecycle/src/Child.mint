--!strict
className Child
extends Base
@ready var childReady: number = baseReady + 4

override func _destroy()
    table.insert(order, "child")
end
