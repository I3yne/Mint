className Faulty
var target: any = nil
var count: number = 0
var label: string = "x"
var items: {[string]: any} = {}

func IndexNil(): any
    return target.Name
end
func IndexNilField(): any
    return items.missing.Name
end
func CallNil(): any
    return target()
end
func CallNilField(): any
    return items.missing()
end
func CallNilMethod(): any
    return items:Missing()
end
func ArithNil(): any
    return target + 1
end
func ArithNilField(): any
    return count + items.missing
end
func CompareNil(): any
    return target < 1
end
func CompareNilField(): any
    return count < items.missing
end
func ConcatNil(): any
    return label .. target
end
func LengthNil(): any
    return #target
end
func WrongTypeMath(): any
    return math.floor(label :: any)
end
func WrongTypeString(): any
    return string.rep(items :: any, 2)
end
func WrongTypeInsert(): any
    return table.insert(target, 1)
end
func MissingArg(): any
    return (math.floor :: any)()
end
func IndexNumber(): any
    return (count :: any).Name
end
func IndexString(): any
    return (label :: any).Name.Other
end
func CallNumber(): any
    return (count :: any)()
end
func CallTable(): any
    return (items :: any)()
end
func ArithString(): any
    return (label :: any) + 1
end
func ArithTable(): any
    return (items :: any) + 1
end
func CompareMixed(): any
    return (count :: any) < label
end
func AssignIndexNil()
    target.Name = 1
end
func NilKey()
    items[target] = 1
end
func MissingKeyRead(): any
    return items.missing
end
func UserError()
    error("custom failure")
end
func UserErrorTable()
    error({ code = 7 })
end
func AssertFail()
    assert(target, "target must be set")
end
func AssertFailNoMessage()
    assert(target)
end
func IterNil()
    for _, v in target do print(v) end
end
func IpairsNil()
    for _, v in ipairs(target) do print(v) end
end
func MethodOnNil(): any
    return target:GetChildren()
end
func Nested(): any
    return IndexNil()
end
