className ArenaMath
static func IsValidDirection(direction: Vector3, tolerance: number): boolean
    if direction.X ~= direction.X or direction.Y ~= direction.Y or direction.Z ~= direction.Z then return false end
    if math.abs(direction.X) >= math.huge or math.abs(direction.Y) >= math.huge or math.abs(direction.Z) >= math.huge then return false end
    return math.abs(direction.Magnitude - 1) <= tolerance
end
static func RaySphere(origin: Vector3, direction: Vector3, center: Vector3, radius: number, maxDistance: number): boolean
    local offset = center - origin
    local projection = offset:Dot(direction)
    local perpendicularSquared = offset:Dot(offset) - projection * projection
    local radiusSquared = radius * radius
    if perpendicularSquared > radiusSquared then return false end
    local halfChord = math.sqrt(radiusSquared - perpendicularSquared)
    local nearDistance = projection - halfChord
    local farDistance = projection + halfChord
    local distance = nearDistance
    if distance < 0 then distance = farDistance end
    return distance >= 0 and distance <= maxDistance
end
