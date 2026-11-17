@server
className Final
on Shutdown()
    if false then Last._ready() end
    First.trace ..= "ordinary-shutdown,"
end
