--!strict
@client
className AliasUser
type ScoreCard = number
var card := ScoreCard.new()
func Identity(value: ScoreCard): number
    return value
end
