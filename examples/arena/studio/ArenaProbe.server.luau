--!strict
-- S51: real generated singleton + bound views, synchronized with the Round 2 protocol.
local ReplicatedStorage = game:GetService("ReplicatedStorage")
local ServerScriptService = game:GetService("ServerScriptService")
local Players = game:GetService("Players")
local RunService = game:GetService("RunService")
local Shared = ReplicatedStorage:WaitForChild("SharedContent")
local ProbeShared = ReplicatedStorage:WaitForChild("StudioProbeShared")
local Bus = require(ProbeShared.ProbeBus)
local Protocol = require(ProbeShared.ProbeProtocol)
local Mint = require(Shared.Mint.Mint)
local Replication = require(Shared.Mint.Replication)
local BuildInfo = require(Shared.MintBuildInfo)
local Score = require(ServerScriptService.ServerCode.ScoreSystem)
local ArenaRemote = require(ServerScriptService.ServerCode.ArenaRemote)
local MatchPhase = require(Shared.MatchPhase)
local Wave = require(ServerScriptService.ServerCode.WaveSystem)
local Lobby = require(ServerScriptService.ServerCode.LobbySystem)
local LifecycleBase = require(ServerScriptService.ServerCode.ProbeLifecycleBase)
local LifecycleDependent = require(ServerScriptService.ServerCode.ProbeLifecycleDependent)
local Trace = require(ServerScriptService.ServerCode.ProbeTrace)
local ProbeHost = require(ServerScriptService.ServerCode.ProbeHost)
local ProbeContract = require(Shared.ProbeContract)
local ProbeFast = require(ServerScriptService.ServerCode.ProbeFast)
local ProbeSlow = require(ServerScriptService.ServerCode.ProbeSlow)
local ProbeNarrow = require(ServerScriptService.ServerCode.ProbeNarrow)
local EnemyServer = require(ServerScriptService.ServerCode.Enemy)
local PlayerStates = require(ServerScriptService.ServerCode.PlayerStateSystem)
local expected = (script:GetAttribute("ExpectedClients") :: number?) or 2
local only = (script:GetAttribute("Only") :: string?) or ""
local churnWindow = if script:GetAttribute("ClockKind") == "virtual" then math.max(1, (script:GetAttribute("S59Window") :: number?) or 600) else 600
local bus = Bus.remote(true) :: RemoteEvent
local participants: {[string]: Player} = {}
local protocol = Protocol.new({
    expected = expected, build = BuildInfo.mode,
    send = function(entry: Protocol.Participant, kind: string, check: string, step: number, payload: any?)
        if kind == "Prepare" and check == "S59" then payload = { expected = payload and payload.expected or 0, window = churnWindow } end
        bus:FireClient(entry.player :: Player, Bus.message(kind :: Bus.Kind, check, step, payload))
    end,
})
local function attach(player: Player)
    if participants[player.Name] then return end
    participants[player.Name] = player
    local entry = protocol.add(player.Name)
    ;(entry :: any).player = player
