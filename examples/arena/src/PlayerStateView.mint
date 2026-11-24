@client
@bind(PlayerState)
className PlayerStateView
var displayedUserId: number = 0
var displayedScore: number = 0
var displayedAlive: boolean = true
func _init()
    displayedUserId = target.userId
    displayedScore = target.score
    displayedAlive = target.alive
end
on target.ScoreChanged(new: number, old: number)
    displayedScore = new
end
on target.AliveChanged(new: boolean, old: boolean)
    displayedAlive = new
end
