--!strict
className Child
extends Base
@ready var childReady: number = baseReady + 4

override func _destroy()
    self:Destroy()
    table.insert(order, "child")
    super._destroy()
end

func Verify(): boolean
    return IsObject(self)
end
