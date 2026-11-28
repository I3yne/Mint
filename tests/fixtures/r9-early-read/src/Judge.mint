@server
className Judge
static func Elapsed(): number
    return os.time() - ScoreBoard.startedAt
end
