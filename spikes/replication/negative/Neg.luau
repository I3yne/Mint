--!strict
-- R0 SPIKE (b): every line marked ERROR must be reported by luau-lsp, because
-- the facade's exported type contains only remote stubs. The clean call must
-- produce no diagnostic.
local ReplicatedStorage = game:GetService("ReplicatedStorage")
local Shop = require(ReplicatedStorage:WaitForChild("SpikeShared"):WaitForChild("ShopRemotes"))

Shop.Buy("sword", 1)          -- OK: must stay clean

local prices = Shop.Prices    -- ERROR: not a remote (field on the facade)
local made = Shop.new()       -- ERROR: not a remote (method on the facade)
local typed: Shop = nil       -- ERROR: facade used as a class type
return { prices, made, typed }
