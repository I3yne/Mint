--!strict
className Alpha
on PreStartup()
    Recorder.Record("pre")
end
on Startup() after Beta
    Recorder.Record("alpha")
end
on PostStartup()
    Recorder.Record("post")
end
