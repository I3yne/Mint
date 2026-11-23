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
local PlayerState = require(Shared.PlayerStateReplica)
local Players = game:GetService("Players")
local ClientCode = Players.LocalPlayer:WaitForChild("PlayerScripts"):WaitForChild("ClientCode")
local EnemyView = require(ClientCode:WaitForChild("EnemyView"))
local PlayerStateView = require(ClientCode:WaitForChild("PlayerStateView"))
local Fast = require(Shared.ProbeFastReplica)
local Slow = require(Shared.ProbeSlowReplica)
local BuildInfo = require(Shared.MintBuildInfo)
local found = Bus.remote(false)
while not found do task.wait(0.1); found = Bus.remote(false) end
local wire = found :: RemoteEvent
local armedCheck, armedStep, oldScore, oldHp, enemyId = "", 0, 0, 0, 0
local readyCount, changeCount, changeOld, changeNew = 0, 0, 0, 0
local fastChanges, slowChanges = 0, 0
local function countViews(class: any, targetId: number?): number
    local count = 0
    for _, view in Binding.liveViews() do
        if class.is(view) and (targetId == nil or view.target.Id == targetId) then count += 1 end
    end
    return count
end
local function enemyViewCount(id: number?): number
    return countViews(EnemyView, id)
end
local function playerStateViewCount(): number
    return countViews(PlayerStateView, nil)
end
local idleFrameMs = 0
local churnSamples, churnPending = 0, 0
local churnStable = true
local fastConnection: any = nil
local slowConnection: any = nil
Score.onReady(function() readyCount += 1 end)
local function send(kind: Bus.Kind, check: string, step: number, payload: {[string]: any}?)
    wire:FireServer(Bus.message(kind, check, step, payload))
