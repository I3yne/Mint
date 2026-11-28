--!strict
-- Debug builds only. Turns an error message from the Luau VM into a report
-- with the `.mint` place and a list of POSSIBLE causes. Every cause is a fact
-- the compiler recorded about the class the error was raised in; when there is
-- no such fact, the report says that Mint has no hints. Nothing here states a
-- fix, and nothing here runs unless an error was caught or a lint fired.
local Explain = {}

-- { kind, name, line }: something in a method body that can produce nil or an
-- unchecked value. Kinds:
--   c  `<name>.cast(...)` is called            g  `<name>.getById(...)` is called
--   s  replicated System field <name> is read  f  `<name>(...)` (FindFirstChild family) is called
--   o  optional field <name> is read           h  owned (`has`) field <name> is read
--   u  field <name> without initial value read y  field <name> declared `any` is read
--   p  parameter <name> has an optional type   a  parameter <name> has no type or `any`
--   r  the method is a remote handler
type Fact = { any }
-- { name, first line, last line, { Fact } }
type Method = { any }
export type Facts = {
    class: string,
    file: string,
    side: string,
    lines: number,
    parent: string?,
    fields: { [string]: string },
    methods: { Method },
}

local byChunk: { [string]: Facts } = {}
local byClass: { [string]: Facts } = {}

-- Lint levels of this build, by code. The build writes this table; a code that
-- is absent keeps its default.
local LEVELS: { [string]: string } = {} -- [mint:lint-levels]

--- Called once by every debug class module, with its own chunk name.
function Explain.register(chunk: string, facts: Facts)
    byChunk[chunk] = facts
    byClass[facts.class] = facts
end

--- `<chunk>:<line>: <text>` split into its parts. An error value that is not a
--- string, or has no position, has no chunk and no line.
function Explain.parse(message: any): (string?, number?, string)
    if type(message) ~= "string" then return nil, nil, tostring(message) end
    local chunk, line, text = string.match(message, "^(.-):(%d+): (.*)$")
    if chunk == nil then return nil, nil, message end
    return chunk, tonumber(line), text
end

local function methodAt(facts: Facts, line: number): Method?
    for _, method in facts.methods do
        if line >= method[2] and line <= method[3] then return method end
    end
    return nil
end

local function fieldType(facts: Facts, name: string): string
    local entry = facts.fields[name]
    if entry == nil then return "" end
    return (string.match(entry, "^.|(.*)$")) or ""
end

--- Whether `class` (or a parent that is loaded) declares a field or a method
--- called `member`.
local function hasMember(class: string, member: string): boolean
    local facts = byClass[class]
    local guard = 0
    while facts ~= nil and guard < 32 do
        if facts.fields[member] ~= nil then return true end
        for _, method in facts.methods do
            if method[1] == member then return true end
        end
        facts = if facts.parent then byClass[facts.parent] else nil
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

local function nilCause(facts: Facts, method: Method, fact: Fact, key: string?): (string?, boolean)
    local kind, name, line = fact[1], fact[2], fact[3]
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
    elseif kind == "h" then
        text = `field \`{name}\` is an owned (\`has\`) field, read on line {line}; it is nil after Destroy has run on this object`
    elseif kind == "u" then
        text = `field \`{name}\` is declared without an initial value and is read on line {line}; it is nil until something assigns it`
    elseif kind == "y" then
        text = `field \`{name}\` is declared \`any\` and is read on line {line}, so it can hold nil`
    elseif kind == "p" then
        text = `parameter \`{name}\` of \`{method[1]}\` is declared \`{line}\``
    elseif kind == "a" then
        text = `parameter \`{name}\` of \`{method[1]}\` has no declared type, so a caller can pass nil`
    end
    if text ~= nil and member then text ..= `; \`{key}\` is a member of that class` end
    return text, member
end

