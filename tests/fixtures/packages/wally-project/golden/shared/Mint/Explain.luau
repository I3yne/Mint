--!strict
-- Debug builds only. Turns an error message from the Luau VM into a report
-- with the `.mint` place and a list of POSSIBLE causes. Every cause is a fact
-- the compiler recorded about the class the error was raised in; when there is
-- no such fact, the report says that Mint has no hints. Nothing here states a
-- fix, and nothing here runs unless an error was caught or a lint fired.
local Explain = {}

-- A fact is something in a method body that can produce nil or an unchecked
-- value: a kind, a name, and the line it is on. Kinds:
--   c  `<name>.cast(...)` is called            g  `<name>.getById(...)` is called
--   s  replicated System field <name> is read  f  `<name>(...)` (FindFirstChild family) is called
--   o  optional field <name> is read           d  field <name> of a pooled class is read
--   u  field <name> without initial value read y  field <name> declared `any` is read
--   p  parameter <name> has an optional type   a  parameter <name> has no type or `any`
--      (third slot: the declared type)            (third slot: the declared type, "" for none)
type Fact = { kind: string, name: string, line: number, declared: string }
-- As the compiler writes a method: name, first line, last line, then three
-- strings per fact. Strings only, so that the table costs nothing to check
-- and little to load; it is decoded when an error is being reported.
type Packed = { string }
type Method = { name: string, first: number, last: number, facts: { Fact } }
export type Facts = {
    class: string,
    file: string,
    side: string,
    lines: number,
    parent: string?,
    -- Every field by name; the value is the declared type of an optional
    -- field and "" otherwise.
    fields: { [string]: string },
    methods: { Packed },
}

-- Every debug class module puts its facts into `_G.__mintFacts`, under its
-- own chunk name (the text the VM puts in front of an error raised there).
-- The table is read here only when an error is being reported.
-- Where there is no `_G` table the classes recorded nothing; `own` then holds
-- only what `Explain.register` was given.
local own: { [string]: Facts } = {}
local function all(): { [string]: Facts }
    local shared: any = _G
    if type(shared) ~= "table" then return own end
    local facts = shared.__mintFacts
    if facts == nil then
        facts = {}
        shared.__mintFacts = facts
    end
    return facts
end
local function byClass(class: string): Facts?
    for _, facts in all() do
        if facts.class == class then return facts end
    end
    return nil
end

-- Where a runtime lint at level `warn` is printed. `warn` exists in Roblox and
-- in Lune but is not a global of standard Luau, so it is not named as one: it
-- is taken from the environment. Where there is no `getfenv` (a sandbox) or
-- no `warn`, the line goes to `print`.
local environment: any = if getfenv ~= nil then getfenv() else nil
local output: (text: string) -> () = (if environment ~= nil then environment.warn else nil) or print

-- Levels of the runtime lints in this build, by code. The build writes this
-- table from `mint.config`; a code that is absent keeps its default.
local LEVELS: { [string]: string } = { MINT2101 = "warn", MINT2102 = "deny", MINT2103 = "warn", MINT2104 = "warn", MINT2105 = "warn", MINT2106 = "deny", MINT2107 = "warn", MINT2108 = "warn", MINT2109 = "warn", MINT2110 = "warn", MINT2111 = "warn", MINT2112 = "warn", MINT2113 = "warn", MINT2114 = "warn" } -- [mint:lint-levels]

--- What a debug class module does at the end of its own source, as a
--- function: record `facts` for `chunk`.
function Explain.register(chunk: string, facts: Facts)
    all()[chunk] = facts
end

--- `<chunk>:<line>: <text>` split into its parts. An error value that is not a
--- string, or has no position, has no chunk and no line.
function Explain.parse(message: any): (string?, number?, string)
    if type(message) ~= "string" then return nil, nil, tostring(message) end
    local chunk, line, text = string.match(message, "^(.-):(%d+): (.*)$")
    if chunk == nil then return nil, nil, message end
    return chunk, tonumber(line), text :: string
