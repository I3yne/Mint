@server
@replicated(rate = 5)
className ProbeSlow
@replicated var value: number = 0
func Tick()
    value += 1
end
