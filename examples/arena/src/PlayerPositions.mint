@server
className PlayerPositions
static func Get(player: Player): Vector3?
    local character = player.Character
    if not character then return nil end
    local root = character:FindFirstChild("HumanoidRootPart")
    if not root then return nil end
    return root.Position
end
