--!strict
-- A shared struct used as a remote parameter. Every field needs a default so a
-- receiver can build an instance with `Purchase.new()`.
struct Purchase
    slot: ItemSlot = ItemSlot.Weapon
    id: string = "sword"
    count: number = 1
end
