# shop

Remotes in every direction, with an enum and two structs as parameters.

```text
examples/shop/src/
  shared/ItemSlot.mint     enum
  shared/Purchase.mint     struct, a remote parameter
  shared/Receipt.mint      struct, a request's return value
  server/Shop.mint         client-to-server remotes
  client/Hud.mint          server-to-client remotes
```

## The data

```mint file=examples/shop/src/shared/Purchase.mint
--!strict
-- A shared struct used as a remote parameter. Every field needs a default so a
-- receiver can build an instance with `Purchase.new()`.
struct Purchase
    slot: ItemSlot = ItemSlot.Weapon
    id: string = "sword"
    count: number = 1
end
```

A struct can be a remote parameter when it is shared and all its fields are of types that can be sent. The receiver validates every field.

## Client to server

```mint file=examples/shop/src/server/Shop.mint lines=11-30
-- Client to server event. The client stub is `Shop.Buy(order)`: `player` is
-- supplied by the engine, so it never appears at a call site.
@remote
static func Buy(player: Player, order: Purchase)
    revenue += PriceOf(order)
    lastBuyer = player
    print(string.format("[shop] %s bought %s x%d", player.Name, order.id, order.count))
end

-- Client to server request. The declared return type makes the stub return
-- `Receipt?`: nil means timeout, validation failure or handler error,
-- deliberately not distinguished (replication plan 2.2 rule 4).
@remote(timeout = 5, id = { maxLen = 200 })
static func GetPrice(player: Player, id: string): Receipt
    print(string.format("[shop] %s asked the price of %s", player.Name, id))
    local receipt = Receipt.new()
    receipt.id = id
    receipt.paid = PriceFor(id)
    return receipt
end
```

`Buy` is an event; `GetPrice` has a return type and is therefore a request. The comments in the file are the example's own.

## Server to client

```mint file=examples/shop/src/client/Hud.mint lines=5-25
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
```

## Calling them

```mint file=examples/shop/src/client/Hud.mint lines=27-41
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
```

On the client, `Shop` is the generated facade. It has `Buy`, `GetPrice` and `Greet`, and nothing else of the class.

## What this example does not do

`Buy` trusts the order: it does not check that the player can pay. It is an example of the remote surface, not of a shop. See [Replication and security](../concepts/security).

## Run it

```sh
mint build examples/shop
mint check examples/shop
```

`examples/shop/run.luau` plays a server and a client against each other in Lune, with a simulated network, including a call that must be rejected.

## Verified

Headless: built, checked with both solvers and run end to end in Lune, in debug and release. In Roblox Studio, with real clients, the owner ran the remotes of this example in the first replication round: events, requests, all three server-to-client targets, validation and rate limit. See the [verification status](../project/verification#remotes).
