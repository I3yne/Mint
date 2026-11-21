@server
extends System
className Last
func _ready()
    First.trace ..= "dependent,"
end
on PostStartup()
    First.trace ..= "post,"
end
on Shutdown()
    First.trace ..= "last-shutdown,"
end
