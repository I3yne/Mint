--!strict
className Beta
on Startup()
    Recorder.Record("beta-start")
    task.wait(0.02)
    Recorder.Record("beta-end")
end
