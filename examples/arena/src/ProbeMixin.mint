@server
extends Component
className ProbeMixin
func _init()
    ProbeTrace.Mark("component.init")
end
func _ready()
    ProbeTrace.Mark("component.ready")
end
func _destroy()
    ProbeTrace.Mark("component.destroy")
end
func Explode()
    error("S55 component traceback")
end
