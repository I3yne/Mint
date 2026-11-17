--!strict
-- S49: standalone, Rojo-synced, server-side load. Clients remain silent.
local ReplicatedStorage = game:GetService("ReplicatedStorage")
local RunService = game:GetService("RunService")
local ServerScriptService = game:GetService("ServerScriptService")
local Mint = require(ReplicatedStorage.SharedContent.Mint.Mint)
local Replication = require(ReplicatedStorage.SharedContent.Mint.Replication)
local MeasureObject = require(ServerScriptService.ServerCode.MeasureObject)
local objects = math.clamp((script:GetAttribute("Objects") :: number?) or 1000, 1, 10000)
local fields = math.clamp((script:GetAttribute("Fields") :: number?) or 3, 1, 3)
local clients = math.max((script:GetAttribute("ExpectedClients") :: number?) or 2, 1)
local seconds = math.max((script:GetAttribute("WindowSeconds") :: number?) or 20, 5)
local bus = Instance.new("RemoteEvent")
bus.Name = "MintS49Measurement"
bus.Parent = ReplicatedStorage
local armed: {[Player]: boolean} = {}
local acknowledgements: {[Player]: boolean} = {}
local waitingPhase = "ready"
bus.OnServerEvent:Connect(function(player: Player, phase: string)
    if phase == "ready" then armed[player] = true end
    if phase == waitingPhase then acknowledgements[player] = true end
end)
local function countPresent(entries: {[Player]: boolean}): number
    local count = 0
    for player in entries do if player.Parent then count += 1 else entries[player] = nil end end
    return count
end
local function checkpoint(phase: string, expectedObjects: number?)
    waitingPhase = phase
    table.clear(acknowledgements)
    bus:FireAllClients(phase, expectedObjects)
    while countPresent(acknowledgements) < clients do
        print("S49 waiting for clients to acknowledge " .. phase)
        task.wait(2)
    end
end
while not Mint.started or Replication.stats().trackedPlayers < clients or Replication.stats().syncingPlayers > 0 or countPresent(armed) < clients do
    print("S49 waiting for Mint and synced clients")
    task.wait(2)
end
local function show(phase: string)
    local row = Replication.report().MeasureObject
    print(string.format("S49 %s objects=%d ops/s=%.2f values/s=%.2f estimatedBytes/s=%.2f flush_us/s=%.2f apply_us/s=%.2f seconds=%.1f", phase, row.objects, row.opsPerSecond, row.valuesPerSecond, row.estimatedBytesPerSecond, row.flushMicrosPerSecond, row.applyMicrosPerSecond, row.elapsedSeconds))
end
print(string.format("S49 ready clients=%d N=%d M=%d window=%ds; record Roblox Network stats", clients, objects, fields, seconds))
checkpoint("begin"); Replication.resetReport()
task.wait(seconds); show("idle"); checkpoint("idle")
local roster: {any} = table.create(objects)
for i = 1, objects do roster[i] = MeasureObject.new() end
-- Wait until every client has all replicas before starting the steady-load window.
checkpoint("settle", objects)
checkpoint("begin"); Replication.resetReport()
local elapsed, accumulator = 0, 0
while elapsed < seconds do
    local dt = RunService.Heartbeat:Wait()
    elapsed += dt; accumulator += dt
    if accumulator >= 0.05 then
        accumulator %= 0.05
        for _, object in roster do object:Tick(fields) end
    end
end
show("loaded"); checkpoint("loaded")
for _, object in roster do object:Destroy() end
print("S49 complete; record server and client report rows and idle/loaded Roblox Network stats")
