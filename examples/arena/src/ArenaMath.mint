className ArenaMath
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
