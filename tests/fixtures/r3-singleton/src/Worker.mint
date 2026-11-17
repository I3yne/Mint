--!strict
@server
className Worker
static func Run()
    World.score += 2
    World.items[1] = 3
end
static func Shadow()
    do
        local World = { score = 3 }
        World.score += 5
    end
end
