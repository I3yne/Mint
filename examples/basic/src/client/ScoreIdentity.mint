--!strict
@client
className ScoreIdentity

func Identity(value: typeof(Score.new())): typeof(Score.new())
    return value
end
