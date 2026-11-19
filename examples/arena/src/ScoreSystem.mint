@server
extends System
className ScoreSystem
@replicated reactive var score: number = 0
@replicated reactive var wave: number = 0
@replicated reactive var phase: MatchPhase = MatchPhase.Lobby
func BeginWave()
    wave += 1
    phase = MatchPhase.Playing
end
func AddScore(amount: number)
    score += amount
end
