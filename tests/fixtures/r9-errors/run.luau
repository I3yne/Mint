-- Round 9 M2, end to end in Lune: every fault below is raised by code Mint
-- built from `src/*.mint` in debug mode, the message is the one the Luau VM
-- produced, and the facts are the ones the compiler wrote into the module.
-- Nothing in this file states what a message "should" be: the report must
-- contain whatever the VM said.
local fs = require("@lune/fs")
local Explain = require("./out/shared/Mint/Explain")
local Faulty = require("./out/shared/Faulty")
local Causes = require("./out/shared/Causes")
local Pooled = require("./out/shared/Pooled")

local checks = 0
local function check(condition: any, what: string)
    checks += 1
    if not condition then error("FAILED: " .. what, 2) end
end
local function sourceLines(path: string): { string }
    local lines = {}
    for line in string.gmatch(fs.readFile(path) .. "\n", "(.-)\r?\n") do
        table.insert(lines, line)
    end
    return lines
end
local faultySource = sourceLines("src/Faulty.mint")
local causesSource = sourceLines("src/Causes.mint")

-- Call `Class.<method>` on `object` with `...`; return the VM's message and
-- its traceback as an entry point with `xpcall` would see them.
local function fail(object: any, method: any, ...: any): (any, string)
    local traceback = ""
    local fn = if type(method) == "function" then method else object[method]
    local ok, message = xpcall(fn, function(raised)
        traceback = debug.traceback(nil, 2)
        return raised
    end, object, ...)
    check(not ok, tostring(method) .. " fails")
    return message, traceback
end

-- 1. Every fault of Faulty: the report keeps the original message whole, names
-- the `.mint` line the fault is written on, and never tells the reader what
-- to do.
local imperative = { "^add ", "^use ", "^check ", "^replace ", "^remove ", "^call ", "^wait ", "^fix ", "^make ", "^guard " }
local obligation = { "should", "must", "need to", "needs to", "have to", "has to", "make sure", "instead", "fix:", "try ", "you " }
local function noOrders(cause: string)
    local lower = string.lower(cause)
    for _, pattern in imperative do
        check(string.find(lower, pattern) == nil, "a cause is not an instruction: " .. cause)
    end
    for _, word in obligation do
        check(string.find(lower, word, 1, true) == nil, "a cause states no obligation: " .. cause)
    end
end

