--!strict
-- R0 SPIKE (a): client-side code calling a @server class *through the facade*.
-- Both lines below must type-check against the facade's exported type.
local ReplicatedStorage = game:GetService("ReplicatedStorage")
local Shop = require(ReplicatedStorage:WaitForChild("SpikeShared"):WaitForChild("ShopRemotes"))

-- (a) calling a remote type-checks, including the return type
Shop.Buy("sword", 1)
local price: number? = Shop.GetPrice("sword")
print(price)

-- Shop.Prices       -- NEGATIVE: uncomment; must be a TypeError (see negative/)
-- Shop.new()        -- NEGATIVE: uncomment; must be a TypeError
-- local p: Shop = nil  -- NEGATIVE: uncomment; must be a TypeError
