--!strict
local ReplicatedStorage = game:GetService("ReplicatedStorage")
local RunService = game:GetService("RunService")
local Shared = ReplicatedStorage:WaitForChild("SharedContent")
local ProbeShared = ReplicatedStorage:WaitForChild("StudioProbeShared")
local Bus = require(ProbeShared.ProbeBus)
local Settle = require(ProbeShared.ProbeSettle)
local Replication = require(Shared.Mint.Replication)
local Mint = require(Shared.Mint.Mint)
local Binding = require(Shared.Mint.Binding)
local Score = require(Shared.ScoreSystemReplica)
local Enemy = require(Shared.EnemyReplica)
local BuildInfo = require(Shared.MintBuildInfo)
local found = Bus.remote(false)
while not found do task.wait(0.1); found = Bus.remote(false) end
local wire = found :: RemoteEvent
local armedCheck, armedStep, oldScore, oldHp, enemyId = "", 0, 0, 0, 0
local function send(kind: Bus.Kind, check: string, step: number, payload: {[string]: any}?)
    wire:FireServer(Bus.message(kind, check, step, payload))
end
wire.OnClientEvent:Connect(function(raw: any)
    local message = Bus.accept(raw)
    if not message then return end
    if message.kind == "Prepare" then
        local deadline = os.clock() + 30
        while Enemy.count() == 0 and os.clock() < deadline do task.wait(0.05) end
        local replicas = Enemy.getAll()
        table.sort(replicas, function(a: any, b: any) return a.Id < b.Id end)
        local first = replicas[1]
        armedCheck, armedStep, oldScore = message.check, message.step, Score.score
        enemyId = if first then first.Id else 0
        oldHp = if first then first.hp else 0
        send("Armed", message.check, message.step)
    elseif message.kind == "Collect" and message.check == armedCheck and message.step == armedStep then
        if message.check == "S52" then
            local deadline = os.clock() + 30
            local viewExists = true
            repeat
                viewExists = false
                for _, view in Binding.liveViews() do
                    if view.target.Id == enemyId then viewExists = true end
                end
                if not Enemy.getById(enemyId) and not viewExists then break end
                task.wait(0.05)
            until os.clock() >= deadline
            local ok = enemyId ~= 0 and not Enemy.getById(enemyId) and not viewExists
            local reason = string.format("enemy=%d replica_removed=%s view_removed=%s", enemyId, tostring(not Enemy.getById(enemyId)), tostring(not viewExists))
            local verdict = if ok then "PASS" else "FAIL"
            print(string.format("RESULT S52: %s %s build=%s", verdict, reason, BuildInfo.mode))
            send("Result", message.check, message.step, { verdict = verdict, reason = reason })
            return
        end
        local deadline = os.clock() + 30
        local observedHp, displayedHp = -1, -1
        repeat
            local replica = Enemy.getById(enemyId)
            observedHp = if replica then replica.hp else -1
            for _, view in Binding.liveViews() do
                if view.target.Id == enemyId then displayedHp = view.displayedHp end
            end
            if Score.score == oldScore + 1 and observedHp == oldHp - 10 and displayedHp == observedHp then break end
            task.wait(0.05)
        until os.clock() >= deadline
        local replicas, views = Enemy.count(), #Binding.liveViews()
        local ok = Score.isReady() and Score.score == oldScore + 1 and enemyId ~= 0 and observedHp == oldHp - 10 and displayedHp == observedHp and replicas == views
        local reason = (string.format :: any)("score=%s expected=%s ready=%s enemy=%d hp=%d expected_hp=%d view_hp=%d replicas=%d views=%d", tostring(Score.score), tostring(oldScore + 1), tostring(Score.isReady()), enemyId, observedHp, oldHp - 10, displayedHp, replicas, views)
        local verdict = if ok then "PASS" else "FAIL"
        print(string.format("RESULT S51: %s %s build=%s", verdict, reason, BuildInfo.mode))
        send("Result", message.check, message.step, { verdict = verdict, reason = reason })
    end
end)
local snapshotAt: number? = nil
local state = { healthyFor = 0, worstFrame = 0 }
local previous = os.clock()
while true do
    local dt = RunService.Heartbeat:Wait()
    local now = os.clock()
    Settle.frame(state, math.max(dt, now - previous)); previous = now
    local ready = Score.isReady()
    if ready and not snapshotAt then snapshotAt = now; state.healthyFor = 0; state.worstFrame = 0 end
    local observed = Settle.evaluate({ loaded = game:IsLoaded(), mint = Mint.started, snapshot = ready,
        snapshotAt = snapshotAt, now = now, healthyFor = state.healthyFor, worstFrame = state.worstFrame })
    if observed.settled then break end
end
local mismatch = Settle.buildMismatch(BuildInfo.mode, Replication.isDebug())
if mismatch then warn(mismatch) end
send("Ready", "", 0, { build = BuildInfo.mode, debug = Replication.isDebug() })
