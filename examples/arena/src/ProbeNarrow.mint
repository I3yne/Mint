--!strict
@server
className ProbeNarrow
static func Read(value: ProbeContract?): number
    if value is ProbeHost then
        return value.marker
    end
    return 0
end
