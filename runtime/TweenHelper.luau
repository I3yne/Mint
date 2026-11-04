--!strict
local Services = require(script.Parent.Services)
local TweenHelper = {}
function TweenHelper.play(instance: Instance, info: TweenInfo, goals: {[string]: any}, maid: any?): Tween
    local tween: Tween = Services.get("TweenService"):Create(instance, info, goals)
    if maid then maid:Add(function() tween:Cancel() end) end
    tween:Play()
    return tween
end
return TweenHelper
