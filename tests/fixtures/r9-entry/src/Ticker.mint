className Ticker
var target: Ticker?
var ticks: number = 0

on Heartbeat(dt: number)
    ticks += 1
    print(target.ticks + dt)
end
