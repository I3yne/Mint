--!strict
-- R0 SPIKE (not shipped code): the facade module the compiler would generate for
-- a @server class with remotes. Its exported type contains ONLY the remote
-- stubs, which is what makes opposite-side access safe.
local Net = require(script.Parent.Net)

export type Facade = {
    Buy: (itemId: string, count: number) -> (),
    GetPrice: (itemId: string) -> number?,
}

local facade = {}

function facade.Buy(itemId: string, count: number): ()
    Net.fireServer({ name = "Shop.Buy" }, itemId, count)
end

function facade.GetPrice(itemId: string): number?
    return Net.invokeServer({ name = "Shop.GetPrice" }, 5, itemId)
end

return facade :: Facade
