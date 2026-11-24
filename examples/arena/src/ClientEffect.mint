@client
className ClientEffect
pooled 64
var visual: Part? = nil
var serial: number = 0
func Play(origin: Vector3, direction: Vector3)
    local part = visual
    if not part then
        part = Instance.new("Part")
        part.Name = "MintShotTracer"
        part.Anchored = true
        part.CanCollide = false
        part.Size = Vector3.new(0.12, 0.12, 3)
        part.Parent = workspace
        visual = part
    end
    serial += 1
    local token = serial
    part.Position = origin + direction * 4
    part.Transparency = 0.15
    task.delay(0.08, function()
        if serial == token then self:Destroy() end
    end)
end
func _destroy()
    if visual then visual.Transparency = 1 end
end
