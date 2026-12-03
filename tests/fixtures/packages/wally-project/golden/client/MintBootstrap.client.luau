--!strict
-- [mint] generated bootstrap
local __mint_replicated = game:GetService("ReplicatedStorage")
if not __mint_replicated:FindFirstChild("MintShared") then
    warn("Mint bootstrap: waiting up to 5s for ReplicatedStorage." .. "MintShared")
    if not __mint_replicated:WaitForChild("MintShared", 5) then warn("Mint bootstrap: ReplicatedStorage." .. "MintShared" .. " missing after 5s; client modules will fail to load") end
end
local Mint = require(game:GetService("ReplicatedStorage").MintShared.Mint.Mint)
local _ = require(script.Parent.Classes)
local _ = require(game:GetService("ReplicatedStorage").MintShared.common.ServiceUser)
Mint.setStartupTrace(true)
Mint.runPhases(10)
