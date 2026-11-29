---
translationOf: examples/shop.md
sourceHash: 900a7677a2ae0848
reviewed: false
---

# shop

remote ในทุกทิศทาง ที่มี enum หนึ่งตัวและ struct สองตัวเป็นพารามิเตอร์

```text
examples/shop/src/
  shared/ItemSlot.mint     enum
  shared/Purchase.mint     struct, a remote parameter
  shared/Receipt.mint      struct, a request's return value
  server/Shop.mint         client-to-server remotes
  client/Hud.mint          server-to-client remotes
```

## ข้อมูล {#the-data}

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

struct เป็นพารามิเตอร์ของ remote ได้เมื่อมันเป็น shared และ field ทุกตัวมี type ที่ส่งได้ ฝั่งผู้รับตรวจความถูกต้องของ field ทุกตัว

## จาก client ไป server {#client-to-server}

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

`Buy` เป็น event ส่วน `GetPrice` มี type ของค่าที่คืน จึงเป็น request คอมเมนต์ในไฟล์เป็นของตัวอย่างเอง

## จาก server ไป client {#server-to-client}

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

## การเรียก {#calling-them}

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

บน client นั้น `Shop` คือ facade ที่สร้างขึ้น มันมี `Buy`, `GetPrice` และ `Greet` และไม่มีส่วนอื่นของ class

## สิ่งที่ตัวอย่างนี้ไม่ได้ทำ {#what-this-example-does-not-do}

`Buy` เชื่อคำสั่งซื้อ: มันไม่ตรวจว่าผู้เล่นจ่ายได้หรือไม่ ตัวอย่างนี้แสดงหน้าตาของ remote ไม่ใช่ตัวอย่างของร้านค้า ดู[replication กับความปลอดภัย](../concepts/security)

## วิธีรัน {#run-it}

```sh
mint build examples/shop
mint check examples/shop
```

`examples/shop/run.luau` ให้ server กับ client โต้ตอบกันใน Lune ด้วยเครือข่ายจำลอง รวมถึงการเรียกที่ต้องถูกปฏิเสธ

## ตรวจสอบแล้ว {#verified}

แบบ headless: build ตรวจด้วยตัวแก้ type ทั้งสองแบบ และรันตั้งแต่ต้นจนจบใน Lune ทั้ง debug และ release ใน Roblox Studio กับ client จริง เจ้าของโปรเจกต์เคยรัน remote ของตัวอย่างนี้ในรอบแรกของ replication: event, request, เป้าหมายจาก server ไป client ทั้งสามแบบ การตรวจความถูกต้อง และขีดจำกัดอัตรา ดู[สถานะการตรวจสอบ](../project/verification#remotes)
