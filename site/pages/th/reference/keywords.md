---
translationOf: reference/keywords.md
sourceHash: 512c7d0d09584a09
reviewed: false
---

# คำสงวนและ annotation

คำที่ Mint เพิ่มให้กับ Luau จากรายชื่อที่คอมไพเลอร์ editor grammars และ highlighter ของเว็บไซต์นี้ใช้ร่วมกัน (`data/keywords.json` ใน repository)

**keywords ของ Mint เป็นแบบ contextual** มันมีความหมายเฉพาะที่จุดเริ่มต้นของบรรทัดระดับ top-level ของไฟล์ `.mint` เท่านั้น ข้างใน function body `local on = 1` และ `string.match(...)` คือ Luau ธรรมดา `true`, `false` และ `nil` เป็น literals ของ Luau ไม่ได้รับผลกระทบใด ๆ จากสิ่งนี้

ทุกคำด้านล่างถูกอธิบายและแสดงด้วย example สั้น ๆ; ทุก example ถูกตรวจโดย gate ของโปรเจกต์กับ compiler จริง (blocks ที่ marked พร้อม reason คืออันที่ยังคอมไพล์ไม่ได้) หน้านี้ครอบคลุม **63 of 63** keywords และ annotations ในที่ที่ keyword ไม่สามารถใช้ด้วยตัวเองในโปรแกรมที่คอมไพล์ได้ ประโยคที่อยู่รอบ ๆ จะบอกว่ามันเป็นส่วนหนึ่งของอะไร

## Header words {#header-words}

ที่ด้านบนของไฟล์ ทีละบรรทัด ก่อน member แรก มันอธิบาย class โดยรวม: ชื่อและ parent ของมัน tags ของมัน pooling, Roblox services ที่มันใช้, packages ที่มันใช้, components ที่มันใช้ และ interfaces ที่มัน implements

### `extends` {#extends}

parent class หนึ่งตัว `extends System` และ `extends Component` เป็นกรณีพิเศษ: ตัวแรกทำให้ class เป็น singleton ที่มี start-up และ shutdown phases, ตัวที่สองเป็นส่วนที่ใช้ซ้ำได้แทนที่จะเป็น class ที่สร้างได้ ในทุกกรณีอื่น parent อยู่ในไฟล์อื่นของโปรเจกต์

```mint check id=kw-extends name=KwSystem
--!strict
extends System
className KwSystem

on Startup()
    print("the game has started")
end
```

