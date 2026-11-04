--!strict
className Child
extends Base

override func _destroy()
    table.insert(order, "child")
end
