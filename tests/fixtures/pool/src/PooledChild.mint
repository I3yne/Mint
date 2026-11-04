--!strict
className PooledChild
extends BaseThing
pooled
var ChildValue: number = 4
func _init()
    maid:Add(function() table.insert(Events, "clean") end)
end
override func _destroy()
    self:Destroy()
    table.insert(Events, "child")
    super._destroy()
end
