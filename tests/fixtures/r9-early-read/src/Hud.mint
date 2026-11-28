@client
extends System
className Hud
var shown: number = 0
on Startup()
    shown = ScoreBoard.round
    print(ScoreBoard.phase, ScoreBoard.leader)
    print(ScoreBoard.startedAt + 1)
    ScoreBoard.onReady(function()
        print(#ScoreBoard.names, ScoreBoard.startedAt)
    end)
end
func Refresh()
    if not ScoreBoard.isReady() then
        return
    end
    shown = #ScoreBoard.names
end
func Count(): number
    return #ScoreBoard.names
end
func Wait(): number
    while not ScoreBoard.isReady() do
        task.wait()
    end
    return ScoreBoard.startedAt
end
