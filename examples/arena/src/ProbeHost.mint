@server
className ProbeHost
use ProbeMixin
implements ProbeContract
has owned := ProbeOwned.new() delegates Add
func _init()
    ProbeTrace.Mark("host.init")
end
func _ready()
    ProbeTrace.Mark("host.ready")
end
func Work(): number
    return 7
end
func _destroy()
    ProbeTrace.Mark("host.destroy")
end
