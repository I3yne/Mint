@server
className ProbeTicker
var target: ProbeTicker?
var ticks: number = 0
var fault: number = 0

on Heartbeat(dt: number)
    ticks += 1
    if fault == 1 then
        fault = 0
        ticks = target.ticks + 1
    elseif fault == 2 then
        fault = 0
        error("probe failure 4711, raised on purpose")
    end
end
