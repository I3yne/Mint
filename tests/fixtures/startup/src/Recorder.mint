--!strict
className Recorder
static var entries: {string} = {}
static func Record(value: string)
    table.insert(entries, value)
    -- Visible in the Studio Output window so startup order is readable without
    -- attaching a debugger (S07).
    print(`[startup] {value}`)
end
static func IsStarted(): boolean
    return Mint.started
end
