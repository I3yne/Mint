@server
className ProbeHost
use ProbeMixin
implements ProbeContract
has owned := ProbeOwned.new() delegates Add
var marker: number = 7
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
