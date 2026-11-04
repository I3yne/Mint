--!strict
className Score
var points := 0

func Add(amount: number)
    points += amount
end

func Get(): number
    return points
end
