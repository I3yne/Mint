--!strict
@server
@replicated(rate = 20)
className MeasureObject
@replicated var a: number = 0
@replicated var b: number = 0
@replicated var c: number = 0
func Tick(fields: number)
    a += 1
    if fields >= 2 then b += 1 end
    if fields >= 3 then c += 1 end
end
