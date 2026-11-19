@server
@replicated(rate = 20)
className ProbeFast
@replicated var value: number = 0
func Tick()
    value += 1
end
