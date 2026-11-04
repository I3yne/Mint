--!strict
@client
className ClientChecker
func Check(value: any): boolean
    return value is ScoreCard
end
