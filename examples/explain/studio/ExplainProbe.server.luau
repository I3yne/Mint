--!strict
-- Round 9 Studio probes S65 to S72: what Mint prints in Studio's Output when a
-- handler raises an error (debug and release builds), the two runtime lints
-- that `mint.config` of this place sets, and the cost of a debug frame handler.
--
-- Server only. Start it with Run (F8); no player is needed, so there is no
-- lockstep. The script reads no attribute. It prints one RESULT line per probe
-- and one PROBE SUMMARY block; a FAIL carries its reason and at most eight
-- lines of what the Output contained.
--
-- The probes read the Output through LogService.MessageOut. S65 checks that
-- this works; when it does not, the probes that need it report SKIP and the
-- whole Output has to be read by eye.
local LogService = game:GetService("LogService")
local ReplicatedStorage = game:GetService("ReplicatedStorage")
local ServerScriptService = game:GetService("ServerScriptService")

local Shared = ReplicatedStorage:WaitForChild("SharedContent")
local Server = ServerScriptService:WaitForChild("ServerCode")
local MintFolder = Shared:WaitForChild("Mint")
local BuildInfo = require(Shared:WaitForChild("MintBuildInfo")) :: any
local Mint = require(MintFolder:WaitForChild("Mint")) :: any
local ProbeTicker = require(Server:WaitForChild("ProbeTicker")) :: any
local ProbeLoadA = require(Server:WaitForChild("ProbeLoadA")) :: any
local ProbeLoadB = require(Server:WaitForChild("ProbeLoadB")) :: any
local ProbeLoadC = require(Server:WaitForChild("ProbeLoadC")) :: any
local ProbeBullet = require(Server:WaitForChild("ProbeBullet")) :: any
local ProbeEnemy = require(Server:WaitForChild("ProbeEnemy")) :: any

-- The lines of `src/ProbeTicker.mint` that raise. `scripts/check-r9-studio.sh`
-- checks them against the source.
local NIL_LINE = 11
local CUSTOM_LINE = 14
local NIL_MESSAGE = "attempt to index nil with 'ticks'"
local CUSTOM_MESSAGE = "probe failure 4711, raised on purpose"
local LOAD_OBJECTS = 2000
local LOAD_FRAMES = 120
local CAPTURE_SECONDS = 3
local EVIDENCE_LINES = 8

local debugBuild = BuildInfo.debug == true
local build = tostring(BuildInfo.mode)

-- ---------------------------------------------------------------------------
-- Results
-- ---------------------------------------------------------------------------
type Entry = { id: string, verdict: string, detail: string, evidence: { string } }
local entries: { Entry } = {}

local function result(id: string, verdict: string, detail: string, evidence: { string }?)
    local entry: Entry = { id = id, verdict = verdict, detail = detail, evidence = evidence or {} }
    table.insert(entries, entry)
    print(string.format("RESULT %s: %s %s build=%s", id, verdict, detail, build))
    for _, line in entry.evidence do
        print("  | " .. line)
    end
end

-- ---------------------------------------------------------------------------
-- The Output, as LogService reports it
-- ---------------------------------------------------------------------------
type Line = { text: string, kind: string }
local captured: { Line } = {}
LogService.MessageOut:Connect(function(message: string, messageType: Enum.MessageType)
    -- Nothing is printed in here: a print would arrive here again.
    table.insert(captured, { text = message, kind = messageType.Name })
end)

local MARK = "EXPLAIN-PROBE-MARK-"
local sequence = 0
local readable = true
--- Prints a marker and waits until the Output has delivered it, so that
--- everything printed before it has been delivered too. False when it does
--- not arrive: the Output cannot be read, and is not waited for again.
local function settle(): boolean
    if not readable then
        return false
    end
    sequence += 1
    local marker = MARK .. sequence
    print(marker)
    local deadline = os.clock() + CAPTURE_SECONDS
    while os.clock() < deadline do
        for _, line in captured do
            if line.text == marker then
                return true
            end
        end
        task.wait()
    end
    readable = false
    return false
end

