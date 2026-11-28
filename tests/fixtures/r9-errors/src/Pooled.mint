className Pooled
pooled 2
var hp: number = 10
var name: string = "p"

func ReadAfterDestroy(): number
    return hp + 1
end
func Describe(): string
    return name .. tostring(hp) .. name
end
