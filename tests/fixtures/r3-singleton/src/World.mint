--!strict
@server
extends System
className World
@replicated reactive var score: number = 1
@replicated var items: { number } = {}
func Add()
    score += 1
    table.insert(items, 7)
end
func _init()
    Add()
end
func AliasWrite()
    local alias = items
    alias[1] = 99
    replicate(items)
end