local faults = {
    "IndexNil", "IndexNilField", "CallNil", "CallNilField", "CallNilMethod", "ArithNil", "ArithNilField",
    "CompareNil", "CompareNilField", "ConcatNil", "LengthNil", "WrongTypeMath", "WrongTypeString",
    "WrongTypeInsert", "MissingArg", "IndexNumber", "IndexString", "CallNumber", "CallTable", "ArithString",
    "ArithTable", "CompareMixed", "AssignIndexNil", "NilKey", "UserError", "UserErrorTable", "AssertFail",
    "AssertFailNoMessage", "IterNil", "IpairsNil", "MethodOnNil", "Nested",
}
local withCauses, withoutCauses = 0, 0
local faulty = Faulty.new()
for _, name in faults do
    local message, traceback = fail(faulty, name)
    local report = Explain.render("MINT0000", "test entry point", message, traceback)
    check(string.find(report, "\n  error: " .. tostring(message) .. "\n", 1, true) ~= nil, name .. ": the original message is in the report, unchanged")
    check(string.find(report, "  traceback:\n", 1, true) ~= nil, name .. ": the traceback is in the report")
    check(string.find(report, "[^\x20-\x7e\n]") == nil, name .. ": the report is plain ASCII")
    local chunk, line = Explain.parse(message)
    if chunk ~= nil then
        local place = Explain.where(message)
        check(place ~= nil and string.find(place, `src/Faulty.mint:{line}, in Faulty.`, 1, true) ~= nil, name .. ": the report names the .mint line, got " .. tostring(place))
        check(line <= #faultySource, name .. ": the line is inside the source")
    else
        check(Explain.where(message) == nil, name .. ": a message without a position has no place")
    end
    local causes = Explain.causes(message)
    for _, cause in causes do
        noOrders(cause)
    end
    if #causes > 0 then
        withCauses += 1
        check(string.find(report, "possible causes (Mint cannot tell which applies; check each):", 1, true) ~= nil, name .. ": causes are labelled possible")
        check(string.find(report, "hints: none", 1, true) == nil, name .. ": causes and 'no hints' do not appear together")
    else
        withoutCauses += 1
        check(string.find(report, "hints: none; Mint has no hints for this error", 1, true) ~= nil, name .. ": no causes means the report says so")
        check(string.find(report, "possible causes", 1, true) == nil, name .. ": no empty list of causes")
    end
end
check(withCauses > 0 and withoutCauses > 0, "the fixture holds faults of both kinds")

-- A fault in a method that only reads fields with a known, non-optional type
-- has nothing to point at.
for _, name in { "IndexNilField", "CallNilField", "ArithNilField", "CompareNilField", "MissingArg", "UserError", "UserErrorTable", "AssertFail", "AssertFailNoMessage" } do
    check(#Explain.causes((fail(faulty, name))) == 0, name .. " has no grounded cause")
end
-- `Nested` fails inside `IndexNil`; the place and the cause are those of the
-- method that raised, not of the caller.
do
    local message = fail(faulty, "Nested")
    check(string.find(Explain.where(message) :: string, "in Faulty.IndexNil", 1, true) ~= nil, "Nested reports the method that raised")
end

-- 2. One method per kind of fact the compiler records. Each entry: method,
-- arguments, the text of the line the VM must blame, and the cause that must
-- be listed (a plain substring).
local causesObject = Causes.new()
local nothing = { FindFirstChild = function() return nil end }
local cases: { { any } } = {
    { causesObject, "ReadOptional", {}, "return (partner :: any).payload", "field `partner` is declared `Causes?` and is read on line 9; `payload` is a member of that class" },
    { causesObject, "ReadUnassigned", {}, "return pending + 1", "field `pending` is declared without an initial value and is read on line 12; it is nil until something assigns it" },
    { causesObject, "ReadAny", {}, "return payload.Name", "field `payload` is declared `any` and is read on line 18, so it can hold nil" },
    { causesObject, "CastMiss", { 5 }, "return other.payload", "`Causes.cast(...)` on line 21 returns nil when its argument is not an instance of Causes; `payload` is a member of that class" },
    { causesObject, "FindMiss", { nothing }, "return child.Name", "`FindFirstChild(...)` on line 25 returns nil when nothing matches" },
    { causesObject, "OptionalParam", {}, "return (amount :: any) + 1", "parameter `amount` of `OptionalParam` is declared `number?`" },
    { causesObject, "UntypedParam", {}, "return amount + steady", "parameter `amount` of `UntypedParam` has no declared type, so a caller can pass nil" },
    { causesObject, "UntypedParam", { "seven" }, "return amount + steady", "parameter `amount` of `UntypedParam` has no declared type, so nothing checks what a caller passes" },
}
for _, case in cases do
    local object, method, arguments, text, expected = case[1], case[2], case[3], case[4], case[5]
    local message = fail(object, method, table.unpack(arguments))
    local _, line = Explain.parse(message)
    check(line ~= nil and string.find(causesSource[line], text, 1, true) ~= nil, `{method}: the VM blames the line "{text}", got line {line}`)
    check(Explain.where(message) == `src/Causes.mint:{line}, in Causes.{method}`, method .. ": place, got " .. tostring(Explain.where(message)))
    local causes = Explain.causes(message)
    local found = false
    for _, cause in causes do
        noOrders(cause)
        if cause == expected then found = true end
    end
    check(found, `{method}: expected the cause "{expected}", got:\n  {table.concat(causes, "\n  ")}`)
end

-- A pooled object after Destroy: its table is cleared, so a field reads nil.
-- The report says so once, however many fields the method reads.
do
    local pooled = Pooled.new()
    pooled:Destroy()
    for _, method in { "ReadAfterDestroy", "Describe" } do
        local message = fail(pooled, method)
        local causes = Explain.causes(message)
        check(#causes == 1, `Pooled.{method}: one cause, got {#causes}`)
        check(string.find(causes[1], "`Pooled` is pooled and field `", 1, true) ~= nil and string.find(causes[1], "every field of a pooled object reads nil after Destroy, until the pool hands the object out again", 1, true) ~= nil, `Pooled.{method}: {causes[1]}`)
        noOrders(causes[1])
    end
end

-- Several sources in one method: all are listed, the one whose class declares
-- the indexed key first, none stated as the cause.
do
    local message = fail(causesObject, "Several", 5, 2)
    local causes = Explain.causes(message)
    check(#causes == 3, "Several lists three possible causes, got " .. #causes)
    check(string.find(causes[1], "`Causes.cast(...)` on line 35", 1, true) ~= nil and string.find(causes[1], "`partner` is a member of that class", 1, true) ~= nil, "the source that declares the key comes first: " .. causes[1])
    local report = Explain.render("MINT0000", "test entry point", message, nil)
    check(string.find(report, "possible causes (Mint cannot tell which applies; check each):", 1, true) ~= nil, "Several: labelled possible")
    check(string.find(report, "traceback", 1, true) == nil, "no traceback section when the caller has none")
end

-- 3. Negative controls.
local function ReadOwnedWorks(): boolean
    return Causes.new():ReadOwned() == 0
end
do
    -- A nil fault in a method without any recorded source.
    local message = fail(causesObject, "NoFacts")
    check(#Explain.causes(message) == 0, "NoFacts: nothing is invented")
    check(Explain.where(message) ~= nil, "NoFacts: the place is still known")
    -- A message Mint does not know, in a class full of facts.
    message = fail(causesObject, "Unknown")
    check(#Explain.causes(message) == 0, "Unknown: a message Mint does not know gets no causes")
    local report = Explain.render("MINT0000", "test entry point", message, nil)
    check(string.find(report, "hints: none; Mint has no hints for this error", 1, true) ~= nil, "Unknown: the report says there are no hints")
    check(string.find(report, "\n  error: " .. message .. "\n", 1, true) ~= nil, "Unknown: original intact")
    -- A write to an optional field is not a read of it.
    message = fail(causesObject, "WrittenOnly")
    check(#Explain.causes(message) == 0, "WrittenOnly: an assignment to a field is not a nil source")
    -- An object that is not pooled raises Mint's own "use after Destroy" in a
    -- debug build. That text is not a VM message Mint has a table entry for:
    -- no causes, although the method reads an owned field.
    local destroyed = Causes.new()
    destroyed:Destroy()
    message = fail(destroyed, Causes.ReadOwned)
    check(string.find(tostring(message), "use after Destroy", 1, true) ~= nil, "ReadOwned on a destroyed object raises use after Destroy: " .. tostring(message))
    check(#Explain.causes(message) == 0, "ReadOwned: Mint's own error gets no guessed causes")
    check(ReadOwnedWorks(), "ReadOwned works on a live object")
    -- A fault outside every Mint class.
    local ok, outside = pcall(function()
        local t = {} :: any
        return t.a.b
    end)
    check(not ok and Explain.where(outside) == nil and #Explain.causes(outside) == 0, "a fault outside Mint classes has no place and no causes")
end

print(`r9-errors: {checks} checks passed ({withCauses} Faulty faults with possible causes, {withoutCauses} with none)`)
