className Slow
static var done: boolean = false

on Startup()
    task.wait(0.05)
    done = true
end