end
Players.PlayerAdded:Connect(attach)
Players.PlayerRemoving:Connect(function(player: Player) participants[player.Name] = nil; protocol.remove(player.Name) end)
for _, player in Players:GetPlayers() do attach(player) end
bus.OnServerEvent:Connect(function(player: Player, raw: any)
    local message = Bus.accept(raw)
    if not message then return end
    attach(player)
    if message.kind == "Ready" then protocol.ready(player.Name, message.payload)
    elseif message.kind == "Armed" or message.kind == "Result" then protocol.ack(player.Name, message.kind, message.check, message.step, message.payload) end
end)
while not Mint.started do task.wait(0.1) end
local runtimeDebug = Replication.isDebug()
print(string.format("S51 build=%s runtime_debug=%s expected_clients=%d", BuildInfo.mode, tostring(runtimeDebug), expected))
print(string.format("ARENA PLAYER STATES server=%d tracked=%d", #PlayerStates.states, Replication.stats().trackedPlayers))
if runtimeDebug ~= (BuildInfo.mode == "debug") then warn("S51 BUILD MISMATCH: rebuild and resync") end
if only == "" or only == "L" or only == "S54" then
    protocol.run({
        id = "S54", needsClients = false, act = function() end,
        judge = function(_replies: {Protocol.Participant}, _missed: boolean): (string, string)
            local ready, observed = LifecycleBase.ready, LifecycleDependent.observedReady
            if ready and observed then return "PASS", "yielding base ready before dependent" end
            return "FAIL", string.format("base_ready=%s dependent_observed=%s expected=true,true", tostring(ready), tostring(observed))
        end,
        manual = { "Stop the Studio server; S54-SHUTDOWN must report PASS dependent,base." },
    })
end
if only == "" or only == "S55" then
    local host: any = nil
    protocol.run({
        id = "S55", needsClients = false,
        act = function() Trace.Reset(); host = ProbeHost.new() end,
        settle = function() return #Trace.events >= 4 end,
        judge = function(_replies: {Protocol.Participant}, missed: boolean): (string, string)
            local startup = table.concat(Trace.events, ",")
            local validInterface = ProbeContract.is(host) and ProbeContract.cast(host) == host
            local delegated = host:Add(4)
            local ok, traceback = (xpcall :: any)(function() host:Explode() end, debug.traceback)
            print("S55 component traceback: " .. tostring(traceback))
            local componentTrace = not ok and string.find(tostring(traceback), "ProbeMixin", 1, true) ~= nil and string.find(tostring(traceback), "S55 component traceback", 1, true) ~= nil
            host:Destroy()
            local all = table.concat(Trace.events, ",")
            local expectedStartup = "component.init,host.init,component.ready,host.ready"
            local expectedAll = expectedStartup .. ",host.destroy,component.destroy,owned.destroy"
            if not missed and validInterface and delegated == 5 and componentTrace and startup == expectedStartup and all == expectedAll then
                return "PASS", "hooks, delegate, interface is/cast and component traceback"
            end
            return "FAIL", string.format("startup=%s all=%s interface=%s delegate=%s traceback=%s missed=%s", startup, all, tostring(validInterface), tostring(delegated), tostring(componentTrace), tostring(missed))
        end,
    })
end
if only == "" or only == "S57" then
    protocol.run({
        id = "S57", needsClients = false,
        act = function() end,
        judge = function(_replies: {Protocol.Participant}, _missed: boolean): (string, string)
            local host = ProbeHost.new()
            local value, absent = ProbeNarrow.Read(host), ProbeNarrow.Read(nil)
            host:Destroy()
            if value == 7 and absent == 0 then return "PASS", "narrowed host=7 nil=0" end
            return "FAIL", string.format("host=%s nil=%s expected=7,0", tostring(value), tostring(absent))
        end,
    })
end
if only == "S64" then
    protocol.awaitClients()
    local departing: Player? = Players:GetPlayers()[1]
    local oldCount = #PlayerStates.states
    protocol.run({
        id = "S64", needsClients = false,
        act = function()
            if departing then departing:Kick("S64 leave/state cleanup probe") end
        end,
        settle = function()
            if not departing then return false end
            return PlayerStates.Find((departing :: Player).UserId) == nil and #PlayerStates.states == oldCount - 1
        end,
        judge = function(_replies: {Protocol.Participant}, missed: boolean): (string, string)
            if missed or not departing then return "FAIL", "missing departing player or cleanup timeout" end
            local id = (departing :: Player).UserId
            local removed = PlayerStates.Find(id) == nil and #PlayerStates.states == oldCount - 1
            if not removed then return "FAIL", string.format("user=%d states=%d expected=%d", id, #PlayerStates.states, oldCount - 1) end
            return "PASS", string.format("kicked_user=%d player-state removed; remaining=%d", id, #PlayerStates.states)
        end,
        manual = { "With two clients connected in a normal Play session, run Only=S64; the first client is deliberately kicked and the server must report PlayerState cleanup PASS." },
    })
end
if only == "S63" then
    protocol.awaitClients()
    local observations = "not-run"
    protocol.run({
        id = "S63", needsClients = true,
        prepare = function()
            Wave.SetAutomatic(false); Wave.Reset(); Wave.StartMatch()
            if #Wave.enemies == 0 then Wave.Spawn() end
        end,
        act = function()
            local player = Players:GetPlayers()[1]
            local character = player and player.Character
            local root = character and character:FindFirstChild("HumanoidRootPart")
            local enemy = Wave.enemies[1]
            if not player or not root or not enemy then observations = "missing player/root/enemy"; return end
            local origin = (root :: any).Position
            enemy:SetPosition(origin + Vector3.new(0, 0, -10))
            local before = enemy.hp
            ArenaRemote.Shoot(player, { direction = Vector3.new(0, 0, -2) })
            local nonUnitUnchanged = enemy.hp == before
            ArenaRemote.Shoot(player, { direction = Vector3.new(0 / 0, 0, -1) })
            local nanUnchanged = enemy.hp == before
            enemy:SetPosition(origin + Vector3.new(0, 0, -110))
            ArenaRemote.Shoot(player, { direction = Vector3.new(0, 0, -1) })
            local rangeUnchanged = enemy.hp == before
            enemy:SetPosition(origin + Vector3.new(0, 0, -10)); enemy.hp = 0
            ArenaRemote.Shoot(player, { direction = Vector3.new(0, 0, -1) })
            local deadUnchanged = enemy.hp == 0
            observations = string.format("nonunit=%s nan=%s range=%s dead=%s", tostring(nonUnitUnchanged), tostring(nanUnchanged), tostring(rangeUnchanged), tostring(deadUnchanged))
            if not (nonUnitUnchanged and nanUnchanged and rangeUnchanged and deadUnchanged) then observations = "FAIL " .. observations end
        end,
        judge = function(replies: {Protocol.Participant}, missed: boolean): (string, string)
            local reasons = {}
            if missed then table.insert(reasons, "client settle timed out") end
            if string.sub(observations, 1, 4) == "FAIL" or observations == "not-run" or observations == "missing player/root/enemy" then table.insert(reasons, observations) end
            for _, reply in replies do if reply.payload.verdict ~= "PASS" then table.insert(reasons, reply.name .. ": " .. tostring(reply.payload.reason)) end end
            Wave.Reset(); Wave.SetAutomatic(true)
            if #reasons > 0 then return "FAIL", table.concat(reasons, "; ") end
            return "PASS", string.format("clients=%d server hit-validation %s", #replies, observations)
        end,
        manual = { "With two spawned clients, run Only=S63; expect nonunit, NaN, out-of-range and dead-target controls to preserve health." },
    })
end
if only == "S62" then
    protocol.awaitClients()
    local sawLobby, sawPlaying, sawWon = false, false, false
    protocol.run({
        id = "S62", needsClients = true,
        prepare = function()
            Wave.SetAutomatic(false); Wave.Reset(); Score.SetPhase(MatchPhase.Lobby)
            sawLobby = Score.phase == MatchPhase.Lobby
        end,
        act = function()
            Wave.SetAutomatic(true); Wave.StartMatch()
            sawPlaying = Score.phase == MatchPhase.Playing
            for _ = 1, 3 do
                if #Wave.enemies > 0 then Wave.RemoveFirst() end
                Wave.WaveCleared()
                if Score.phase == MatchPhase.Won then break end
            end
            sawWon = Score.phase == MatchPhase.Won
        end,
        judge = function(replies: {Protocol.Participant}, missed: boolean): (string, string)
            local reasons = {}
            if missed or not (sawLobby and sawPlaying and sawWon) then table.insert(reasons, string.format("missed=%s observed=%s,%s,%s", tostring(missed), tostring(sawLobby), tostring(sawPlaying), tostring(sawWon))) end
            for _, reply in replies do if reply.payload.verdict ~= "PASS" then table.insert(reasons, reply.name .. ": " .. tostring(reply.payload.reason)) end end
            Wave.SetAutomatic(true)
            if #reasons > 0 then return "FAIL", table.concat(reasons, "; ") end
            return "PASS", string.format("clients=%d scripted Lobby->Playing->Won", #replies)
        end,
        manual = { "With two clients connected, run Only=S62; expect a self-reported Lobby→Playing→Won result." },
    })
end
if only == "S61" then
    protocol.awaitClients()
    protocol.run({
        id = "S61", needsClients = true,
        prepare = function()
            Wave.SetAutomatic(false)
            Wave.StartMatch()
            if #Wave.enemies == 0 then Wave.Spawn() end
        end,
        act = function()
            local enemy = Wave.enemies[1]
            if enemy then enemy:SetPosition(Vector3.new(0, 0, 0)) end
            local heartbeat = (Wave :: any).__mint_static_handlers[1]
            if heartbeat then heartbeat.run(1 / 30) end
        end,
        judge = function(replies: {Protocol.Participant}, missed: boolean): (string, string)
            local reasons = {}
            if missed then table.insert(reasons, "server settle timed out") end
            if Score.phase ~= "Lost" or Wave.playing or #Wave.enemies ~= 0 then
                table.insert(reasons, string.format("server phase=%s playing=%s enemies=%d expected=Lost,false,0", tostring(Score.phase), tostring(Wave.playing), #Wave.enemies))
            end
            for _, reply in replies do if reply.payload.verdict ~= "PASS" then table.insert(reasons, reply.name .. ": " .. tostring(reply.payload.reason)) end end
            Wave.SetAutomatic(true)
            if #reasons > 0 then return "FAIL", table.concat(reasons, "; ") end
            return "PASS", string.format("clients=%d bounded forced-center loss", #replies)
        end,
        manual = { "With two clients connected, run Only=S61; expect a self-reported Lost result on server and clients." },
    })
end
if only == "S53" then
    if expected < 2 then
        protocol.record("S53", "SKIP", "late-join check requires ExpectedClients=2")
    else
        while #protocol.readyList() < 1 do task.wait(0.1) end
        if #Players:GetPlayers() ~= 1 then
            protocol.record("S53", "FAIL", string.format("expected exactly one client before mutation; observed=%d", #Players:GetPlayers()))
        else
        -- Hold the lobby transition during this isolated snapshot test; otherwise
        -- client 2 would start/reset a real match between Prepare and Collect.
        Lobby.started = true
        Score.AddScore(3)
        Wave.Spawn()
        local snapshotScore = Score.score
        print(string.format("S53 late-join-ready score=%d: add client 2 now", snapshotScore))
        protocol.awaitClients()
        protocol.run({
            id = "S53", needsClients = true,
            act = function() Score.AddScore(1) end,
            judge = function(replies: {Protocol.Participant}, missed: boolean): (string, string)
                local reasons = {}
                if missed then table.insert(reasons, "server settle timed out") end
                for _, reply in replies do
                    if reply.payload.verdict ~= "PASS" or reply.payload.before ~= snapshotScore or reply.payload.after ~= snapshotScore + 1 then
                        table.insert(reasons, reply.name .. ": " .. tostring(reply.payload.reason))
                    end
                end
                if #reasons > 0 then return "FAIL", table.concat(reasons, "; ") end
                return "PASS", string.format("clients=%d snapshot=%d changed=%d", #replies, snapshotScore, snapshotScore + 1)
            end,
        })
        end
    end
end
if only == "" or only == "P" or only == "S51" or only == "S52" or only == "S56" or only == "M" or only == "S58" or only == "S59" then protocol.awaitClients() end
if only == "" or only == "P" or only == "S51" then
    local target = Score.score + 1
    protocol.run({
        id = "S51", needsClients = true,
        prepare = function() if #Wave.enemies == 0 then Wave.Spawn() end end,
        act = function() Score.AddScore(1); (Wave.enemies[1] :: any):Damage(10) end,
        judge = function(replies: {Protocol.Participant}, missed: boolean): (string, string)
            local reasons = {}
            if missed then table.insert(reasons, "server settle timed out") end
            if runtimeDebug ~= (BuildInfo.mode == "debug") then table.insert(reasons, "build mismatch") end
            for _, reply in replies do
                if reply.payload.verdict ~= "PASS" then table.insert(reasons, reply.name .. ": " .. tostring(reply.payload.reason)) end
            end
            if #reasons > 0 then return "FAIL", table.concat(reasons, "; ") end
            return "PASS", string.format("clients=%d score=%d", #replies, target)
        end,
    })
end
if only == "" or only == "P" or only == "S52" then
    protocol.run({
        id = "S52", needsClients = true,
        prepare = function() if #Wave.enemies == 0 then Wave.Spawn() end end,
        act = function() Wave.RemoveFirst() end,
        judge = function(replies: {Protocol.Participant}, missed: boolean): (string, string)
            local reasons = {}
            if missed then table.insert(reasons, "server settle timed out") end
            for _, reply in replies do
                if reply.payload.verdict ~= "PASS" then table.insert(reasons, reply.name .. ": " .. tostring(reply.payload.reason)) end
            end
            if #reasons > 0 then return "FAIL", table.concat(reasons, "; ") end
            return "PASS", string.format("clients=%d removal and view cleanup observed", #replies)
        end,
    })
end
if only == "" or only == "S56" then
    local fast: any = nil
    local slow: any = nil
    local running = false
    protocol.run({
        id = "S56", needsClients = true,
        prepare = function() fast = ProbeFast.new(); slow = ProbeSlow.new() end,
        act = function() end,
        drive = function(_onStop: (string) -> ())
            running = true
            task.spawn(function()
                while running do
                    RunService.Heartbeat:Wait()
                    if running then fast:Tick(); slow:Tick() end
                end
            end)
            return function() running = false; fast:Destroy(); slow:Destroy() end
        end,
        judge = function(replies: {Protocol.Participant}, missed: boolean): (string, string)
            local reasons = {}
            if missed then table.insert(reasons, "server settle timed out") end
            for _, reply in replies do
                if reply.payload.verdict ~= "PASS" then table.insert(reasons, reply.name .. ": " .. tostring(reply.payload.reason)) end
            end
            if #reasons > 0 then return "FAIL", table.concat(reasons, "; ") end
            return "PASS", string.format("clients=%d rates=20Hz,5Hz", #replies)
        end,
    })
end
if only == "" or only == "M" or only == "S58" then
    protocol.run({
        id = "S58I", needsClients = true,
        prepare = function() Wave.SetAutomatic(false); Wave.Reset() end,
        act = function() end,
        judge = function(replies: {Protocol.Participant}, missed: boolean): (string, string)
            local reasons = {}
            if missed then table.insert(reasons, "server settle timed out") end
            for _, reply in replies do
                if reply.payload.verdict ~= "PASS" then table.insert(reasons, reply.name .. ": " .. tostring(reply.payload.reason)) end
            end
            if #reasons > 0 then return "FAIL", table.concat(reasons, "; ") end
            return "PASS", string.format("clients=%d idle baseline recorded", #replies)
        end,
    })
    local population = 40
    local running = false
    protocol.run({
        id = "S58", needsClients = true,
        prepare = function()
            Wave.SetAutomatic(false)
            Wave.Reset()
            for _ = 1, population do Wave.Spawn() end
        end,
        act = function() end,
        drive = function(_onStop: (string) -> ())
            running = true
            Replication.resetReport()
            local frames, frameSum, frameMax = 0, 0, 0
            local connection = RunService.Heartbeat:Connect(function(dt: number)
                frames += 1; frameSum += dt; frameMax = math.max(frameMax, dt)
                -- Exercise the real Enemy.Advance path during measurement; S58
                -- retains its synthetic population, but no longer measures idle models.
                for _, enemy in Wave.enemies do enemy:Advance(dt) end
            end)
            task.spawn(function()
                while running do
                    task.wait(0.25)
                    if running then
                        for _, enemy in ipairs(Wave.enemies) do (enemy :: any):Damage(1) end
                    end
                end
            end)
            return function()
                running = false
                connection:Disconnect()
                local report = Replication.report().Enemy or {}
                print((string.format :: any)("S58 server frames=%d avg_ms=%.2f max_ms=%.2f objects=%s ops_s=%.2f values_s=%.2f est_bytes_s=%.2f flush_us_s=%.2f", frames, if frames > 0 then frameSum * 1000 / frames else 0, frameMax * 1000, tostring(report.objects), report.opsPerSecond or 0, report.valuesPerSecond or 0, report.estimatedBytesPerSecond or 0, report.flushMicrosPerSecond or 0))
                Wave.Reset(); Wave.SetAutomatic(true)
            end
        end,
        judge = function(replies: {Protocol.Participant}, missed: boolean): (string, string)
            local reasons = {}
            if missed then table.insert(reasons, "server settle timed out") end
            for _, reply in replies do
                if reply.payload.verdict ~= "PASS" then table.insert(reasons, reply.name .. ": " .. tostring(reply.payload.reason)) end
            end
            if #reasons > 0 then return "FAIL", table.concat(reasons, "; ") end
            return "PASS", string.format("clients=%d population=%d", #replies, population)
        end,
    })
end
if only == "S59" then
    local baseline, baselineTracked = 0, 0
    local churned, samples = 0, 0
    local stable = true
    local baselinePool, cleanupPool = 0, 0
    local function registry(label: string)
        local stats = Replication.stats()
        local roster, pool = #Wave.enemies, (EnemyServer :: any).__pool:Available()
        print((string.format :: any)("REGISTRY S59 %s server roster=%d live_objects=%d tracked_players=%d syncing_players=%d pooled_available=%d churned=%d", label, roster, stats.objects, stats.trackedPlayers, stats.syncingPlayers, pool, churned))
        return stats.objects, roster, pool
    end
    protocol.run({
        id = "S59", needsClients = true,
        prepare = function()
            Wave.SetAutomatic(false); Wave.Reset()
            local initialStats = Replication.stats()
            baseline, baselineTracked = initialStats.objects, initialStats.trackedPlayers
            cleanupPool = (EnemyServer :: any).__pool:Available()
            for _ = 1, 10 do Wave.Spawn() end
            baselinePool = (EnemyServer :: any).__pool:Available()
            registry("start")
        end,
        act = function()
            -- The server owns the clock and does not issue Collect until this
            -- window and its final registry sample have completed.
            local entries = protocol.readyList()
            local step = if #entries > 0 then entries[1].step else 0
            local started, previous, credit, nextSample = os.clock(), os.clock(), 0, 60
            local function sample(label: string)
                local objects, roster, pool = registry(label)
                local stats = Replication.stats()
                local expectedBaseline = baseline - math.max(0, baselineTracked - stats.trackedPlayers)
                stable = stable and objects == expectedBaseline + 10 and roster == 10 and pool == baselinePool and stats.trackedPlayers == #protocol.readyList() and stats.syncingPlayers == 0
                samples += 1
                protocol.broadcast("Progress", "S59", step, { label = label })
            end
            sample("start-window")
            while true do
                local now = os.clock()
                local elapsed = math.min(now - started, churnWindow)
                credit += math.max(0, math.min(now - previous, churnWindow - math.min(previous - started, churnWindow))) * 10
                previous = now
                while elapsed >= nextSample and nextSample < churnWindow do
                    sample(string.format("t=%ds", nextSample))
                    nextSample += 60
                end
                if elapsed >= churnWindow then break end
                if credit >= 1 then
                    credit -= 1
                    Wave.RemoveFirst(); Wave.Spawn()
                    churned += 1
                else
                    task.wait(math.min(0.1, (1 - credit) / 10, churnWindow - elapsed))
                end
            end
            sample(string.format("final t=%ds", math.floor(churnWindow)))
        end,
        drive = function(_onStop: (string) -> ())
            return function() Wave.Reset(); registry("cleanup") end
        end,
        judge = function(replies: {Protocol.Participant}, missed: boolean): (string, string)
            local reasons = {}
            if missed then table.insert(reasons, "server settle timeout") end
            local minimum = math.ceil(churnWindow * 10 * 0.95)
            local expectedSamples = math.ceil(churnWindow / 60) + 1
            if not stable or samples ~= expectedSamples or churned < minimum then table.insert(reasons, string.format("stable=%s samples=%d expected_samples=%d churned=%d expected>=%d", tostring(stable), samples, expectedSamples, churned, minimum)) end
            for _, reply in replies do
                if reply.payload.verdict ~= "PASS" or reply.payload.samples ~= samples then
                    table.insert(reasons, reply.name .. ": " .. tostring(reply.payload.reason) .. " expected_samples=" .. tostring(samples))
                end
            end
            if #reasons > 0 then return "FAIL", table.concat(reasons, "; ") end
            return "PASS", string.format("clients=%d window_s=%d churned=%d samples=%d", #replies, churnWindow, churned, samples)
        end,
    })
    protocol.run({
        id = "S60", needsClients = true, act = function() end,
        judge = function(replies: {Protocol.Participant}, missed: boolean): (string, string)
            local reasons = {}
            local objects, roster, pool = registry("post-cleanup")
            local stats = Replication.stats()
            local expectedBaseline = baseline - math.max(0, baselineTracked - stats.trackedPlayers)
            if missed or objects ~= expectedBaseline or roster ~= 0 or pool ~= cleanupPool or stats.trackedPlayers ~= #protocol.readyList() or stats.syncingPlayers ~= 0 then
                table.insert(reasons, ((string.format :: any)("server objects=%d expected=%d roster=%d expected=0 pool=%d expected=%d tracked=%d expected=%d syncing=%d expected=0", objects, expectedBaseline, roster, pool, cleanupPool, stats.trackedPlayers, #protocol.readyList(), stats.syncingPlayers)))
            end
            for _, reply in replies do if reply.payload.verdict ~= "PASS" then table.insert(reasons, reply.name .. ": " .. tostring(reply.payload.reason)) end end
            Wave.SetAutomatic(true)
            if #reasons > 0 then return "FAIL", table.concat(reasons, "; ") end
            return "PASS", string.format("clients=%d post-cleanup server_objects=%d", #replies, objects)
        end,
    })
end
for _, line in protocol.summary() do print(line) end

print("PROBE done")
