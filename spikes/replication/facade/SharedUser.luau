--!strict
-- R0 SPIKE (c): a *shared* module importing the facade. Facades are shared
-- modules, so a shared file must be allowed to import one and call its stubs.
local ReplicatedStorage = game:GetService("ReplicatedStorage")
local Shop = require(ReplicatedStorage:WaitForChild("SpikeShared"):WaitForChild("ShopRemotes"))

local function quote(): number?
    return Shop.GetPrice("sword")
end

return { quote = quote }
