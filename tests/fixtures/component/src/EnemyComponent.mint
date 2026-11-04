--!strict
@component("Enemy")
className EnemyComponent
pooled 2
var Instance: Instance? = nil
func _init(instance: Instance)
    Instance = instance
    maid:Add(function() instance:SetAttribute("Cleaned", true) end)
    if instance:GetAttribute("DelayInit") then task.wait(0.03) end
    if instance:GetAttribute("RemoveOnInit") then
        CollectionService:RemoveTag(instance, "Enemy")
    end
end
