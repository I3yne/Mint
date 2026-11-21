@server
className ProbeOwned
func Add(value: number): number
    return value + 1
end
func _destroy()
    ProbeTrace.Mark("owned.destroy")
end
