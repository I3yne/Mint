--!strict
local Shapes = {} :: any; Shapes.__index = Shapes;





local function __def_rgb() return Color3.fromRGB(255, 0, 0) end
local function __def_size() return UDim2.new(0, 10, 0, 20) end
local function __def_part() return Instance.new("Part") end
-- [mint] generated
export type Shapes = { origin: Vector3, position: Vector3, axes: Vector2, transform: CFrame, tint: Color3, rgb: Color3, size: UDim2, part: Part }
type ShapesInternal = Shapes & {  }
function Shapes.new(): Shapes
    local self = (setmetatable({ origin = Vector3.zero, position = Vector3.new(1, 2, 3), axes = Vector2.one, transform = CFrame.identity, tint = Color3.new(1, 0, 0), rgb = __def_rgb(), size = __def_size(), part = __def_part() } :: any, Shapes) :: any) :: ShapesInternal
    return self
end
function Shapes.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Shapes or (type(mt) == "table" and mt.__parent == Shapes)
end
function Shapes.cast(obj: any): Shapes?
    if Shapes.is(obj) then return obj :: Shapes end
    return nil
end
type ShapesClass = { new: () -> Shapes, is: (obj: any) -> boolean, cast: (obj: any) -> Shapes? }
return Shapes :: ShapesClass
