--!strict
className Recorder
static var entries: {string} = {}
static func Record(value: string)
    table.insert(entries, value)
end
static func IsStarted(): boolean
    return Mint.started
end
