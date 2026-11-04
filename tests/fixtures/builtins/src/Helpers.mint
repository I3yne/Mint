--!strict
className Helpers
func Schedule(callback: () -> ()): Timer.Handle
    return Timer.after(0.5, callback)
end
func MakeSpring(): Spring.Spring<number>
    return Spring.critical(0, 100)
end
func TweenPart(part: Instance, info: TweenInfo): Tween
    return TweenHelper.play(part, info, { Transparency = 1 })
end
