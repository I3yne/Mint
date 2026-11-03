--!strict
className Counter
private var count := 0
func Increment()
    Bump()
end
private func Bump()
    count += 1
end
func Get(): number
    return count
end
