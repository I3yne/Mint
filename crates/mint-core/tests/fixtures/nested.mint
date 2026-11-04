--!strict
className Wanderer
@ready
private reactive var health: number = 100
func Update(dt: number)
    local match = 1
    local value = obj.match
    for i = 1, 3 do
        if i > 1 then
            repeat
                local callback = function() return health end
                health -= dt
            until health < 5
        end
    end
end
