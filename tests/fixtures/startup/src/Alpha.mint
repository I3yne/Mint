--!strict
className Alpha
on PreStartup()
    Recorder.Record("alpha-pre")
end
on Startup() after Beta
    Recorder.Record("alpha-startup")
end
on PostStartup()
    Recorder.Record("alpha-post")
end