end
wire.OnClientEvent:Connect(function(raw: any)
    local message = Bus.accept(raw)
    if not message then return end
    if message.kind == "Prepare" then
        if message.check == "S59" or message.check == "S60" then
            if message.check == "S59" then churnSamples = 0; churnPending = 0; churnStable = true end
            local expected = if message.check == "S59" then 10 else 0
            local deadline = os.clock() + 30
            while (Enemy.count() ~= expected or enemyViewCount(nil) ~= expected or playerStateViewCount() ~= PlayerState.count() or PlayerState.count() ~= #Players:GetPlayers()) and os.clock() < deadline do task.wait(0.05) end
            armedCheck, armedStep = message.check, message.step
            send("Armed", message.check, message.step)
            return
        end
        if message.check == "S58I" then
            local deadline = os.clock() + 30
            while (Enemy.count() ~= 0 or enemyViewCount(nil) ~= 0 or playerStateViewCount() ~= PlayerState.count() or PlayerState.count() ~= #Players:GetPlayers()) and os.clock() < deadline do task.wait(0.05) end
            armedCheck, armedStep = message.check, message.step
            send("Armed", message.check, message.step)
            return
        end
        if message.check == "S58" then
            local deadline = os.clock() + 30
            while (Enemy.count() ~= 40 or enemyViewCount(nil) ~= 40 or playerStateViewCount() ~= PlayerState.count() or PlayerState.count() ~= #Players:GetPlayers()) and os.clock() < deadline do task.wait(0.05) end
            armedCheck, armedStep = message.check, message.step
            send("Armed", message.check, message.step)
            return
        end
        if message.check == "S56" then
            local deadline = os.clock() + 30
            while (Fast.count() == 0 or Slow.count() == 0) and os.clock() < deadline do task.wait(0.05) end
            armedCheck, armedStep = message.check, message.step
            fastChanges, slowChanges = 0, 0
            fastConnection = Fast.ValueChanged:Connect(function() fastChanges += 1 end)
            slowConnection = Slow.ValueChanged:Connect(function() slowChanges += 1 end)
            send("Armed", message.check, message.step)
            return
        end
        local deadline = os.clock() + 30
        while Enemy.count() == 0 and os.clock() < deadline do task.wait(0.05) end
        local replicas = Enemy.getAll()
        table.sort(replicas, function(a: any, b: any) return a.Id < b.Id end)
        local first = replicas[1]
        armedCheck, armedStep, oldScore = message.check, message.step, Score.score
        enemyId = if first then first.Id else 0
        oldHp = if first then first.hp else 0
        if message.check == "S53" then
            Score.ScoreChanged:Connect(function(new: number, old: number)
                changeCount += 1; changeNew = new; changeOld = old
            end)
        end
        send("Armed", message.check, message.step)
    elseif message.kind == "Progress" and message.check == "S59" and message.check == armedCheck and message.step == armedStep then
        churnPending += 1
        local deadline = os.clock() + 5
        while (Enemy.count() ~= 10 or enemyViewCount(nil) ~= 10 or playerStateViewCount() ~= PlayerState.count() or PlayerState.count() ~= #Players:GetPlayers()) and os.clock() < deadline do task.wait(0.05) end
        local replicas, views = Enemy.count(), enemyViewCount(nil)
        local label = if message.payload then tostring(message.payload.label) else "missing-label"
        print(string.format("REGISTRY S59 %s client replicas=%d views=%d", label, replicas, views))
        churnStable = churnStable and replicas == 10 and views == 10
        churnSamples += 1; churnPending -= 1
        return
    elseif message.kind == "Collect" and message.check == armedCheck and message.step == armedStep then
        if message.check == "S63" then
            local deadline = os.clock() + 10
            while (Enemy.count() == 0 or enemyViewCount(nil) == 0) and os.clock() < deadline do task.wait(0.05) end
            local ok = Enemy.count() == 1 and enemyViewCount(nil) == 1 and Score.phase == "Playing"
            local verdict = if ok then "PASS" else "FAIL"
            local reason = string.format("phase=%s enemy_replicas=%d enemy_views=%d expected=Playing,1,1", tostring(Score.phase), Enemy.count(), enemyViewCount(nil))
            print(string.format("RESULT S63: %s %s build=%s", verdict, reason, BuildInfo.mode))
            send("Result", message.check, message.step, { verdict = verdict, reason = reason })
            return
        end
        if message.check == "S62" then
            local deadline = os.clock() + 10
            while Score.phase ~= "Won" and os.clock() < deadline do task.wait(0.05) end
            local ok = Score.phase == "Won" and Enemy.count() == 0 and enemyViewCount(nil) == 0
            local verdict = if ok then "PASS" else "FAIL"
            local reason = string.format("phase=%s enemy_replicas=%d enemy_views=%d expected=Won,0,0", tostring(Score.phase), Enemy.count(), enemyViewCount(nil))
            print(string.format("RESULT S62: %s %s build=%s", verdict, reason, BuildInfo.mode))
            send("Result", message.check, message.step, { verdict = verdict, reason = reason })
            return
        end
        if message.check == "S61" then
            local deadline = os.clock() + 10
            while Score.phase ~= "Lost" and os.clock() < deadline do task.wait(0.05) end
            local replicas, views = Enemy.count(), enemyViewCount(nil)
            local ok = Score.phase == "Lost" and replicas == 0 and views == 0 and PlayerState.count() == playerStateViewCount()
            local verdict = if ok then "PASS" else "FAIL"
            local reason = string.format("phase=%s enemy_replicas=%d enemy_views=%d player_states=%d player_state_views=%d expected=Lost,0,0,equal", tostring(Score.phase), replicas, views, PlayerState.count(), playerStateViewCount())
            print(string.format("RESULT S61: %s %s build=%s", verdict, reason, BuildInfo.mode))
            send("Result", message.check, message.step, { verdict = verdict, reason = reason })
            return
        end
        if message.check == "S59" then
            local deadline = os.clock() + 10
            while churnPending > 0 and os.clock() < deadline do task.wait(0.05) end
            local ok = churnStable and churnSamples >= 2 and churnPending == 0
            local verdict = if ok then "PASS" else "FAIL"
            local reason = string.format("stable=%s samples=%d pending=%d expected=true,>=2,0", tostring(churnStable), churnSamples, churnPending)
            print(string.format("RESULT S59: %s %s build=%s", verdict, reason, BuildInfo.mode))
            send("Result", message.check, message.step, { verdict = verdict, reason = reason, samples = churnSamples })
            return
        end
        if message.check == "S60" then
            local replicas, views = Enemy.count(), enemyViewCount(nil)
            local stateReplicas, stateViews = PlayerState.count(), playerStateViewCount()
            local verdict = if replicas == 0 and views == 0 and stateReplicas == stateViews then "PASS" else "FAIL"
            local reason = string.format("enemy_replicas=%d enemy_views=%d player_states=%d player_state_views=%d expected=0,0,equal,equal", replicas, views, stateReplicas, stateViews)
            print(string.format("REGISTRY S59 post-cleanup client replicas=%d views=%d player_states=%d player_state_views=%d", replicas, views, stateReplicas, stateViews))
            print(string.format("RESULT S60: %s %s build=%s", verdict, reason, BuildInfo.mode))
            send("Result", message.check, message.step, { verdict = verdict, reason = reason })
            return
        end
        if message.check == "S58I" then
            local frames, total = 0, 0
            local connection = RunService.Heartbeat:Connect(function(dt: number) frames += 1; total += dt end)
            local started = os.clock()
            while os.clock() - started < 4 do task.wait(0.05) end
            connection:Disconnect()
            idleFrameMs = if frames > 0 then total * 1000 / frames else 0
            local enemyReplicas, enemyViews = Enemy.count(), enemyViewCount(nil)
            local stateReplicas, stateViews = PlayerState.count(), playerStateViewCount()
            local ok = frames > 0 and enemyReplicas == 0 and enemyViews == 0 and stateReplicas == stateViews
            local reason = (string.format :: any)("frames=%d idle_avg_ms=%.3f enemy_replicas=%d enemy_views=%d player_states=%d player_state_views=%d", frames, idleFrameMs, enemyReplicas, enemyViews, stateReplicas, stateViews)
            local verdict = if ok then "PASS" else "FAIL"
            print(string.format("RESULT S58I: %s %s build=%s", verdict, reason, BuildInfo.mode))
            send("Result", message.check, message.step, { verdict = verdict, reason = reason })
            return
        end
        if message.check == "S58" then
            local before = Enemy.count()
            Replication.resetReport()
            local frames, frameSum, frameMax = 0, 0, 0
            local connection = RunService.Heartbeat:Connect(function(dt: number)
                frames += 1; frameSum += dt; frameMax = math.max(frameMax, dt)
            end)
            local started = os.clock()
            while os.clock() - started < 4 do task.wait(0.05) end
            connection:Disconnect()
            local report = Replication.report().Enemy or {}
            print((string.format :: any)("S58 client frames=%d avg_ms=%.2f max_ms=%.2f objects=%s ops_s=%.2f est_bytes_s=%.2f apply_us_s=%.2f", frames, if frames > 0 then frameSum * 1000 / frames else 0, frameMax * 1000, tostring(report.objects), report.opsPerSecond or 0, report.estimatedBytesPerSecond or 0, report.applyMicrosPerSecond or 0))
            local loadedMs = if frames > 0 then frameSum * 1000 / frames else 0
            local ratio = if idleFrameMs > 0 then loadedMs / idleFrameMs else 0
            print((string.format :: any)("S58 client comparison idle_ms=%.3f loaded_ms=%.3f loaded_idle_ratio=%.3f", idleFrameMs, loadedMs, ratio))
            local replicas, views = Enemy.count(), enemyViewCount(nil)
            local stateReplicas, stateViews = PlayerState.count(), playerStateViewCount()
            local ok = before == 40 and replicas == 40 and views == 40 and stateReplicas == stateViews and frames > 0 and idleFrameMs > 0
            local verdict = if ok then "PASS" else "FAIL"
            local reason = (string.format :: any)("start=%d enemy_replicas=%d enemy_views=%d player_states=%d player_state_views=%d window_s=4 expected=40,40,equal,equal idle_ms=%.3f loaded_ms=%.3f ratio=%.3f", before, replicas, views, stateReplicas, stateViews, idleFrameMs, loadedMs, ratio)
            print(string.format("RESULT S58: %s %s build=%s", verdict, reason, BuildInfo.mode))
            send("Result", message.check, message.step, { verdict = verdict, reason = reason })
            return
        end
        if message.check == "S56" then
            local started = os.clock()
            while os.clock() - started < 4 do task.wait(0.05) end
            fastConnection:Disconnect(); slowConnection:Disconnect()
            local ok = fastChanges >= 10 and slowChanges >= 3 and fastChanges >= slowChanges * 2
            local verdict = if ok then "PASS" else "FAIL"
            local reason = string.format("fast=%d slow=%d window_s=4 expected=fast>=10,slow>=3,fast>=2*slow", fastChanges, slowChanges)
            print(string.format("RESULT S56: %s %s build=%s", verdict, reason, BuildInfo.mode))
            send("Result", message.check, message.step, { verdict = verdict, reason = reason, fast = fastChanges, slow = slowChanges })
            return
        end
        if message.check == "S53" then
            local deadline = os.clock() + 30
            while (Score.score ~= oldScore + 1 or changeCount == 0) and os.clock() < deadline do task.wait(0.05) end
            local ok = Score.isReady() and readyCount == 1 and changeCount == 1 and changeOld == oldScore and changeNew == oldScore + 1 and Enemy.count() > 0 and enemyViewCount(enemyId) == 1 and PlayerState.count() == playerStateViewCount() and PlayerState.count() == #Players:GetPlayers()
            local reason = (string.format :: any)("before=%d after=%d ready=%d events=%d old=%d new=%d enemy_replicas=%d enemy_views=%d player_states=%d player_state_views=%d", oldScore, Score.score, readyCount, changeCount, changeOld, changeNew, Enemy.count(), enemyViewCount(enemyId), PlayerState.count(), playerStateViewCount())
            local verdict = if ok then "PASS" else "FAIL"
            print(string.format("RESULT S53: %s %s build=%s", verdict, reason, BuildInfo.mode))
            send("Result", message.check, message.step, { verdict = verdict, reason = reason, before = oldScore, after = Score.score })
            return
        end
        if message.check == "S52" then
            local deadline = os.clock() + 30
            local viewExists = true
            repeat
                viewExists = false
                viewExists = enemyViewCount(enemyId) > 0
                if not Enemy.getById(enemyId) and not viewExists then break end
                task.wait(0.05)
            until os.clock() >= deadline
            local ok = enemyId ~= 0 and not Enemy.getById(enemyId) and not viewExists and PlayerState.count() == playerStateViewCount() and PlayerState.count() == #Players:GetPlayers()
            local reason = string.format("enemy=%d replica_removed=%s enemy_view_removed=%s player_states=%d player_state_views=%d", enemyId, tostring(not Enemy.getById(enemyId)), tostring(not viewExists), PlayerState.count(), playerStateViewCount())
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
                if EnemyView.is(view) and view.target.Id == enemyId then displayedHp = view.displayedHp end
            end
            if Score.score == oldScore + 1 and observedHp == oldHp - 10 and displayedHp == observedHp then break end
            task.wait(0.05)
        until os.clock() >= deadline
        local replicas, views = Enemy.count(), enemyViewCount(nil)
        local stateReplicas, stateViews = PlayerState.count(), playerStateViewCount()
        local ok = Score.isReady() and Score.score == oldScore + 1 and enemyId ~= 0 and observedHp == oldHp - 10 and displayedHp == observedHp and replicas == views and stateReplicas == stateViews
        local reason = (string.format :: any)("score=%s expected=%s ready=%s enemy=%d hp=%d expected_hp=%d view_hp=%d enemy_replicas=%d enemy_views=%d player_states=%d player_state_views=%d", tostring(Score.score), tostring(oldScore + 1), tostring(Score.isReady()), enemyId, observedHp, oldHp - 10, displayedHp, replicas, views, stateReplicas, stateViews)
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
