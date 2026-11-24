@server
@replicated
className PlayerState
@replicated var userId: number = 0
@replicated var score: number = 0
@replicated var alive: boolean = true
func Initialize(id: number)
    userId = id
    score = 0
    alive = true
end
func AddScore(amount: number)
    if alive then score += amount end
end
func Reset()
    score = 0
    alive = true
end
