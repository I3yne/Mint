@client
extends System
className ClientSystem
var count: number = 0
signal Ping()
on Ping()
    count += 1
end
func _ready()
    count += 10
end
