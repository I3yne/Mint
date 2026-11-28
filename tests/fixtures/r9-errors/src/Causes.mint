className Causes
var partner: Causes? = nil
var payload: any = nil
var pending: number
var steady: number = 1
has bag := Bag.new() delegates Count

func ReadOptional(): any
    return (partner :: any).payload
end
func ReadUnassigned(): number
    return pending + 1
end
func ReadOwned(): number
    return bag.size + Count()
end
func ReadAny(): any
    return payload.Name
end
func CastMiss(value: any): any
    local other = Causes.cast(value)
    return other.payload
end
func FindMiss(parent: any): any
    local child = parent:FindFirstChild("Missing")
    return child.Name
end
func OptionalParam(amount: number?): number
    return (amount :: any) + 1
end
func UntypedParam(amount): number
    return amount + steady
end
func Several(value: any, amount: number?): any
    local other = Causes.cast(value)
    local total = steady + (amount :: any)
    return other.partner, total
end
func NoFacts(): any
    local t = {} :: any
    return t.a.b
end
func Unknown()
    error("custom failure")
end
func WrittenOnly()
    partner = nil
    local t = {} :: any
    t.a.b = 1
end
