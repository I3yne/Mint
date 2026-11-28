-- Round 9 M2: the runtime explain engine, on messages the Luau VM itself
-- produces here. Nothing below types an error text for the VM: each mistake is
-- made for real under pcall and the message that came back is what is tested.
local Explain = require("../../runtime/Explain")

local function check(condition: any, label: string)
    if not condition then error("FAIL: " .. label, 2) end
end
local function equal(actual: any, expected: any, label: string)
    if actual ~= expected then
        error(`FAIL: {label}: expected {tostring(expected)}, got {tostring(actual)}`, 2)
    end
end

local chunk = debug.info(1, "s")
local none: any = nil
local items: any = {}
local text: any = "x"
local count: any = 1

-- Each mistake with the category the engine must give it and the name the
-- message quotes (the indexed key or the missing method), if any.
local mistakes: { { any } } = {
    { "index nil", function() return none.Name end, "nil", "Name" },
    { "index nil through a missing key", function() return items.missing.Name end, "nil", "Name" },
    { "assign through nil", function() none.Name = 1 end, "nil", "Name" },
    { "method on nil", function() return none:GetChildren() end, "nil", "GetChildren" },
    { "index nil with a number", function() return none[1] end, "nil", nil },
    { "call nil", function() return none() end, "nil", nil },
    { "call a missing key", function() return items.missing() end, "nil", nil },
    { "missing method", function() return items:Missing() end, "method", "Missing" },
    { "nil + number", function() return none + 1 end, "nil", nil },
    { "number + nil", function() return count + items.missing end, "nil", nil },
    { "-nil", function() return -none end, "nil", nil },
    { "nil < number", function() return none < 1 end, "nil", nil },
    { "number < nil", function() return count < items.missing end, "nil", nil },
    { "nil <= number", function() return none <= 1 end, "nil", nil },
    { "string .. nil", function() return text .. none end, "nil", nil },
    { "nil .. string", function() return none .. text end, "nil", nil },
    { "#nil", function() return #none end, "nil", nil },
    { "iterate nil", function() for _ in none do end end, "nil", nil },
    { "ipairs(nil)", function() return ipairs(none) end, "nil", nil },
    { "table.insert(nil, 1)", function() return table.insert(none, 1) end, "nil", nil },
    { "math.max(1, nil)", function() return math.max(1, none) end, "nil", nil },
    { "for limit nil", function() for _ = 1, none do end end, "nil", nil },
    { "nil table key", function() items[none] = 1 end, "nil", nil },
    { "missing argument", function() return (math.floor :: any)() end, "nil", nil },
    { "math.floor(string)", function() return math.floor(text) end, "type", nil },
    { "string.rep(table)", function() return string.rep(items, 2) end, "type", nil },
    { "index a number", function() return count.Name end, "type", nil },
    { "call a number", function() return count() end, "type", nil },
    { "call a table", function() return items() end, "type", nil },
    { "string + number", function() return text + 1 end, "type", nil },
    { "number < string", function() return count < text end, "type", nil },
    { "table .. string", function() return items .. text end, "type", nil },
    { "#number", function() return #count end, "type", nil },
    { "iterate a number", function() for _ in count do end end, "type", nil },
    { "custom error", function() error("custom failure") end, nil, nil },
    { "assert with a message", function() assert(none, "target must be set") end, nil, nil },
    { "assert without one", function() assert(none) end, nil, nil },
}

print("explain: every VM message is classified, with its position")
local messages: { [string]: string } = {}
for _, mistake in mistakes do
    local label, body, category, key = mistake[1], mistake[2], mistake[3], mistake[4]
    local ok, message = pcall(body)
    check(not ok, label .. " fails")
    messages[label] = message
    local from, line, rest = Explain.parse(message)
    equal(from, chunk, label .. ": the chunk is this file")
    check(type(line) == "number" and line > 0, label .. ": the line is a number")
    check(not string.find(rest, chunk, 1, true), label .. ": the text has no position left in it")
    local foundCategory, foundKey = Explain.classify(rest)
    equal(foundCategory, category, label .. ": category of '" .. rest .. "'")
    equal(foundKey, key, label .. ": quoted name of '" .. rest .. "'")
end

print("explain: values that are not positioned strings")
do
    local value = { code = 7 }
    local ok, message = pcall(function() error(value) end)
    check(not ok and message == value, "a table error arrives as the table")
    local from, line, rest = Explain.parse(message)
    check(from == nil and line == nil and rest == tostring(value), "a table error has no position")
    local _, bare = pcall(function() error("no position", 0) end)
    from, line, rest = Explain.parse(bare)
    check(from == nil and line == nil and rest == "no position", "error(text, 0) has no position")
    equal(#Explain.causes(message), 0, "a table error has no causes")
    equal(#Explain.causes(bare), 0, "an error without a position has no causes")
end

-- Facts as the compiler writes them, for a class whose one method covers every
-- line of this file.
local function register(facts: { any }, fields: { [string]: string }?)
    Explain.reset()
    -- name, first line, last line, then three strings per fact.
    local packed = { "Show", "1", "100000" }
    for _, fact in facts do
        table.insert(packed, fact[1])
        table.insert(packed, fact[2] or "")
        table.insert(packed, if fact[3] == nil then "" else tostring(fact[3]))
    end
    Explain.register(chunk, {
        class = "Hud", file = "src/Hud.mint", side = "client", lines = 100000, parent = nil,
        fields = fields or {},
        methods = { packed },
    })
    Explain.register("elsewhere/Enemy", {
        class = "Enemy", file = "src/Enemy.mint", side = "shared", lines = 9, parent = "Base",
        fields = { hp = "" }, methods = { { "Hit", "3", "5" } },
    })
    Explain.register("elsewhere/Base", {
        class = "Base", file = "src/Base.mint", side = "shared", lines = 9, parent = nil,
        fields = { id = "" }, methods = { { "Describe", "3", "5" } },
    })
end

local every: { string } = {}
local function causes(label: string): { string }
    local found = Explain.causes(messages[label])
    for _, cause in found do
        table.insert(every, cause)
    end
    return found
end

print("explain: no facts, no causes")
register({})
for _, mistake in mistakes do
    if mistake[3] ~= "method" then equal(#causes(mistake[1]), 0, mistake[1] .. " without facts") end
end

print("explain: each kind of fact gives its cause for a nil message, and only then")
local nilFacts: { { any } } = {
    { { "c", "Enemy", 3 }, "`Enemy.cast(...)` on line 3 returns nil when its argument is not an instance of Enemy" },
    { { "g", "Enemy", 4 }, "`Enemy.getById(...)` on line 4 returns nil when no replica has that id" },
    { { "s", "ScoreBoard.startedAt", 5 }, "`ScoreBoard.startedAt`, read on line 5, is nil on a client until ScoreBoard is ready (its initial value is not a literal)" },
    { { "f", "FindFirstChild", 6 }, "`FindFirstChild(...)` on line 6 returns nil when nothing matches" },
    { { "o", "target", 7 }, "field `target` is declared `Part?` and is read on line 7" },
    { { "d", "bag", 8 }, "`Hud` is pooled and field `bag` is read on line 8; every field of a pooled object reads nil after Destroy, until the pool hands the object out again" },
    { { "u", "hp", 9 }, "field `hp` is declared without an initial value and is read on line 9; it is nil until something assigns it" },
    { { "y", "data", 10 }, "field `data` is declared `any` and is read on line 10, so it can hold nil" },
    { { "p", "other", "Part?" }, "parameter `other` of `Show` is declared `Part?`" },
    { { "a", "value" }, "parameter `value` of `Show` has no declared type, so a caller can pass nil" },
}
local fields = { target = "Part?", bag = "", hp = "", data = "" }
for _, entry in nilFacts do
    register({ entry[1] }, fields)
    local found = causes("call nil")
    equal(#found, 1, "one fact, one cause: " .. entry[2])
    equal(found[1], entry[2], "the cause of fact " .. entry[1][1])
    -- A message Mint does not know gets nothing, whatever the class declares.
    equal(#causes("custom error"), 0, "an unknown message has no causes with fact " .. entry[1][1])
    equal(#causes("assert without one"), 0, "an assertion has no causes with fact " .. entry[1][1])
end

print("explain: a wrong-type message is explained by unchecked values only")
for _, entry in nilFacts do
    register({ entry[1] }, fields)
    local found = causes("string + number")
    local kind = entry[1][1]
    if kind == "a" then
        equal(found[1], "parameter `value` of `Show` has no declared type, so nothing checks what a caller passes", "untyped parameter")
    elseif kind == "y" then
        equal(found[1], "field `data` is declared `any` and is read on line 10, so nothing checks what was stored in it", "any field")
    else
        equal(#found, 0, "fact " .. kind .. " does not explain a wrong type")
    end
end

register({ { "a", "value", "any" } })
equal(causes("call nil")[1], "parameter `value` of `Show` is declared `any`, so a caller can pass nil", "a parameter declared any, nil message")
equal(causes("string + number")[1], "parameter `value` of `Show` is declared `any`, so nothing checks what a caller passes", "a parameter declared any, type message")
register({ { "a", "value", "" } })
equal(causes("call nil")[1], "parameter `value` of `Show` has no declared type, so a caller can pass nil", "a parameter without a type, as the compiler writes it")

print("explain: the indexed key puts the class that declares it first")
register({ { "o", "target", 7 }, { "c", "Enemy", 3 }, { "g", "Enemy", 4 } }, fields)
do
    local _, hpMessage = pcall(function() return none.hp end)
    local found = Explain.causes(hpMessage)
    equal(#found, 3, "three facts, three causes")
    check(string.find(found[1], "; `hp` is a member of that class", 1, true) ~= nil, "first cause names the member: " .. found[1])
    check(string.find(found[2], "; `hp` is a member of that class", 1, true) ~= nil, "second cause names the member: " .. found[2])
    check(string.find(found[3], "field `target`", 1, true) == 1, "the unrelated field comes last: " .. found[3])
    for _, cause in found do
        table.insert(every, cause)
    end
    -- A member of the parent class counts.
    local _, idMessage = pcall(function() return none.id end)
    check(string.find(Explain.causes(idMessage)[1], "; `id` is a member of that class", 1, true) ~= nil, "inherited member")
    -- A key no class declares changes nothing.
    local _, otherMessage = pcall(function() return none.Name end)
    for _, cause in Explain.causes(otherMessage) do
        check(string.find(cause, "is a member of", 1, true) == nil, "no member claim for an unknown key: " .. cause)
    end
end

print("explain: a missing method is explained by the classes that declare it")
register({})
do
    local _, hit = pcall(function() return items:Hit() end)
    equal(Explain.causes(hit)[1], "method `Hit` is declared by Enemy; the value it was called on is not an object of that class", "declared by one class")
    local _, describe = pcall(function() return items:Describe() end)
    equal(Explain.causes(describe)[1], "method `Describe` is declared by Base, Enemy; the value it was called on is not an object of one of those classes", "declared by a class and inherited by another")
    equal(causes("missing method")[1], "no Mint class loaded so far declares a method `Missing`", "declared by none")
end

print("explain: a line outside every method has a place and no causes")
Explain.reset()
Explain.register(chunk, {
    class = "Hud", file = "src/Hud.mint", side = "client", lines = 3, parent = nil,
    fields = {}, methods = { { "Show", "1", "2", "c", "Enemy", "1" } },
})
equal(#Explain.causes(messages["call nil"]), 0, "generated code has no causes")
check(string.find(Explain.where(messages["call nil"]) :: string, "src/Hud.mint, in code Mint generated for class Hud (line ", 1, true) == 1, "generated code is named as such")

print("explain: the report keeps the original message and never orders anything")
register({ { "c", "Enemy", 3 }, { "a", "value" } }, fields)
do
    local message = messages["index nil"]
    local report = Explain.render("MINT2001", "error in a scheduled handler: Hud (Heartbeat)", message, "frame one\nframe two")
    local lines = string.split(report, "\n")
    equal(lines[1], "[MINT2001] error in a scheduled handler: Hud (Heartbeat)", "header")
    check(string.find(lines[2], "^  where: src/Hud%.mint:%d+, in Hud%.Show$") ~= nil, "place: " .. lines[2])
    equal(lines[3], "  error: " .. message, "the VM's message, whole and unchanged")
    local _, times = string.gsub(report, "attempt to index nil with 'Name'", "")
    equal(times, 1, "the message is printed once")
    equal(lines[4], "  possible causes (Mint cannot tell which applies; check each):", "causes are labelled possible")
    equal(lines[7], "  traceback:", "traceback header")
    equal(lines[8], "    frame one", "traceback frame")
    equal(lines[9], "    frame two", "traceback frame")
    equal(#lines, 9, "nothing after the traceback")
    local unknown = Explain.render("MINT2001", "what", messages["custom error"], nil)
    check(string.find(unknown .. "\n", "\n  hints: none; Mint has no hints for this error\n", 1, true) ~= nil, "the unknown message says there are no hints")
    check(string.find(unknown, "\n  error: " .. messages["custom error"] .. "\n", 1, true) ~= nil, "the unknown message is intact")
    check(string.find(unknown, "possible causes", 1, true) == nil, "no causes for an unknown message")
end

-- No cause tells the reader what to do. A cause that starts with a verb in the
-- imperative, or contains a word of obligation, would be a fix stated as fact.
check(#every >= 15, "the causes of this run were collected: " .. #every)
local IMPERATIVE = { "add", "use", "wait", "check", "move", "remove", "replace", "call", "wrap", "rename", "set", "make", "ensure", "guard", "test", "initialize", "assign", "declare", "change", "fix", "try", "avoid", "do", "put", "write", "pass", "return", "keep", "turn", "see" }
local OBLIGATION = { "should", "must", "need to", "needs to", "have to", "has to", "make sure", "instead", "fix:", "try ", "you " }
for _, cause in every do
    local firstWord = string.lower(string.match(cause, "^`?(%a+)") or "")
    for _, verb in IMPERATIVE do
        check(firstWord ~= verb, "a cause starts with an imperative: " .. cause)
    end
    for _, word in OBLIGATION do
        check(string.find(string.lower(cause), word, 1, true) == nil, `a cause contains "{word}": {cause}`)
    end
end

print("explain: a failure inside the report does not hide the error")
do
    local report = Explain.report("MINT2001", "what", messages["index nil"], nil)
    check(type(report) == "string" and string.find(report :: string, "\n  error: " .. messages["index nil"] .. "\n", 1, true) ~= nil, "a report was made")
    -- Break the renderer: a traceback that is not a string makes gmatch throw.
    local broken: any = { 1 }
    check(not pcall(Explain.render, "MINT2001", "what", messages["index nil"], broken), "the renderer does fail on this input")
    equal(Explain.report("MINT2001", "what", messages["index nil"], broken), nil, "a broken report is nil, not an error")
    -- `caught` is what a runtime module calls. It prints with the printer it is
    -- given and says whether it printed.
    local printed = {}
    local function printer(text: string) table.insert(printed, text) end
    equal(Explain.caught(printer, "MINT2001", "what", messages["index nil"], nil), true, "caught reports")
    equal(#printed, 1, "one print per error")
    equal(printed[1], report, "what is printed is the report")
    equal(Explain.caught(printer, "MINT2001", "what", messages["index nil"], broken), false, "a broken report prints nothing and says so")
    equal(#printed, 1, "nothing was printed for the broken report")
end

print("explain: a lint level is the configured one or the default")
equal(Explain.level("MINT0000", "warn"), "warn", "no configured level")
Explain.setLevel("MINT0000", "deny")
equal(Explain.level("MINT0000", "warn"), "deny", "a configured level")
Explain.setLevel("MINT0000", nil)
equal(Explain.level("MINT0000", "warn"), "warn", "forgotten again")

print("explain: a runtime lint is silent, printed or handed back to be raised, according to its level")
do
    -- The engine with a `warn` that records.
    local printed: { string } = {}
    local source = require("@lune/fs").readFile("runtime/Explain.luau")
    local chunk = assert(loadstring(source, "@Explain"))
    setfenv(chunk, setmetatable({ warn = function(text: string) table.insert(printed, text) end }, { __index = getfenv() }) :: any)
    local engine = chunk()

    -- No level configured: the default the caller passes.
    equal(engine.lint("MINT2999", "warn", "the message"), nil, "default warn hands nothing back")
    equal(#printed, 1, "and prints once")
    equal(printed[1], "[MINT2999] the message", "the code, then the message")
    equal(engine.lint("MINT2999", "deny", "the message"), "[MINT2999] the message", "default deny hands back the text to raise")
    equal(#printed, 1, "and prints nothing")

    engine.setLevel("MINT2999", "allow")
    equal(engine.lint("MINT2999", "deny", "the message"), nil, "allow hands nothing back, whatever the default")
    equal(#printed, 1, "allow prints nothing")

    engine.setLevel("MINT2999", "warn")
    equal(engine.lint("MINT2999", "deny", "the message"), nil, "warn hands nothing back, whatever the default")
    equal(printed[2], "[MINT2999] the message", "warn prints")

    for _, level in { "deny", "forbid" } do
        engine.setLevel("MINT2999", level)
        equal(engine.lint("MINT2999", "warn", "the message"), "[MINT2999] the message", level .. " hands back the text, whatever the default")
    end
    equal(#printed, 2, "deny and forbid print nothing")
    -- Another code is not affected.
    equal(engine.lint("MINT2998", "warn", "other"), nil, "a code without a level keeps its default")
    equal(printed[3], "[MINT2998] other", "and is printed")

    -- The engine does not raise: the caller does, so the error keeps the
    -- caller's frame. And it prints without naming `warn` as a global: in an
    -- environment that has neither `getfenv` nor `warn`, the line goes to
    -- `print`.
    check(string.find(source, "error(", 1, true) == nil, "Explain has no error call")
    local plain: { string } = {}
    local bare = assert(loadstring(source, "@ExplainBare"))
    local outer = getfenv()
    setfenv(bare, setmetatable({ print = function(text: string) table.insert(plain, text) end }, { __index = function(_, key: string): any
        if key == "getfenv" or key == "warn" then return nil end
        return outer[key]
    end }) :: any)
    local bareEngine = bare()
    equal(bareEngine.lint("MINT2999", "warn", "the message"), nil, "without getfenv the engine still loads and reports")
    equal(plain[1], "[MINT2999] the message", "through print")
end

print("explain passed")
return true
