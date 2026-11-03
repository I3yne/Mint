--!strict
@client
className ClientTypeOnly
func Get(card: ScoreCard): number
    local value: ScoreCard = card
    return value.score
end
