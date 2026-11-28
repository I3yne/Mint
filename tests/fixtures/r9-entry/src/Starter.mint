className Starter
static var count: number = 0

static func Count(items: {number}?): number
    return #items
end

on Startup()
    count = Starter.Count(nil)
end
