--!strict
-- [mint] generated bootstrap
local Mint = require(game:GetService("ReplicatedStorage").MintShared.Mint.Mint)
local _ = require(script.Parent.Classes)
local _ = require(game:GetService("ReplicatedStorage").MintShared.common.ServiceUser)
Mint.setStartupTrace(true)
Mint.runPhases(10)
