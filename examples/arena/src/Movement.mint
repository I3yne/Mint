@server
extends Component
className Movement
var distance: number = 0
on Heartbeat(dt: number)
    distance += dt
end
