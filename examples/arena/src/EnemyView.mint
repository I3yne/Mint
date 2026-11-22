@client
@bind(Enemy)
className EnemyView
var displayedHp: number = 0
var visual: Part? = nil
func _init()
    displayedHp = target.hp
    local part = Instance.new("Part")
    part.Name = "MintEnemyView"
    part.Shape = Enum.PartType.Ball
    part.Size = Vector3.new(2, 2, 2)
    part.Anchored = true
    part.CanCollide = false
    part.Position = target.position
    part.Parent = workspace
    visual = part
end
on target.HpChanged(new: number, old: number)
    displayedHp = new
end
on Heartbeat(dt: number)
    if visual then
        visual.Position = visual.Position:Lerp(target.position, math.min(dt * 12, 1))
    end
end
func _destroy()
    if visual then
        visual:Destroy()
        visual = nil
    end
end
