--!strict
@server
className Shop

-- Static state: a `@remote` handler is a static function, so it can only touch
-- static members. Revenue lives here rather than in a separate module because
-- the example is about the remote surface, not layering.
static var revenue := 0
static var lastBuyer: Player? = nil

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

-- A second client-to-server event, with no parameters beyond the implicit
-- player. `Greet` exercises the zero-argument arity, which the runtime must
-- reject extra arguments for.
@remote
static func Greet(player: Player)
    print(string.format("[shop] greeting %s", player.Name))
end

static func PriceFor(id: string): number
    return if id == "sword" then 25 elseif id == "shield" then 40 else 5
end

static func PriceOf(order: Purchase): number
    return if order.slot == ItemSlot.Weapon then 25 else 5
end

static func Revenue(): number
    return revenue
end

static func LastBuyer(): Player?
    return lastBuyer
end
