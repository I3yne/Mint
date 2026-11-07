--!strict
@client
className Hud

-- Server to client, to one player (the default for a `@client` class). The
-- server-side stub is `Hud.ShowMessage(target, text)`; the handler never
-- declares the target.
@remote(text = { maxLen = 200 })
static func ShowMessage(text: string)
    print(string.format("[hud] %s", text))
end

-- Server to client, to everyone. The stub takes no target: `Hud.Announce(text)`.
@remote(to = all, text = { maxLen = 200 })
static func Announce(text: string)
    print(string.format("[hud] (all) %s", text))
end

-- Server to client, to everyone but one player. The handler still never
-- declares the target: the generated stub is `Hud.AnnounceExcept(excluded,
-- text)`, and the excluded player is not an argument the client receives.
@remote(to = except, text = { maxLen = 200 })
static func AnnounceExcept(text: string)
    print(string.format("[hud] (all except the caller) %s", text))
end

-- Client to server, so this file also demonstrates the opposite direction: a
-- client class calling a server class's remotes through its facade.
static func BuySword(): ()
    local order = Purchase.new()
    order.slot = ItemSlot.Weapon
    order.id = "sword"
    order.count = 1
    -- `Shop` here is the *facade*, not the server class: the require resolves to
    -- ShopRemotes and only the stubs exist on this side.
    Shop.Buy(order)
end

static func AskPrice(): Receipt?
    return Shop.GetPrice("sword")
end
