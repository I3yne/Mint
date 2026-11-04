--!strict
className ReactiveUnit
reactive var health := 100
var changes := 0

on HealthChanged(new, old)
    assert(new ~= old)
    changes += 1
    if new < 0 then
        health = 0
    end
end

func Hurt(value: number)
    health -= value
end

func SetHealth(value: number)
    self.health = value
end

func SetIndexed(value: number)
    self["health"] = value
end

