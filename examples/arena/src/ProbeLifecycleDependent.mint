@server
extends System
className ProbeLifecycleDependent
var observedReady: boolean = false
func _ready()
    observedReady = ProbeLifecycleBase.ready
end
on Shutdown()
    ProbeLifecycleBase.Record("dependent")
end
