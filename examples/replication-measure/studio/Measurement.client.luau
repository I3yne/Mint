--!strict
-- Silent during load; exactly one line per measurement window.
local ReplicatedStorage = game:GetService("ReplicatedStorage")
local shared = ReplicatedStorage:WaitForChild("SharedContent")
local Replication = require(shared.Mint.Replication)
local Replica = require(shared.MeasureObjectReplica)
local bus = ReplicatedStorage:WaitForChild("MintS49Measurement") :: RemoteEvent
bus.OnClientEvent:Connect(function(phase: string, expectedObjects: number?)
    if phase == "settle" then
        while Replica.count() < (expectedObjects or 0) do task.wait(0.1) end
    elseif phase == "begin" then
        Replication.resetReport()
    else
        local row = Replication.report().MeasureObject
        if row then
            print((string.format :: any)("S49 client %s objects=%d ops/s=%.2f values/s=%.2f estimatedBytes/s=%.2f apply_us/s=%.2f", phase, row.objects, row.opsPerSecond, row.valuesPerSecond, row.estimatedBytesPerSecond, row.applyMicrosPerSecond))
        else
            warn("S49 client has no MeasureObject replica descriptor")
        end
    end
    bus:FireServer(phase)
end)
bus:FireServer("ready")