Teaching page: [Systems](../guide/systems); the reference: [Inheritance](./language#inheritance)

### `className` {#className}

ชื่อ class ถ้าไม่มี ชื่อไฟล์จะถูกใช้ `className` ยังใช้ตั้งชื่อ enums, structs และ interfaces ด้วย และเป็น spelling ที่เว็บไซต์นี้ใช้ในไฟล์เต็ม

```mint check id=kw-classname name=Gauge
--!strict
className Gauge

var Value: number = 0

func Bump()
    Value += 1
end
```

Teaching page: [Project layout](../start/layout); the reference: [Files](./language#files)

### `name` {#name}

spelling ทางเลือกของ `className` สำหรับไฟล์ที่ `className` อ่านแปลก ๆ (enums, structs) ทั้งสองแบบใช้ได้; อันละไฟล์

```mint check id=kw-name name=KwAxis
--!strict
name KwAxis

var Value: number = 0

func Bump()
    Value += 1
end
```

The reference: [Headers](./language#headers)

### `tags` {#tags}

Static tags ของทุก object ของ class Objects ที่ถูก tag เก็บรวบรวมด้วย `Mint.getTagged` ได้เฉพาะเมื่อ tags เป็น `tracked` (ดูด้านล่าง) ชื่อเหล่านั้นเป็น tags ใน registry ของ Mint เอง ไม่ใช่ CollectionService tags

```mint fragment id=kw-tags
tags Enemy, Red
```

Teaching page: [Tags](../guide/tags)

### `dynamic` {#dynamic}

อนุญาตให้ใช้ `AddTag` และ `RemoveTag` ตอน run time บน objects ของ class นี้ ถ้าไม่มี `dynamic tags` จะคอมไพล์แค่บรรทัด static `tags` เท่านั้น

```mint fragment id=kw-dynamic
dynamic tags
```

Teaching page: [Tags](../guide/tags)

### `tracked` {#tracked}

ทำให้ objects ที่มี tags เหล่านี้ใช้ได้ผ่าน `Mint.getTagged` จากไฟล์อื่น

```mint fragment id=kw-tracked
tracked tags Burning
```

Teaching page: [Tags](../guide/tags)

### `pooled` {#pooled}

Objects ที่ถูกทำลายของ class ถูก pooled และนำกลับมาใช้ใหม่แทนการ garbage-collected ด้วยตัวเลข จำนวนนั้นจะถูกสร้างล่วงหน้า

```mint fragment id=kw-pooled
pooled 32
```

Teaching page: [Pooling](../guide/pooling)

### `service` {#service}

Roblox services ที่ class นี้ใช้ตามชื่อ พวกมันถูกตรวจกับรายชื่อที่ฝังไว้ตอน build time และ bind ด้วย `game:GetService` ใน module ที่ generate ออกมา

```mint check id=kw-service name=KwServiceDemo
--!strict
className KwServiceDemo

service Players, RunService

func Ping()
    print("ok")
end
```

Teaching page: [Roblox services](./services)

### `package` {#package}

Packages ที่ class นี้ใช้ ตาม alias entries อยู่ใน `mint-packages.json`; `mint packages` แสดงรายการและ `mint packages sync` เขียน entries จาก manifest ของ Wally

```mint no-check reason="the snippet project has no mint-packages.json, so a declared package would not resolve"
package Greeter
```

Teaching page: [Packages (concept)](../concepts/packages); the reference: [packages](./packages)

### `use` {#use}

ประกอบ [components](../guide/components) เข้าไปใน class: fields, methods, signals และ handlers ของ component ถูกเพิ่มเข้าไปในมัน component เหล่านั้นต้องมีอยู่ในโปรเจกต์

```mint check id=kw-use-health project=kwuse name=KwUseHealth
--!strict
extends Component
className KwUseHealth

requires var hp: number

signal Died()

func TakeDamage(amount: number)
    hp -= amount
    if hp <= 0 then
        Died:Fire()
    end
end
```

```mint check id=kw-use project=kwuse
--!strict
className KwUseHost
use KwUseHealth

var hp: number = 30
```

Teaching page: [Components and composition](../guide/components)

### `implements` {#implements}

class ทำ [interface](./language#interfaces) นั้นได้สมบูรณ์: มันต้อง declare ทุก member ที่ interface แสดงรายการไว้ ด้วย types ที่ compatible `Damageable.is(value)` ทดสอบ object ใด ๆ กับ interface

```mint check id=kw-implements-iface project=kwiface name=DamageableKw
interface DamageableKw
func TakeDamage(amount: number)
end
```

```mint check id=kw-implements project=kwiface
--!strict
className KwShield
implements DamageableKw

var Strength: number = 10

func TakeDamage(amount: number)
    Strength -= amount
end
```

The reference: [Interfaces](./language#interfaces)

## Declaration words {#declaration-words}

ที่จุดเริ่มต้นของบรรทัดระดับ top-level พวกมันเริ่มต้น member (field, method, signal, handler), modifier ของมัน หรือไฟล์ข้อมูล (enum, struct, interface)

### `var` {#var}

Declare field ของทุก object ของ class `var Name: Type = value` ให้ type เอง; `var Name := value` infer มันสำหรับ literals ง่าย ๆ

```mint fragment id=kw-var
var Health: number = 100
```

Teaching page: [Classes](../guide/classes); the reference: [Fields](./language#fields)

### `func` {#func}

Declare method `func Name(parameters): ReturnType ... end`; methods มองเห็นชื่อ field เปล่า ๆ เป็น fields ของ `self`

```mint fragment id=kw-func members="var Health: number = 100"
func Damage(amount: number)
    Health -= amount
end
```

Teaching page: [Classes](../guide/classes); the reference: [Methods](./language#methods)

### `private` {#private}

เก็บ field หรือ method ออกจาก exported type ของ class เพื่อให้ members ข้างนอกไฟล์มองไม่เห็น เขียนก่อน `var`, `func`, `static` หรือ `reactive`

```mint fragment id=kw-private
private var Secret: string = ""
```

The reference: [Fields](./language#fields)

### `static` {#static}

ค่าเดียวต่อ class แทนที่จะเป็นหนึ่งค่าต่อ object — counter บน class ไม่ใช่บนแต่ละ instance นอกจากนี้ยังทำให้เป็น static method ด้วย

```mint fragment id=kw-static
static var Count: number = 0
```

The reference: [Fields](./language#fields)

### `override` {#override}

ใน subclass แทน method ของ parent `super.Method(...)` เรียกเวอร์ชันของ parent โดยมี dot

```mint check id=kw-override-base project=kwovr name=KwSpeaker
--!strict
className KwSpeaker

func Name(): string
    return "speaker"
end
```

```mint check id=kw-override project=kwovr
--!strict
className KwShouting
extends KwSpeaker

override func Name(): string
    return "SHOUTING SPEAKER"
end
```

The reference: [Inheritance](./language#inheritance)

### `reactive` {#reactive}

field ที่การเปลี่ยนแปลงยิง signal `Changed` — `<Name>Changed(new, old)` — เมื่อถูก assign ข้างในโค้ด Mint ด้วยค่าที่ต่างออกไป การเขียนจาก Luau ธรรมดาไม่ถูกมองเห็น

```mint fragment id=kw-reactive
reactive var Energy: number = 10
```

The reference: [Signals](./language#signals)

### `signal` {#signal}

Declare signal ของทุก object Fire มันด้วย `Signal:Fire(...)`; จากข้างนอก `object.Signal:Connect(callback)` `on Signal(...)` ข้างใน class declare handler ที่ถูก connect ใน ready phase

```mint fragment id=kw-signal
signal Hurt(amount: number)
```

Teaching page: [Signals and events](../guide/signals)

### `on` {#on}

Declare handler handlers มีสี่ชนิด: signals ของ class เอง, engine events และ start-up phases (`on Heartbeat`, `on Startup`, …), service events (`on Players.PlayerAdded`) และ tag lookups ดู reference สำหรับรายการทั้งหมด

```mint fragment id=kw-on
on Heartbeat(dt: number)
    print("frame", dt)
end
```

Teaching page: [Systems](../guide/systems); the reference: [Event handlers](./language#event-handlers)

### `enum` {#enum}

ไฟล์ของตัวเอง members ของมันเป็น strings (`CombatState.Idle`) ดังนั้น enums จึงอยู่รอด serialization และการเปรียบเทียบข้ามสายได้

```mint check id=kw-enum name=KwColor
enum KwColor
    Red
    Green
end
```

The reference: [Enums](./language#enums)

### `struct` {#struct}

ไฟล์ของตัวเอง: table ที่มี typed fields และ constructor `new` ซึ่ง trailing arguments ที่มี defaults สามารถข้ามได้

```mint check id=kw-struct name=KwPoint
struct KwPoint
    x: number = 0
    y: number = 0
end
```

The reference: [Structs](./language#structs)

### `interface` {#interface}

ไฟล์ของตัวเอง: รายการ methods และ signals โดยไม่มี bodies เหมือน contract class ที่ `implements` interface ต้อง match มัน ดู [implements](#implements)

```mint check id=kw-interface name=DamageableKw3
interface DamageableKw3
func TakeDamage(amount: number)
end
```

The reference: [Interfaces](./language#interfaces)

### `has` {#has}

สร้าง object ที่ owned หนึ่งตัวต่อ host object และทำลายมันพร้อมกับ host initializer ต้องเป็น `Class.new(...)`

```mint check id=kw-has-inv project=kwowned name=KwInventory
--!strict
className KwInventory

var Items: { string } = {}

func Add(item: string)
    table.insert(Items, item)
end
```

```mint check id=kw-has project=kwowned
--!strict
className KwSatchel
has inventory := KwInventory.new()
```

The reference: [Owned fields](./language#owned-fields)

### `delegates` {#delegates}

บนบรรทัด `has` ให้ host มี method ที่ส่งต่อไปยัง owned object: `delegates Add` ทำให้ `satchel.Add("torch")` เรียก `Add` ของ owned `Inventory`

```mint check id=kw-delegates project=kwowned
--!strict
className KwSatchelTwo
has inventory := KwInventory.new() delegates Add
```

The reference: [Owned fields](./language#owned-fields)

### `requires` {#requires}

ข้างใน component ระบุสิ่งที่ host ต้องมีให้: `requires var hp: number` หมายถึง host declare field `hp` ที่ type `number`; `requires func Describe(): string` — method ที่มี signature นั้น class ที่ `use` component โดยไม่มีให้คือ build error requirements มี modifiers หรือ annotations ไม่ได้

```mint check id=kw-requires name=NeedsHpKw
--!strict
extends Component
className NeedsHpKw

requires var hp: number
requires func Describe(): string

signal Died()

func Take()
    hp -= 1
end
```

Teaching page: [Components and composition](../guide/components); the reference: [Components](./language#components)

## Words inside a method {#words-inside-a-method}

ส่วนเสริมของ Luau ข้างใน function bodies: การทดสอบ `is`, `match` ที่มี `case` และคำสั่ง `replicate(field)`

### `is` {#is}

`value is Class` คือ `Class.is(value)`: การทดสอบตอน runtime ว่าค่านี้สร้างโดย class นั้นหรือไม่ ใน `if` หรือ `elseif` ที่ condition เป็น `x is Class` โดยที่ `x` เป็น local หรือ parameter, `x` มี type `Class` ข้างใน branch นั้น

```mint check id=kw-is-barrel project=kwistest name=KwBarrel
--!strict
className KwBarrel

var Fuel: number = 5
```

```mint check id=kw-is project=kwistest
--!strict
className KwInspector

func FuelOf(thing: any): number
    if thing is KwBarrel then
        return thing.Fuel
    end
    return 0
end
```

The reference: [Type tests](./language#type-tests)

### `match` {#match}

จับคู่ค่าเดียวกับ enum members ค่าอาจเป็น expression ใด ๆ; arms เป็น qualified enum members คั่นด้วย commas, `case` หนึ่งตัวต่อ arm arms ไม่ fall through

```mint check id=kw-match-enum project=kwmatch name=KwState
enum KwState
    Idle
    Fighting
end
```

```mint check id=kw-match project=kwmatch
--!strict
className KwFighter

var State: KwState = KwState.Idle

func Describe(): string
    match State
    case KwState.Idle
        return "waiting"
    case KwState.Fighting
        return "active"
    else
        return "other"
    end
end
```

match ทับ enum ต้องกล่าวถึงทุก member หรือมี `else` branch — คอมไพเลอร์รู้ members และรายงานตัวที่ขาดหาย The reference: [match](./language#match)

### `case` {#case}

arm หนึ่งของ `match` arms เขียนเป็น `case Enum.Member` (หรือหลายตัวบนบรรทัดเดียว คั่นด้วย commas) คอมไพเลอร์ตรวจชื่อกับ enum ที่อยู่ใน scope; arm ไม่มีทางเป็น arbitrary Luau expression

```mint check id=kw-case-enum project=kwcase name=KwDoor
enum KwDoor
    Open
    Closed
end
```

```mint check id=kw-case project=kwcase
--!strict
className KwDoorman

var State: KwDoor = KwDoor.Open

func Describe(): string
    match State
    case KwDoor.Open
        return "open"
    case KwDoor.Closed
        return "closed"
    end
    return "unknown"
end
```

The reference: [match](./language#match)

### `replicate` {#replicate}

ข้างใน method ของ class `@server` ที่มี replicated fields `replicate(field)` mark field ว่าถูกเปลี่ยนและส่งมันออกไป สำหรับการเขียนที่คอมไพเลอร์มองไม่เห็น — ตัวอย่างเช่น table ที่ถูกเปลี่ยนผ่าน alias การเขียนที่คอมไพเลอร์มองเห็นจะถูก mark ให้อัตโนมัติ

```mint check id=kw-replicate plugins=replication
--!strict
@server
@replicated
className KwLog

@replicated var Log: { string } = {}

func Note(text: string)
    table.insert(Log, text)
    replicate(Log)
end
```

Teaching page: [Replicated fields](../guide/replicated-fields)

## Ordering words {#ordering-words}

หลัง parameters ของ handler `on` ของ frame event พวกมันจัดลำดับ handlers ของ class นี้เทียบกับของ class อื่น

### `before` {#before}

handler ของ class นี้สำหรับ frame event รันก่อน handler ของ `Class` สำหรับ event เดียวกัน

```mint check id=kw-before-physics project=kwbefore name=KwPhysics
--!strict
className KwPhysics

on Heartbeat(dt: number)
    print("physics", dt)
end
```

```mint check id=kw-before project=kwbefore
--!strict
className KwEffectsBefore

on Heartbeat(dt: number) before KwPhysics priority 1
    print("effects", dt)
end
```

The reference: [Event handlers](./language#event-handlers)

### `after` {#after}

handler ของ class นี้สำหรับ frame event รันหลัง handler ของ `Class` สำหรับ event เดียวกัน

```mint check id=kw-after-clock project=kwafter name=KwClock
--!strict
className KwClock

on Heartbeat(dt: number)
    print("clock", dt)
end
```

```mint check id=kw-after project=kwafter
--!strict
className KwEffectsAfter

on Heartbeat(dt: number) after KwClock priority 2
    print("effects", dt)
end
```

The reference: [Event handlers](./language#event-handlers)

### `priority` {#priority}

tie-breaker ระหว่าง handlers ของ event เดียวกันที่ไม่ได้ถูกจัดลำดับไว้เป็นอย่างอื่น เลขน้อยกว่ารันก่อน `before` หรือ `after` เลือกข้าง; `priority` จัดลำดับภายในข้างนั้น

```mint check id=kw-priority-physics project=kwprio name=KwPhysicsThree
--!strict
className KwPhysicsThree

on Heartbeat(dt: number)
    print("physics", dt)
end
```

```mint check id=kw-priority project=kwprio
--!strict
className KwEffectsPrio

on Heartbeat(dt: number) before KwPhysicsThree priority 3
    print("effects", dt)
end
```

cycle ใน before/after graph คือ [`MINT0703`](./errors#MINT0703) The reference: [Event handlers](./language#event-handlers)

## Annotations {#annotations}

เขียนด้วย `@` บนบรรทัดของตัวเองหรือก่อน declaration `@server` และ `@client` ให้ side แก่ class; `@ready` mark field ที่ถูก initialize ใน ready phase

### `@server` {#at-server}

class เป็น server class: มันถูกคอมไพล์เข้าไปใน server โค้ดของมันไม่ไปถึง clients เลย และ reference จาก client คือ error (ยกเว้น remotes และ replicated facades)

```mint check id=kw-server name=KwServer
--!strict
@server
className KwServer

func F()
end
```

The reference: [Sides](./language#sides)

### `@client` {#at-client}

class เป็น client class: มันถูกคอมไพล์เข้าไปใน client และ reference จาก server คือ error (ยกเว้น remotes และ views)

```mint check id=kw-client name=KwClient
--!strict
@client
className KwClient

func F()
end
```

The reference: [Sides](./language#sides)

### `@ready` {#at-ready}

field ที่ initializer ของมันอาจ yield ได้: มันรันใน ready phase แทนใน constructor ดังนั้น `WaitForChild` และการเรียกคล้ายกันจึงปลอดภัยที่นั่น

```mint check id=kw-ready name=KwSpawner
--!strict
className KwSpawner
service Workspace

@ready var Spawn: Instance = Workspace:WaitForChild("Spawn")

func F()
end
```

Teaching page: [Classes](../guide/classes); the reference: [Fields](./language#fields)

## Annotations of the built-in plugins {#annotations-of-the-built-in-plugins}

ชื่อที่ถูกจอง: พวกมันใช้ได้เฉพาะเมื่อ plugin ที่เป็นเจ้าของมันถูก listed ใน `plugins` ใน `mint.config` และไม่มี plugin ของคุณเองใดที่ define พวกมันได้

### `@remote` {#at-remote}

ต้องการ `replication` บน `static func` ของ class ที่มี explicit side ทำให้ function นั้นถูกเรียกได้จากอีกฝั่ง Bounds บน parameters อาจเขียนใน annotation ได้

```mint check id=kw-remote plugins=replication
--!strict
@server
className KwShop

static var Revenue: number = 0

@remote(itemId = { maxLen = 32 })
static func Buy(player: Player, itemId: string)
    Revenue += 1
end
```

Teaching page: [Remotes](../guide/remotes); the reference: [Remotes](./language#remotes)

### `@replicated` {#at-replicated}

ต้องการ `replication` บน class `@server` mark class ว่า replicated เพื่อให้ clients ได้ facade ที่ generate ออกมา; บน field ของ class นั้น ส่งค่าของ field ไปยังทุก client

```mint check id=kw-replicated plugins=replication
--!strict
@server
@replicated
className KwGlow

@replicated var Charge: number = 0

func Add(amount: number)
    Charge += amount
end
```

Teaching page: [Replicated fields](../guide/replicated-fields); the reference: [Replicated fields](./language#replicated-fields)

### `@component` {#at-component}

ต้องการ `component` สร้าง object ของ class สำหรับทุก Roblox instance ที่มี CollectionService tag และทำลายมันเมื่อ tag หรือ instance หายไป ไม่ใช่สิ่งเดียวกับ `extends Component`

```mint check id=kw-component plugins=component
--!strict
@client
@component("Spinner")
className KwSpinner

var Part: Instance = nil :: any

func _init(instance: Instance)
    Part = instance
end
```

Teaching page: [Components and composition](../guide/components); the reference: [Tagged instances](./language#tagged-instances)

### `@bind` {#at-bind}

ต้องการ `replication` บน class `@client` สร้าง object ของมันหนึ่งตัวต่อทุก replica ของ class ที่ระบุชื่อใน argument

```mint check id=kw-bind-lamp project=kwview plugins=replication
--!strict
@server
@replicated
className KwLamp

@replicated var Lit: boolean = false
```

```mint check id=kw-bind project=kwview plugins=replication
--!strict
@client
@bind(KwLamp)
className KwLampView

func _init()
    print("a lamp appeared", target.Id)
end
```

Teaching page: [Client views](../guide/views); the reference: [Client views](./language#client-views)

## Luau keywords {#luau-keywords}

keywords ของ Luau เอง ถูก listed ไว้ที่นี่เพราะ highlighters ต้องใช้ Mint ไม่เปลี่ยนความหมายของพวกมัน ทุก example ด้านล่างคอมไพล์เป็นส่วนหนึ่งของ Mint class ถ้าคุณมาจากภาษาอื่น [Coming from Luau](../guide/from-luau) คือที่เริ่มต้น Luau language reference (luau.org) อธิบายพวกมันไว้เต็มรูปแบบ

### `and` {#and}

Logical and คืน operand ตัวสุดท้ายเมื่อทั้งสอง truthy

```mint fragment=body id=kw-and
local both = true and false
print(both)
```

### `break` {#break}

ออกจาก loop ที่ครอบอยู่นอกสุด

```mint fragment=body id=kw-break
for i = 1, 10 do
    if i > 3 then
        break
    end
    print(i)
end
```

### `do` {#do}

เปิด scope block ที่ explicit โดยปกติเพื่อครอบ locals หรือเพื่อถือ body ของ `while`/`for`

```mint fragment=body id=kw-do
do
    local scoped = 1
    print(scoped)
end
```

### `else` {#else}

branch สุดท้ายของ `if` chain

```mint fragment=body id=kw-else
local x = 7
if x > 10 then
    print("big")
else
    print("small")
end
```

### `elseif` {#elseif}

branch ระหว่างกลางของ `if` chain

```mint fragment=body id=kw-elseif
local x = 7
if x > 10 then
    print("big")
elseif x > 5 then
    print("medium")
else
    print("small")
end
```

### `end` {#end}

ปิด block: `if`, `for`, `while`, `do`, `repeat` ถูกปิดด้วย `until`, function ถูกปิดด้วย `end`

```mint fragment=body id=kw-end
if true then
    print("yes")
end
```

### `false` {#false}

false literal

```mint fragment=body id=kw-false
local flag = false
print(flag)
```

### `for` {#for}

numeric และ generic loop `for i = a, b do` iterate range; `for k, v in pairs(t) do` iterate keys และ values

```mint fragment=body id=kw-for
for i = 1, 3 do
    print(i)
end
```

### `function` {#function}

Declare function การ declare `local function` ระดับ top-level ในไฟล์ `.mint` ถูก copy ไปที่ output โดยไม่เปลี่ยน; `func` คือ spelling ของ class-member

```mint fragment=body id=kw-function
local function helper(n: number): number
    return n * 2
end
print(helper(21))
```

### `if` {#if}

conditional statement

```mint fragment=body id=kw-if
local x = 7
if x > 5 then
    print("big enough")
end
```

### `in` {#in}

separator ของ generic-for ระหว่าง loop variables และ iterator expression

```mint fragment=body id=kw-in
for key, value in pairs({ a = 1, b = 2 }) do
    print(key, value)
end
```

### `local` {#local}

Declare local variable ถูก scope ไว้ที่ block ที่ใกล้ที่สุด

```mint fragment=body id=kw-local
local count = 1
print(count)
```

### `nil` {#nil}

absent-value literal ใน Luau `--!strict`, `nil` ไม่ได้ถูกตรวจ; นอก strict mode มันคือต้นเหตุของ failures เงียบ ๆ ส่วนใหญ่ ดังนั้นเริ่มไฟล์ด้วย `--!strict`

```mint fragment=body id=kw-nil
local missing = nil
print(missing)
```

### `not` {#not}

Logical negation

```mint fragment=body id=kw-not
local ok = not false
print(ok)
```

### `or` {#or}

Logical or คืน operand ตัวแรกที่ truthy ซึ่งทำให้ `x or default` เป็น idiom fallback ที่ใช้กันปกติ

```mint fragment=body id=kw-or
local label = nil or "default"
print(label)
```

### `repeat` {#repeat}

เปิด loop `repeat ... until`: body รันอย่างน้อยหนึ่งครั้ง

```mint fragment=body id=kw-repeat
local n = 0
repeat
    n += 1
    print(n)
until n >= 2
```

### `return` {#return}

จบ function และส่งค่าคืน methods ของ Mint `return` ที่ตอนท้าย; `return` เปล่า ๆ หยุด function ก่อนเวลา

```mint fragment=body id=kw-return
local function helper(): number
    return 41 + 1
end
print(helper())
```

### `then` {#then}

แยก condition ของ `if`/`elseif` ออกจาก body ของมัน

```mint fragment=body id=kw-then
local x = 7
if x > 5 then
    print("big enough")
end
```

### `true` {#true}

true literal

```mint fragment=body id=kw-true
local flag = true
print(flag)
```

### `until` {#until}

ปิด loop `repeat`; loop จบเมื่อ condition หลัง `until` เป็น truthy

```mint fragment=body id=kw-until
local n = 0
repeat
    n += 1
until n >= 2
print(n)
```

### `while` {#while}

conditional loop: มันรันขณะที่ condition เป็น truthy

```mint fragment=body id=kw-while
local n = 0
while n < 2 do
    n += 1
end
print(n)
```

### `continue` {#continue}

ข้ามไปยัง iteration ถัดไปของ loop ที่ครอบอยู่นอกสุด

```mint fragment=body id=kw-continue
for i = 1, 4 do
    if i == 2 then
        continue
    end
    print(i)
end
```

### `type` {#type}

Declare Luau type alias การ declare `type` ระดับ top-level ในไฟล์ `.mint` ถูก copy ไปที่ output โดยไม่เปลี่ยน เหมือน `local`

```mint check id=kw-type name=KwTypeDemo
--!strict
className KwTypeDemo

type Id = number

func Show(id: Id)
    print(id)
end
```

### `export` {#export}

Export type alias หรือ value ออกจากไฟล์ เหมือนใน Luau modules การ declare `export type` ระดับ top-level ในไฟล์ `.mint` ถูก copy ไปที่ output โดยไม่เปลี่ยน

```mint check id=kw-export name=KwExportDemo
--!strict
className KwExportDemo

export type Id = number

func Show(id: Id)
    print(id)
end
```

ดู [language reference](./language) สำหรับว่าสิ่งเหล่านี้เชื่อมเข้ากับ Mint file อย่างไร และ [Keywords and annotations](./keywords) สำหรับคำเฉพาะของ Mint ที่ listed ไว้ข้างบน
