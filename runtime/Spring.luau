--!strict
-- Generic damped spring; Position, Target and Velocity use the initial value's type.
export type Spring<T> = { Position: T, Target: T, Velocity: T, Stiffness: number, Damping: number, Step: (self: Spring<T>, dt: number) -> T }
local Spring = {}
local function step(self: any, dt: number): any
    assert(dt >= 0 and dt < math.huge, "Spring dt must be finite and non-negative")
    -- Bound the integration step to improve stability during long frames.
    local steps = math.clamp(math.ceil(dt * 120), 1, 4096)
    local h = dt / steps
    for _ = 1, steps do
        local acceleration = (self.Target - self.Position) * self.Stiffness - self.Velocity * self.Damping
        self.Velocity += acceleration * h
        self.Position += self.Velocity * h
    end
    return self.Position
end
function Spring.new<T>(initial: T, stiffness: number, damping: number): Spring<T>
    local kind = typeof(initial)
    assert(kind == "number" or kind == "Vector2" or kind == "Vector3", "Spring supports number, Vector2, and Vector3")
    assert(stiffness > 0 and stiffness < math.huge and damping >= 0 and damping < math.huge, "invalid spring coefficients")
    return { Position = initial, Target = initial, Velocity = (initial :: any) * 0, Stiffness = stiffness, Damping = damping, Step = step } :: any
end
function Spring.critical<T>(initial: T, stiffness: number): Spring<T>
    return Spring.new(initial, stiffness, 2 * math.sqrt(stiffness))
end
return Spring
