--!strict
className Beta
on Startup()
    Recorder.Record("beta-start")
    -- Deliberately yields so startupWarnSeconds (0.001s here) trips and the
    -- owner can see that a slow handler delays, but does not cancel, the phase.
    task.wait(0.02)
    Recorder.Record("beta-end")
end
