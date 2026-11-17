@server
className Ticker
on Heartbeat(deltaTime: number)
    First.trace ..= "ticker,"
end
