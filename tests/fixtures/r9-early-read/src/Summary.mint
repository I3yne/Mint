className Summary
static func Describe(): string
    return "started " .. tostring(ScoreBoard.startedAt)
end
static func Safe(): string
    if ScoreBoard.isReady() then
        return "started " .. tostring(ScoreBoard.startedAt)
    end
    return "waiting"
end