end

local function methodAt(facts: Facts, line: number): Method?
    for _, packed in facts.methods do
        local first, last = tonumber(packed[2]) or 0, tonumber(packed[3]) or 0
        if line >= first and line <= last then
            local decoded: { Fact } = {}
            for index = 4, #packed, 3 do
                local kind, third = packed[index], packed[index + 2]
                local typed = kind == "p" or kind == "a"
                table.insert(decoded, {
                    kind = kind,
                    name = packed[index + 1],
                    line = if typed then first else tonumber(third) or first,
                    declared = if typed then third else "",
                })
            end
            return { name = packed[1], first = first, last = last, facts = decoded }
        end
    end
    return nil
end

local function fieldType(facts: Facts, name: string): string
    return facts.fields[name] or ""
end

--- Whether `class` (or a parent that is loaded) declares a field or a method
--- called `member`.
local function hasMember(class: string, member: string): boolean
    local facts: Facts? = byClass(class)
    local guard = 0
    while facts ~= nil and guard < 32 do
        if facts.fields[member] ~= nil then return true end
        for _, packed in facts.methods do
            if packed[1] == member then return true end
        end
        facts = if facts.parent then byClass(facts.parent) else nil
        guard += 1
    end
    return false
end

-- What kind of mistake a VM message describes. The texts are the ones the
-- Luau VM produced in Lune (docs/PROGRESS.md, "M0.1"); a text that matches
-- nothing here is unknown and gets no hints.
local NIL_PATTERNS = {
    "^attempt to index nil with '(.-)'$",
    "^attempt to index nil with ",
    "^attempt to call a nil value$",
    "^attempt to perform arithmetic %(%a+%) on nil",
    "^attempt to perform arithmetic %(%a+%) on %a+ and nil$",
    "^attempt to compare nil [<=]+ %a+$",
    "^attempt to compare %a+ [<=]+ nil$",
    "^attempt to concatenate nil with %a+$",
    "^attempt to concatenate %a+ with nil$",
    "^attempt to get length of a nil value$",
    "^attempt to iterate over a nil value$",
    "^invalid argument #%d+ to '.-' %(.- expected, got nil%)$",
    "^invalid 'for' .- %(number expected, got nil%)$",
    "^table index is nil$",
    "^missing argument #%d+ to '.-' %(.- expected%)$",
}
local TYPE_PATTERNS = {
    "^attempt to index %a+ with ",
    "^attempt to call a %a+ value$",
    "^attempt to perform arithmetic %(%a+%) on %a+ and %a+$",
    "^attempt to perform arithmetic %(%a+%) on %a+$",
    "^attempt to compare %a+ [<=]+ %a+$",
    "^attempt to concatenate %a+ with %a+$",
    "^attempt to get length of a %a+ value$",
    "^attempt to iterate over a %a+ value$",
    "^invalid argument #%d+ to '.-' %(.- expected, got %a+%)$",
    "^invalid 'for' .- %(number expected, got %a+%)$",
}

--- "nil", "method", "type" or nil (unknown), with the name the message quotes
--- (the key that was indexed, or the missing method).
function Explain.classify(text: string): (string?, string?)
    local method = string.match(text, "^attempt to call missing method '(.-)' of %a+$")
    if method then return "method", method end
    for _, pattern in NIL_PATTERNS do
        local found, _, key = string.find(text, pattern)
        if found then return "nil", key end
    end
    for _, pattern in TYPE_PATTERNS do
        if string.find(text, pattern) then return "type", nil end
    end
    return nil, nil
end

local function untyped(declared: string): string
    if declared ~= "" then return `is declared \`{declared}\`` end
    return "has no declared type"
end

