--!strict
@server
className ServerChild
extends ScoreCard
var bonus := 2
override func Get(): number
    return super.Get() + bonus
end
