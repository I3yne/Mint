--!strict
@server
className ScoreManager
var score := Score.new()

func Award(amount: number): number
    score:Add(amount)
    return score:Get()
end
