--!strict
className Gamma
extends Alpha
on Heartbeat(dt) after Alpha
    table.insert(log, "Gamma:" .. dt)
end
