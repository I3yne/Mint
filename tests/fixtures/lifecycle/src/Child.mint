--!strict
className Child
extends Base
@ready var childReady: number = baseReady + 4

override func _destroy()
    self:Destroy()
    table.insert(order, "child")
end