--- Runs `action` and returns what the Output received while it ran, or nil
--- when the Output cannot be read. `action` runs in either case.
local function window(action: () -> ()): { Line }?
    local before = settle()
    table.clear(captured)
    action()
    if not before or not settle() then
        return nil
    end
    local lines: { Line } = {}
    for _, line in captured do
        if string.sub(line.text, 1, #MARK) ~= MARK then
            table.insert(lines, line)
        end
    end
    return lines
end

local function joined(lines: { Line }): string
    local parts: { string } = {}
    for _, line in lines do
        table.insert(parts, line.text)
    end
    return table.concat(parts, "\n")
end

local function has(text: string, part: string): boolean
    return string.find(text, part, 1, true) ~= nil
end

local function count(text: string, part: string): number
    local found, from = 0, 1
    while true do
        local first, last = string.find(text, part, from, true)
        if not first or not last then
            return found
        end
        found += 1
        from = last + 1
    end
end

--- At most EVIDENCE_LINES lines of `text`, each cut to 160 characters.
local function evidence(text: string): { string }
    local lines: { string } = {}
    for _, line in string.split(text, "\n") do
        if #lines == EVIDENCE_LINES then
            table.insert(lines, "(more lines not shown)")
            break
        end
        table.insert(lines, string.sub(line, 1, 160))
    end
    if #lines == 0 then
        table.insert(lines, "(the Output received nothing)")
    end
    return lines
end

--- The kinds of the lines that contain `part`, for the RESULT line.
local function kinds(lines: { Line }, part: string): string
    local seen: { string } = {}
    for _, line in lines do
        if has(line.text, part) and not table.find(seen, line.kind) then
            table.insert(seen, line.kind)
        end
    end
    return if #seen == 0 then "none" else table.concat(seen, "+")
end

type Requirement = { name: string, part: string, present: boolean }
--- Checks `text` against a list of parts that must or must not be in it.
--- Returns the names of the requirements that do not hold.
local function unmet(text: string, requirements: { Requirement }): { string }
    local failed: { string } = {}
    for _, requirement in requirements do
        if has(text, requirement.part) ~= requirement.present then
            table.insert(failed, (if requirement.present then "missing-" else "unexpected-") .. requirement.name)
        end
    end
    return failed
end

local function frames(n: number)
    for _ = 1, n do
        task.wait()
    end
end

-- ---------------------------------------------------------------------------
while not Mint.started do
    task.wait(0.1)
end
print(string.format("EXPLAIN PROBE build=%s debug=%s; server only, Run mode", build, tostring(debugBuild)))

-- S65: the build is what it says, and the Output can be read.
local engine = MintFolder:FindFirstChild("Explain")
local canRead = window(function() end) ~= nil
do
    local problems: { string } = {}
    if (engine ~= nil) ~= debugBuild then
        table.insert(problems, "explain-module-" .. (if engine then "present" else "absent"))
    end
    if not canRead then
        table.insert(problems, "no-MessageOut-within-" .. CAPTURE_SECONDS .. "s")
    end
    local detail = string.format("explain_module=%s output_readable=%s", tostring(engine ~= nil), tostring(canRead))
    if #problems == 0 then
        result("S65", "PASS", detail)
    else
        result("S65", "FAIL", "reason=" .. table.concat(problems, ",") .. " " .. detail)
    end
end

-- S66: a debug build records its facts in a `_G` that every server script
-- shares, under the name the VM gives the module; a release build records
-- nothing.
do
    local facts: any = (_G :: any).__mintFacts
    local key = Server:WaitForChild("ProbeTicker"):GetFullName()
    if not debugBuild then
        if facts == nil then
            result("S66", "PASS", "no facts in a release build")
        else
            result("S66", "FAIL", "reason=facts-present-in-release")
        end
    elseif type(facts) ~= "table" then
        result("S66", "FAIL", "reason=no-shared-_G facts=" .. type(facts))
    else
        local total = 0
        local names: { string } = {}
        for name in facts do
            total += 1
            if #names < 3 then
                table.insert(names, tostring(name))
            end
        end
        local entry = facts[key]
        if type(entry) == "table" and entry.class == "ProbeTicker" and entry.file == "src/ProbeTicker.mint" then
            result("S66", "PASS", string.format("modules=%d key=%s", total, key))
        else
            result("S66", "FAIL", string.format("reason=key-mismatch modules=%d wanted=%s", total, key), names)
        end
    end
end

-- The objects of S67 to S69. `healthy` never faults.
local faulty = ProbeTicker.new()
local healthy = ProbeTicker.new()
frames(3)

--- Makes the Heartbeat handler of `faulty` raise once (`kind` 1: an index of
--- nil; 2: an error of the game's own) and returns the Output of that time.
local function raiseOnce(kind: number): { Line }?
    return window(function()
        faulty.fault = kind
        local deadline = os.clock() + CAPTURE_SECONDS
        while faulty.fault ~= 0 and os.clock() < deadline do
            task.wait()
        end
        frames(3)
    end)
end

local function verdictOf(id: string, lines: { Line }?, requirements: { Requirement }, message: string)
    if not lines then
        result(id, "SKIP", "reason=output-not-readable; read the Output by eye")
        return
    end
    if faulty.fault ~= 0 then
        result(id, "FAIL", "reason=handler-did-not-run")
        return
    end
    local text = joined(lines)
    local failed = unmet(text, requirements)
    local detail = string.format("lines=%d kind=%s", #lines, kinds(lines, message))
    if #failed == 0 then
        result(id, "PASS", detail)
    else
        result(id, "FAIL", "reason=" .. table.concat(failed, ",") .. " " .. detail, evidence(text))
    end
end

-- S67: an error Mint has a pattern for. Debug: the report, with the `.mint`
-- place, the VM's message, possible causes and no fix. Release: the one line
-- there has always been.
local nilLines = raiseOnce(1)
if debugBuild then
    verdictOf("S67", nilLines, {
        { name = "header", part = "[MINT2001] Mint scheduler: a Heartbeat handler of ProbeTicker raised an error", present = true },
        { name = "where", part = string.format("where: src/ProbeTicker.mint:%d, in ProbeTicker.Heartbeat", NIL_LINE), present = true },
        { name = "message", part = string.format(":%d: %s", NIL_LINE, NIL_MESSAGE), present = true },
        { name = "causes", part = "possible causes (Mint cannot tell which applies; check each):", present = true },
        { name = "cause-target", part = "field `target` is declared `ProbeTicker?`", present = true },
        { name = "traceback", part = "traceback:", present = true },
        { name = "fix", part = "fix:", present = false },
        { name = "help", part = "help:", present = false },
        { name = "no-hints", part = "hints: none", present = false },
    }, NIL_MESSAGE)
else
    verdictOf("S67", nilLines, {
        { name = "plain-line", part = "Mint scheduler: ", present = true },
        { name = "message", part = string.format(":%d: %s", NIL_LINE, NIL_MESSAGE), present = true },
        { name = "code", part = "[MINT2001]", present = false },
        { name = "where", part = "where:", present = false },
        { name = "causes", part = "possible causes", present = false },
    }, NIL_MESSAGE)
end

-- S68: an error Mint has no pattern for. Debug: the report says that it has no
-- hints, and still gives the place and the message. Release: the one line.
local customLines = raiseOnce(2)
if debugBuild then
    verdictOf("S68", customLines, {
        { name = "header", part = "[MINT2001] Mint scheduler: a Heartbeat handler of ProbeTicker raised an error", present = true },
        { name = "where", part = string.format("where: src/ProbeTicker.mint:%d, in ProbeTicker.Heartbeat", CUSTOM_LINE), present = true },
        { name = "message", part = string.format(":%d: %s", CUSTOM_LINE, CUSTOM_MESSAGE), present = true },
        { name = "no-hints", part = "hints: none; Mint has no hints for this error", present = true },
        { name = "causes", part = "possible causes", present = false },
        { name = "fix", part = "fix:", present = false },
    }, CUSTOM_MESSAGE)
else
    verdictOf("S68", customLines, {
        { name = "plain-line", part = "Mint scheduler: ", present = true },
        { name = "message", part = string.format(":%d: %s", CUSTOM_LINE, CUSTOM_MESSAGE), present = true },
        { name = "code", part = "[MINT2001]", present = false },
        { name = "no-hints", part = "hints: none", present = false },
    }, CUSTOM_MESSAGE)
end

-- S69: nothing is swallowed and nothing is repeated. Each of the two messages
-- reached the Output exactly once, and both objects keep running.
do
    local before = { faulty = faulty.ticks, healthy = healthy.ticks }
    frames(6)
    local running = faulty.ticks > before.faulty and healthy.ticks > before.healthy
    if not nilLines or not customLines then
        result("S69", if running then "SKIP" else "FAIL", string.format("reason=%s handlers_running=%s", if running then "output-not-readable" else "handlers-stopped", tostring(running)))
    else
        local nilCount = count(joined(nilLines), NIL_MESSAGE)
        local customCount = count(joined(customLines), CUSTOM_MESSAGE)
        local detail = string.format("nil_message=%d custom_message=%d handlers_running=%s", nilCount, customCount, tostring(running))
        local problems: { string } = {}
        if nilCount ~= 1 then
            table.insert(problems, if nilCount == 0 then "nil-error-swallowed" else "nil-error-repeated")
        end
        if customCount ~= 1 then
            table.insert(problems, if customCount == 0 then "custom-error-swallowed" else "custom-error-repeated")
        end
        if not running then
            table.insert(problems, "handlers-stopped")
        end
        if #problems == 0 then
            result("S69", "PASS", detail)
        else
            result("S69", "FAIL", "reason=" .. table.concat(problems, ",") .. " " .. detail)
        end
    end
end
faulty:Destroy()
healthy:Destroy()

-- S70: the cost of the frame handlers of LOAD_OBJECTS objects, idle against
-- loaded, in this build. The handlers of ProbeLoadA, ProbeLoadB and ProbeLoadC
-- run in that order inside one Heartbeat (same rank, ordered by name); A notes
-- the clock and C adds up the time since. No threshold: the two builds are
-- compared by the owner, on one machine.
do
    local first = ProbeLoadA.new()
    local last = ProbeLoadC.new()
    frames(3)
    local function measure(): (number, number, number)
        ProbeLoadC.total, ProbeLoadC.samples, ProbeLoadC.misordered = 0, 0, 0
        ProbeLoadC.active = true
        frames(LOAD_FRAMES)
        ProbeLoadC.active = false
        local samples = ProbeLoadC.samples
        return if samples > 0 then ProbeLoadC.total / samples else 0, samples, ProbeLoadC.misordered
    end
    local idle, idleSamples, idleMisordered = measure()
    local objects: { any } = table.create(LOAD_OBJECTS)
    for index = 1, LOAD_OBJECTS do
        objects[index] = ProbeLoadB.new()
    end
    frames(3)
    local loaded, loadedSamples, loadedMisordered = measure()
    local travelled = objects[1].travelled
    for _, object in objects do
        object:Destroy()
    end
    first:Destroy()
    last:Destroy()
    local detail = string.format(
        "objects=%d idle_us=%.1f loaded_us=%.1f per_object_ns=%.0f samples=%d/%d",
        LOAD_OBJECTS,
        idle * 1e6,
        loaded * 1e6,
        (loaded - idle) / LOAD_OBJECTS * 1e9,
        idleSamples,
        loadedSamples
    )
    local problems: { string } = {}
    if idleMisordered + loadedMisordered > 0 then
        table.insert(problems, "handler-order misordered=" .. (idleMisordered + loadedMisordered))
    end
    if idleSamples < LOAD_FRAMES / 2 or loadedSamples < LOAD_FRAMES / 2 then
        table.insert(problems, "too-few-samples")
    end
    if not (travelled > 0) then
        table.insert(problems, "load-handlers-did-not-run")
    end
    if loaded <= idle then
        table.insert(problems, "loaded-not-above-idle")
    end
    if #problems == 0 then
        result("S70", "PASS", detail)
    else
        result("S70", "PARTIAL", "reason=" .. table.concat(problems, ",") .. " " .. detail)
    end
end

-- S71: `lint.use-after-destroy = warn` in mint.config. Debug: a read after
-- Destroy returns the value and one line with the code is printed, once per
-- object. Release: no check and no line.
do
    local enemy = ProbeEnemy.new()
    enemy.hp = 70
    local firstOk, firstValue, secondOk, secondValue
    local lines = window(function()
        enemy:Destroy()
        firstOk, firstValue = pcall(function()
            return enemy.hp
        end)
        secondOk, secondValue = pcall(function()
            return enemy.hp
        end)
        frames(2)
    end)
    local reads = string.format("reads=%s/%s", tostring(firstValue), tostring(secondValue))
    if not (firstOk and secondOk and firstValue == 70 and secondValue == 70) then
        result("S71", "FAIL", "reason=read-after-destroy-did-not-return-the-value " .. reads)
    elseif not lines then
        result("S71", "SKIP", "reason=output-not-readable " .. reads)
    else
        local text = joined(lines)
        local printed = count(text, "[MINT2102] use after Destroy")
        local wanted = if debugBuild then 1 else 0
        local detail = string.format("%s printed=%d kind=%s", reads, printed, kinds(lines, "[MINT2102]"))
        if printed == wanted and (debugBuild or not has(text, "use after Destroy")) then
            result("S71", "PASS", detail)
        else
            result("S71", "FAIL", string.format("reason=printed-%d-wanted-%d %s", printed, wanted, detail), evidence(text))
        end
    end
end

-- S72: `lint.double-destroy-pooled = deny` in mint.config. Debug: the second
-- Destroy raises the message with its code, at this script. Release: silent.
do
    local bullet = ProbeBullet.new()
    local ok, message
    local lines = window(function()
        bullet:Destroy()
        ok, message = pcall(function()
            bullet:Destroy()
        end)
        frames(2)
    end)
    local text = if lines then joined(lines) else ""
    if debugBuild then
        local raised = not ok and type(message) == "string"
        local problems: { string } = {}
        if not raised then
            table.insert(problems, "second-destroy-did-not-raise")
        else
            if not has(tostring(message), "[MINT2101] double Destroy on pooled ProbeBullet") then
                table.insert(problems, "missing-code-or-message")
            end
            if not has(tostring(message), script.Name) then
                table.insert(problems, "not-at-the-caller")
            end
        end
        if has(text, "double Destroy") then
            table.insert(problems, "also-printed")
        end
        if #problems == 0 then
            result("S72", "PASS", "raised at the caller with [MINT2101]")
        else
            result("S72", "FAIL", "reason=" .. table.concat(problems, ","), evidence(tostring(message)))
        end
    elseif not ok then
        result("S72", "FAIL", "reason=raised-in-release", evidence(tostring(message)))
    elseif not lines then
        result("S72", "SKIP", "reason=output-not-readable; the second Destroy returned")
    elseif has(text, "double Destroy") then
        result("S72", "FAIL", "reason=printed-in-release", evidence(text))
    else
        result("S72", "PASS", "silent in a release build")
    end
end

-- ---------------------------------------------------------------------------
local totals: { [string]: number } = { PASS = 0, FAIL = 0, PARTIAL = 0, SKIP = 0 }
for _, entry in entries do
    totals[entry.verdict] += 1
end
print("")
print("================ PROBE SUMMARY ================")
print(string.format("build=%s debug=%s checks=%d clients=0 (server only)", build, tostring(debugBuild), #entries))
for _, entry in entries do
    print(string.format("RESULT %s: %s %s", entry.id, entry.verdict, entry.detail))
end
local parts: { string } = {}
for _, label in { "PASS", "FAIL", "PARTIAL", "SKIP" } do
    if totals[label] > 0 then
        table.insert(parts, string.format("%s=%d", label, totals[label]))
    end
end
print("TOTALS: " .. table.concat(parts, " "))
print("============== END PROBE SUMMARY ==============")
print("PROBE done; paste the PROBE SUMMARY block, plus any red errors")
