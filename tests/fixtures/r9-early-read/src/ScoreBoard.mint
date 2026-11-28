@server
extends System
className ScoreBoard
@replicated var round: number = 0
@replicated var phase: Phase = Phase.Lobby
@replicated var leader: string? = nil
@replicated var startedAt: number = os.time()
@replicated var names: { string } = {}
func Add(name: string)
    table.insert(names, name)
    replicate(names)
    round += 1
end
