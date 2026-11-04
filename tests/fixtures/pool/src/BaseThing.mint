--!strict
className BaseThing
var ParentValue: number = 3
var Events: {string} = {}
func _destroy()
    ParentValue += 1
    table.insert(Events, "parent")
end
signal Ping(amount: number)
on Ping(amount: number)
    ParentValue += amount
end
