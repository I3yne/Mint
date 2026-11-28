className Gauge
reactive var level: number = 0
var notified: number = 0

on LevelChanged(new: number, old: number)
    notified += 1
    if new > 10 then
        level = 10
    end
end

func Set(value: number)
    level = value
end
