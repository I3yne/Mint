@server
extends System
className ScoreSystem
@replicated reactive var score: number = 0
@replicated reactive var wave: number = 0
@replicated reactive var phase: MatchPhase = MatchPhase.Lobby
func BeginMatch()
    score = 0
    wave = 0
    phase = MatchPhase.Playing
end
func BeginWave()
    wave += 1
    phase = MatchPhase.Playing
end
func AddScore(amount: number)
    if phase ~= MatchPhase.Playing then return end
    score += amount
end
func SetPhase(value: MatchPhase)
    phase = value
end
func FinishWon()
    if phase == MatchPhase.Playing then phase = MatchPhase.Won end
end
func FinishLost()
    if phase == MatchPhase.Playing then phase = MatchPhase.Lost end
end