local function nilCause(facts: Facts, method: Method, fact: Fact, key: string?): (string?, boolean)
    local kind, name, line = fact.kind, fact.name, fact.line
    local member = false
    local text: string? = nil
    if kind == "c" then
        text = `\`{name}.cast(...)\` on line {line} returns nil when its argument is not an instance of {name}`
        member = key ~= nil and hasMember(name, key)
    elseif kind == "g" then
        text = `\`{name}.getById(...)\` on line {line} returns nil when no replica has that id`
        member = key ~= nil and hasMember(name, key)
    elseif kind == "s" then
        local system = string.match(name, "^(.-)%.") or name
        text = `\`{name}\`, read on line {line}, is nil on a client until {system} is ready (its initial value is not a literal)`
    elseif kind == "f" then
        text = `\`{name}(...)\` on line {line} returns nil when nothing matches`
    elseif kind == "o" then
        local declared = fieldType(facts, name)
        text = `field \`{name}\` is declared \`{declared}\` and is read on line {line}`
        member = key ~= nil and hasMember((string.gsub(declared, "%?$", "")), key)
    elseif kind == "d" then
        text = `\`{facts.class}\` is pooled and field \`{name}\` is read on line {line}; every field of a pooled object reads nil after Destroy, until the pool hands the object out again`
    elseif kind == "u" then
        text = `field \`{name}\` is declared without an initial value and is read on line {line}; it is nil until something assigns it`
    elseif kind == "y" then
        text = `field \`{name}\` is declared \`any\` and is read on line {line}, so it can hold nil`
    elseif kind == "p" then
        text = `parameter \`{name}\` of \`{method.name}\` is declared \`{fact.declared}\``
    elseif kind == "a" then
        text = `parameter \`{name}\` of \`{method.name}\` {untyped(fact.declared)}, so a caller can pass nil`
    end
    if text ~= nil and member and key ~= nil then text ..= `; \`{key}\` is a member of that class` end
    return text, member
end

local function typeCause(method: Method, fact: Fact): string?
    if fact.kind == "a" then
        return `parameter \`{fact.name}\` of \`{method.name}\` {untyped(fact.declared)}, so nothing checks what a caller passes`
    elseif fact.kind == "y" then
        return `field \`{fact.name}\` is declared \`any\` and is read on line {fact.line}, so nothing checks what was stored in it`
    end
    return nil
end

--- The possible causes of `message`, as sentences. Empty when Mint has
--- nothing grounded to say.
function Explain.causes(message: any): { string }
    local chunk, line, text = Explain.parse(message)
    local category, key = Explain.classify(text)
    local out: { string } = {}
    if category == nil then return out end
    if category == "method" and key ~= nil then
        local owners: { string } = {}
        for _, facts in all() do
            if hasMember(facts.class, key) and not table.find(owners, facts.class) then table.insert(owners, facts.class) end
        end
        table.sort(owners)
        if #owners > 0 then
            table.insert(out, `method \`{key}\` is declared by {table.concat(owners, ", ")}; the value it was called on is not an object of {if #owners == 1 then "that class" else "one of those classes"}`)
        else
            table.insert(out, `no Mint class loaded so far declares a method \`{key}\``)
        end
        return out
    end
    if chunk == nil or line == nil then return out end
    local facts = all()[chunk]
    if facts == nil then return out end
    local method = methodAt(facts, line)
    if method == nil then return out end
    -- Nearest first: what is on the failing line, then what is before it,
    -- then what is after it (a loop can bring a later line back).
    local ordered = table.clone(method.facts)
    local function distance(fact: Fact): number
        if fact.line <= line then return line - fact.line end
        return 100000 + fact.line - line
    end
    table.sort(ordered, function(a: Fact, b: Fact)
        local da, db = distance(a), distance(b)
        if da ~= db then return da < db end
        return a.kind .. a.name < b.kind .. b.name
    end)
    local first: { string } = {}
    local seen: { [string]: boolean } = {}
    -- The pooled-class cause is one statement about the object; it is listed
    -- once, with the nearest read.
    local pooled = false
    for _, fact in ordered do
        local cause, member = "", false
        if category == "nil" then
            if fact.kind ~= "d" or not pooled then
                local found, isMember = nilCause(facts, method, fact, key)
                if found ~= nil then
                    cause, member = found, isMember
                end
                if fact.kind == "d" then pooled = true end
            end
        else
            cause = typeCause(method, fact) or ""
        end
        if cause ~= "" and not seen[cause] then
            seen[cause] = true
            table.insert(if member then first else out, cause)
        end
    end
    -- A source whose class declares the indexed key goes to the top.
    for index = #first, 1, -1 do
        table.insert(out, 1, first[index])
    end
    while #out > 6 do
        table.remove(out)
    end
    return out