local function typeCause(facts: Facts, method: Method, fact: Fact, remote: boolean): string?
    local kind, name, line = fact[1], fact[2], fact[3]
    if kind == "a" then
        if remote then
            return `\`{method[1]}\` is a remote handler and parameter \`{name}\` has no declared type, so the value the other side sent is not checked`
        end
        return `parameter \`{name}\` of \`{method[1]}\` has no declared type, so nothing checks what a caller passes`
    elseif kind == "y" then
        return `field \`{name}\` is declared \`any\` and is read on line {line}, so nothing checks what was stored in it`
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
        for class in byClass do
            if hasMember(class, key) then table.insert(owners, class) end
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
    local facts = byChunk[chunk]
    if facts == nil then return out end
    local method = methodAt(facts, line)
    if method == nil then return out end
    local remote = false
    for _, fact in method[4] do
        if fact[1] == "r" then remote = true end
    end
    -- Nearest first: what is on the failing line, then what is before it,
    -- then what is after it (a loop can bring a later line back).
    local ordered = table.clone(method[4])
    local function distance(fact: Fact): number
        local at = if type(fact[3]) == "number" then fact[3] else method[2]
        if at <= line then return line - at end
        return 100000 + at - line
    end
    table.sort(ordered, function(a: Fact, b: Fact)
        local da, db = distance(a), distance(b)
        if da ~= db then return da < db end
        return tostring(a[1]) .. tostring(a[2]) < tostring(b[1]) .. tostring(b[2])
    end)
    local first: { string } = {}
    local seen: { [string]: boolean } = {}
    for _, fact in ordered do
        local cause: string? = nil
        local member = false
        if category == "nil" then
            cause, member = nilCause(facts, method, fact, key)
        else
            cause = typeCause(facts, method, fact, remote)
        end
        if cause ~= nil and not seen[cause] then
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
    local facts = byChunk[chunk]
    if facts == nil then return nil end
    if line > facts.lines then
        return `{facts.file}, in code Mint generated for class {facts.class} (line {line} of the generated module)`
    end
    local method = methodAt(facts, line)
    if method ~= nil then return `{facts.file}:{line}, in {facts.class}.{method[1]}` end
    return `{facts.file}:{line}, in class {facts.class}`
end

--- The whole report: header with a code, the `.mint` place, the error text,
--- the possible causes or the note that there are none, the original message
--- unchanged, and the traceback when the caller has one.
function Explain.render(code: string, what: string, message: any, traceback: string?): string
    local original = tostring(message)
    local _, _, text = Explain.parse(message)
    local lines = { `[{code}] {what}` }
    local place = Explain.where(message)
    if place ~= nil then table.insert(lines, `  where: {place}`) end
    table.insert(lines, `  error: {text}`)
    local causes = Explain.causes(message)
    if #causes > 0 then
        table.insert(lines, "  possible causes (Mint cannot tell which applies; check each):")
        for _, cause in causes do
            table.insert(lines, `    - {cause}`)
        end
    else
        table.insert(lines, "  hints: none; Mint has no hints for this error")
    end
    table.insert(lines, `  original message: {original}`)
    if traceback ~= nil and traceback ~= "" then
        table.insert(lines, "  traceback:")
        for frame in string.gmatch(traceback, "[^\n]+") do
            table.insert(lines, `    {frame}`)
        end
    end
    return table.concat(lines, "\n")
end

--- Report an error Mint caught. Returns false when the report itself failed,
--- so that the caller prints what it printed before Mint had reports: an
--- error in here never hides the error it was called for.
function Explain.caught(code: string, what: string, message: any, traceback: string?): boolean
    local ok, text = pcall(Explain.render, code, what, message, traceback)
    if not ok or type(text) ~= "string" then return false end
    warn(text)
    return true
end

--- A runtime lint fired. Returns true when the level of this build has dealt
--- with it (`allow`: nothing; `warn`: printed with its code); raises at the
--- caller's caller for `deny` and `forbid`. Returns false when the code has no
--- level here, and the caller does what it did before lints existed.
function Explain.lint(code: string, default: string, message: string, depth: number?): boolean
    local level = LEVELS[code] or default
    if level == "allow" then return true end
    if level == "deny" or level == "forbid" then
        error(`{message} [{code}]`, if depth == nil then 3 elseif depth == 0 then 0 else depth + 1)
    end
    warn(`{message} [{code}]`)
    return true
end

--- For tests: forget every registered class.
function Explain.reset()
    table.clear(byChunk)
    table.clear(byClass)
end

return Explain