end

--- Where `message` was raised, in `.mint` terms, or nil when the chunk is not
--- a Mint class of this build.
function Explain.where(message: any): string?
    local chunk, line = Explain.parse(message)
    if chunk == nil or line == nil then return nil end
    local facts = all()[chunk]
    if facts == nil then return nil end
    if line > facts.lines then
        return `{facts.file}, in code Mint generated for class {facts.class} (line {line} of the generated module)`
    end
    local method = methodAt(facts, line)
    if method ~= nil then return `{facts.file}:{line}, in {facts.class}.{method.name}` end
    return `{facts.file}:{line}, in class {facts.class}`
end

--- The whole report: header with a code, the `.mint` place, the VM's message
--- whole and unchanged (once), the possible causes or the note that there are
--- none, and the traceback when the caller has one.
function Explain.render(code: string, what: string, message: any, traceback: string?): string
    local original = tostring(message)
    local lines = { `[{code}] {what}` }
    local place = Explain.where(message)
    if place ~= nil then table.insert(lines, `  where: {place}`) end
    table.insert(lines, `  error: {original}`)
    local causes = Explain.causes(message)
    if #causes > 0 then
        table.insert(lines, "  possible causes (Mint cannot tell which applies; check each):")
        for _, cause in causes do
            table.insert(lines, `    - {cause}`)
        end
    else
        table.insert(lines, "  hints: none; Mint has no hints for this error")
    end
    if traceback ~= nil and traceback ~= "" then
        table.insert(lines, "  traceback:")
        for frame in string.gmatch(traceback, "[^\n]+") do
            table.insert(lines, `    {frame}`)
        end
    end
    return table.concat(lines, "\n")
end

--- The report for an error Mint caught, or nil when building the report
--- itself failed. On nil the caller prints what it printed before Mint had
--- reports: an error in here never hides the error it was called for. This
--- module prints nothing itself; the caller owns the output.
function Explain.report(code: string, what: string, message: any, traceback: string?): string?
    local ok, text = pcall(Explain.render, code, what, message, traceback)
    if not ok or type(text) ~= "string" then return nil end
    return text
end

--- For a runtime module that caught an error: print the report with the
-- caller's `print` (a runtime module passes `warn`) and return true, or return
-- false when there is no report. On false the caller prints what it printed
-- before Mint had reports, so the error is shown either way.
function Explain.caught(print: (string) -> (), code: string, what: string, message: any, traceback: string?): boolean
    local text = Explain.report(code, what, message, traceback)
    if text == nil then return false end
    print(text)
    return true
end

-- The level of runtime lint `code` in this build: the one the project
--- configured, or `default`.
function Explain.level(code: string, default: string): string
    return LEVELS[code] or default
end

--- Report the runtime lint `code` at the level this build gives it. `allow`:
--- nothing. `warn`: `[code] message` is printed. `deny` and `forbid`: that
--- text is returned and the caller raises it, so that the error has the
--- caller's position and traceback, not this module's.
function Explain.lint(code: string, default: string, message: string): string?
    local level = LEVELS[code] or default
    if level == "allow" then return nil end
    local text = `[{code}] {message}`
    if level == "warn" then
        output(text)
        return nil
    end
    return text
end

--- For tests: set the level of one code, or forget it with nil.
function Explain.setLevel(code: string, level: string?)
    LEVELS[code] = level :: any
end

--- For tests: forget every registered class.
function Explain.reset()
    table.clear(all())
end

return Explain
