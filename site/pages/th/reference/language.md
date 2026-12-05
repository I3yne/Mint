---
translationOf: reference/language.md
sourceHash: eb1a0e70e23fb421
reviewed: false
---

# ภาษา

Mint คือ Luau ที่เพิ่ม class declarations และส่วนเสริมเล็กน้อยข้างใน function bodies หน้านี้แสดงทุก construct สำหรับเหตุผลและเวลาที่ควรใช้แต่ละอย่าง ดู [guides](../guide/)

ทุก block `mint` ในหน้านี้ถูกคอมไพล์โดย gate ของโปรเจกต์ด้วย compiler จริง block ที่ marked ว่า *fragment* คือส่วนหนึ่งของไฟล์; gate ห่อมันด้วย class ก่อนคอมไพล์ แต่ละ block ของ generated Luau ถูกเขียนโดยคอมไพเลอร์ ไม่ได้พิมพ์เอง blocks ถูกพิสูจน์ว่าคอมไพล์; มันไม่ถูกรัน และไม่ได้รัน luau-lsp บนทุกอัน

## Files {#files}

ไฟล์ `.mint` declare สิ่งเดียวเท่านั้น: class (กรณีปกติ), [System](#systems), [component](#components), [interface](#interfaces), [enum](#enums) หรือ [struct](#structs) ไฟล์ `.luau` ใน source directory ถูก copy ไปที่ output โดยไม่เปลี่ยน

ไฟล์มีสามส่วน ตามลำดับนี้:

1. mode comment ที่เป็น optional (`--!strict`) และ annotations สำหรับทั้ง class (`@server`);
2. header lines ทีละบรรทัด;
3. members: fields, methods, signals, handlers และ top-level Luau ธรรมดา (`local`, `local function`, `type`)

```mint check id=file-shape
--!strict
@server
className Counter

local STEP = 1

var Count: number = 0

func Increment(): number
    Count += STEP
    return Count
end
```

keywords ของ Mint เป็นแบบ contextual: มันมีความหมายเฉพาะที่จุดเริ่มต้นของบรรทัดระดับ top-level เท่านั้น ข้างใน function body `local on = 1` และ `string.match(...)` คือ Luau ธรรมดา รายการทั้งหมดอยู่ใน [Keywords and annotations](./keywords)

เริ่มไฟล์ด้วย `--!strict` Mint ไม่มี type checker ของตัวเอง; luau-lsp ตรวจ Luau ที่ generate ออกมา และมันตรวจไฟล์ที่ไม่มี mode comment ใน nonstrict mode ซึ่งความผิดพลาดเกี่ยวกับ `nil` ส่วนใหญ่จะไม่ถูกรายงาน ดู [Strictness and lints](../guide/lints)

### การประกาศหลายบรรทัดและ class types {#multi-line-declarations-and-class-types}

declarations (`var` type annotations และ initializers, รายการพารามิเตอร์และ return types ของ `func`, `signal` และ `on`, `type` และ `export type` aliases, `local` statements และสมาชิกของ `struct` และ `interface`) สามารถเขียนข้ามหลายบรรทัดได้ทุกที่ที่ Luau ยอมรับ และ Luau ที่ generate ออกมาคงหมายเลขบรรทัดของต้นฉบับไว้:

```mint check id=multiline-decls
--!strict
className Waypoint

var Position: {
    x: number,
    y: number,
} = {
    x = 0,
    y = 0,
}

func Move(
    target: {
        x: number,
        y: number,
    }
)
    Position = target
end
```

ทุก class และ component จะ export Luau structural type ที่เป็น public ภายใต้ `className` ที่ประกาศไว้ (`export type Waypoint = { ... }` บวก `export type <FileStem> = <ClassName>` เมื่อ `className` ต่างจากชื่อไฟล์) ทำให้ไฟล์ Mint อื่นสามารถใช้ `Waypoint` เป็น type ของ field, พารามิเตอร์ หรือค่าที่คืนได้โดยตรง ไฟล์ชื่อ `init.mint` จะ compile เป็น `<dir>/init.luau` ตามข้อตกลง directory-module ของ Rojo และ Luau (`<dir>.mint` และ `<dir>/init.mint` ที่อยู่ฝั่งเดียวกันจะรายงาน [`MINT0101`](./errors#MINT0101))

## Headers {#headers}

| Header | ความหมาย |
|---|---|
| `className Name` (or `name Name`) | ชื่อ class ถ้าไม่มี ชื่อไฟล์จะถูกใช้ |
| `extends Parent` | parent class หนึ่งตัว `extends System` และ `extends Component` เป็นกรณีพิเศษ ดูด้านล่าง |
| `service Players, RunService` | Roblox services ที่ไฟล์ใช้ตามชื่อ ดู [Roblox services](./services) |
| `package Greeter` | Packages ที่ไฟล์ใช้ตามชื่อ entries อยู่ใน `mint-packages.json`; `mint packages` แสดงรายการและ `mint packages sync` เขียน entries จาก manifest ของ Wally |
| `tags A, B` | Static tags ของทุก object ของ class |
| `dynamic tags` | อนุญาตให้ใช้ `AddTag` และ `RemoveTag` ตอน run time |
| `tracked tags A, B` | ทำให้ objects ที่มี tags เหล่านี้ใช้ได้ผ่าน `Mint.getTagged` |
| `pooled` or `pooled 32` | Objects ที่ถูกทำลายถูกนำกลับมาใช้ใหม่; ตัวเลขคือจำนวนที่สร้างล่วงหน้า |
| `use Health, Movement` | ประกอบ [components](#components) เข้าไปใน class |
| `implements Damageable` | class ทำ [interface](#interfaces) นั้นได้สมบูรณ์ |
| `has inventory := Inventory.new()` | [owned field](#owned-fields) |

Headers มาก่อน member แรก `service` และ `package` รับ block form ด้วย: ชื่อคั่นด้วย commas ข้างใน braces ทีละบรรทัดเป็น style ที่ document ไว้ อนุญาต comma ท้าย และ block อาจว่าง (declare ไม่มีอะไร):

```mint fragment id=header-block
service {
    Players,
    RunService,
}

func Ping()
end
```

form เดียวกันใช้ได้กับ `package` block นี้ไม่ถูกคอมไพล์ที่นี่: snippet project ไม่มี `mint-packages.json` ดังนั้น package ที่ declare ไว้จะ resolve ไม่ได้

```mint no-check reason="the snippet project has no mint-packages.json, so a declared package would not resolve"
package {
    Greeter,
    Promise,
}
```

## Sides {#sides}

`@server` หรือ `@client` บนบรรทัดแรกของไฟล์วาง class ไว้บน side หนึ่ง class ที่ไม่มีทั้งคู่ใช้ `defaultSide` จาก `mint.config` (`shared` โดยค่าเริ่มต้น) และ class แบบ shared ใช้ได้ทั้งสองฝั่ง

class ฝั่ง server อ้างอิงจากโค้ดฝั่ง client หรือ shared ไม่ได้ และกลับกัน ([`MINT0901`](./errors#MINT0901)) ข้อยกเว้นเดียวคือ class ที่มี [remotes](#remotes) หรือ [replicated fields](#replicated-fields): อีกฝั่งเห็น facade ที่ generate ของมัน

## Fields {#fields}

```mint fragment id=fields
var Health: number = 100
var Speed := 12
private var Secret: string = "hidden"
static var Count: number = 0
reactive var Energy: number = 10
```

- `var Name: Type = value` declare field ของทุก object
- `var Name := value` infer type สำหรับ literals ง่าย ๆ และ known Roblox constructors (`Vector3.new(...)`) ให้ type เองสำหรับอย่างอื่น โดยเฉพาะ tables
- `private` เก็บ field ออกจาก exported type ของ class
- `static` ทำให้มีค่าเดียวต่อ class แทนที่จะเป็นหนึ่งค่าต่อ object
- `reactive` generate signal `<Name>Changed(new, old)` ที่ยิงเมื่อ method หรือ handler ของโค้ด Mint assign ค่าที่ต่างออกไป ดู [Signals](#signals)
- modifiers เขียนตามลำดับ `private`, `static`, `reactive`

ข้างใน method ชื่อ field เปล่า ๆ หมายถึง field ของ object นี้: `Health -= 1` คือ `self.Health -= 1` local, parameter หรือ loop variable ต้องไม่มีชื่อเดียวกับ member

field ที่ marked `@ready` ได้ค่าของมันใน ready phase แทนใน constructor ดังนั้น initializer ของมันอาจ yield ได้:

```mint fragment id=ready-field header="service Workspace"
@ready var Spawn: Instance = Workspace:WaitForChild("Spawn")
```

## Methods {#methods}

```mint fragment id=methods members="var Health: number = 100"
func Damage(amount: number)
    Health = Clamp(Health - amount)
end

private func Clamp(value: number): number
    return math.clamp(value, 0, 100)
end

static func Describe(): string
    return "an object with health"
end
```

- `func` declare method การเรียก method ของ class เดียวกันด้วยชื่อเปล่า `Clamp(x)` หมายถึง `self:Clamp(x)`
- `private func` ไม่อยู่ใน exported type
- `static func` เป็นของ class; มันไม่มี `self` และใช้ instance members ไม่ได้
- ใน subclass, `override func` แทน method ของ parent และ `super.Method(...)` เรียกเวอร์ชันของ parent มันคือ `super.Method` โดยมี dot
- method ใช้เป็น value ด้วยชื่อเปล่าไม่ได้; ห่อมัน: `function() Damage(1) end`

Parameters มี default values ได้: `func _init(start: number = 100)`

## Construction and destruction {#construction-and-destruction}

`_init`, `_ready` และ `_destroy` คือ lifecycle methods

```mint check id=lifecycle
--!strict
className Crate

var Contents: string = "nothing"

func _init(contents: string)
    Contents = contents
end

func _ready()
    print("crate is ready:", Contents)
end

func _destroy()
    print("crate is gone")
end
```

สิ่งที่คอมไพเลอร์เขียนสำหรับไฟล์นี้ (release build):

```luau generated=lifecycle
--!strict
local __mint_Object = require(script.Parent.Mint.Object); local Crate = {} :: any; Crate.__index = Crate; Crate.__mint = true; Crate.Destroy = __mint_Object.Destroy; Crate.HasTag = __mint_Object.HasTag;



function Crate._init(self: CrateInternal, contents: string)
    self.Contents = contents
end

function Crate._ready(self: CrateInternal)
    print("crate is ready:", self.Contents)
end

function Crate._destroy(self: CrateInternal) if rawget(self :: any, "__destroying") and (getmetatable(self :: any) :: any)._destroy ~= Crate._destroy then rawset(self :: any, "__parentDestroyCalled", true) end;
    print("crate is gone")
end
-- [mint] generated
export type Crate = { Contents: string, Destroy: (self: Crate) -> (), HasTag: (self: Crate, tag: string) -> boolean, _init: (self: Crate, contents: string) -> (), _ready: (self: Crate) -> (), _destroy: (self: Crate) -> () }
type CrateInternal = Crate & {  }
function Crate.new(contents: string): Crate
    local self = (setmetatable({ Contents = "nothing" } :: any, Crate) :: any) :: CrateInternal
    self:_init(contents)
    task.spawn(function()
        if not __mint_Object.is(self) or rawget(self :: any, "__destroyed") then return end
        self:_ready()
    end)
    return self
end
function Crate.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Crate or (type(mt) == "table" and mt.__parent == Crate)
end
function Crate.cast(obj: any): Crate?
    if Crate.is(obj) then return obj :: Crate end
    return nil
end
type CrateClass = { new: (contents: string) -> Crate, is: (obj: any) -> boolean, cast: (obj: any) -> Crate?, Destroy: (self: Crate) -> (), HasTag: (self: Crate, tag: string) -> boolean, _init: (self: Crate, contents: string) -> (), _ready: (self: Crate) -> (), _destroy: (self: Crate) -> () }
return Crate :: CrateClass
```

- `Crate.new("apples")` สร้าง object; arguments คือของ `_init` `_init` รันทันทีและห้าม yield ([`MINT0420`](./errors#MINT0420) warns)
- `_ready` รันทีหลัง ใน thread ใหม่ และอาจ yield ได้ `@ready` fields ถูกตั้งค่าที่นั่น
- `object:Destroy()` รัน `_destroy`, disconnect handlers ของ object และทำความสะอาด `maid` ของมัน เรียก `Destroy` บนทุก object ที่คุณสร้าง
- `maid` คือ cleanup container ที่มีอยู่เมื่อไฟล์กล่าวถึงมัน: `maid:Add(connection)`

ทุก class ยังได้ `Crate.is(value)` และ `Crate.cast(value)` ดู [Type tests](#type-tests)

## Inheritance {#inheritance}

```mint check id=animal project=inherit
--!strict
className Animal

var Name: string = "animal"

func _init(name: string)
    Name = name
end

func Speak(): string
    return Name .. " makes a sound"
end
```

```mint check id=dog project=inherit
--!strict
className Dog
extends Animal

override func Speak(): string
    return super.Speak() .. ": woof"
end
```

class หนึ่ง extends class หนึ่งตัว `Dog.new("Rex")` ใช้ `_init` ของ `Animal` เพราะ `Dog` ไม่มีของตัวเอง Classes ถูกค้นหาด้วยชื่อได้ทุกที่ในโปรเจกต์; ไม่มี import lines

## Signals {#signals}

```mint fragment id=signals
signal Hurt(amount: number)
reactive var Energy: number = 10

func Damage(amount: number)
    Energy -= amount
    Hurt:Fire(amount)
end

on Hurt(amount: number)
    print("hurt by", amount)
end

on EnergyChanged(new: number, old: number)
    print("energy", old, "->", new)
end
```

- `signal Name(parameters)` declare signal ของทุก object Fire มันด้วย `Name:Fire(...)`; จากข้างนอก `object.Name:Connect(callback)`
- `on Name(...)` คือ handler Handlers ของ signals ของ object เองถูก connect ใน ready phase และ disconnected ตอน `Destroy`
- `reactive var` ยิง signal `Changed` ของมันสำหรับการ assign ใน methods และ handlers ของ Mint และเฉพาะเมื่อค่าต่างออกไป การเขียนจาก Luau ธรรมดาไม่ถูกมองเห็น

## Event handlers {#event-handlers}

`on` จัดการ engine events, service events และ start-up phases ด้วย

```mint check id=handlers
--!strict
@server
className Greeter
service Players

var Seen: number = 0

on Players.PlayerAdded(player: Player)
    Seen += 1
    print("hello", player.Name)
end

on Heartbeat(dt: number)
    if Seen > 100 then
        print("busy", dt)
    end
end

on Startup()
    print("the game has started")
end
```

module ที่ generate ออกมา: แต่ละ handler กลายเป็น function; class ลงทะเบียน frame handler ของมันกับ scheduler และ start-up handler กับ phase list

```luau generated=handlers
--!strict
local __mint_Object = require(game:GetService("ReplicatedStorage").MintShared.Mint.Object); local __mint_Maid = require(game:GetService("ReplicatedStorage").MintShared.Mint.Maid); local __mint_Schedule = require(game:GetService("ReplicatedStorage").MintShared.Mint.MintSchedule); local __mint_Scheduler = require(game:GetService("ReplicatedStorage").MintShared.Mint.Scheduler); __mint_Scheduler.configure(__mint_Schedule :: any); local __mint_Mint = require(game:GetService("ReplicatedStorage").MintShared.Mint.Mint); __mint_Mint.configure(__mint_Schedule :: any); local Greeter = {} :: any; Greeter.__index = Greeter; Greeter.__mint = true; Greeter.Destroy = __mint_Object.Destroy; Greeter.HasTag = __mint_Object.HasTag;

local Players = game:GetService("Players");



function Greeter.__on_Players_PlayerAdded_0(self: GreeterInternal, player: Player)
    self.Seen += 1
    print("hello", player.Name)
end

function Greeter.__on_Heartbeat_1(self: GreeterInternal, dt: number)
    if self.Seen > 100 then
        print("busy", dt)
    end
end

function Greeter.__on_Startup_2()
    print("the game has started")
end
-- [mint] generated
export type Greeter = { Seen: number, Destroy: (self: Greeter) -> (), HasTag: (self: Greeter, tag: string) -> boolean }
type GreeterInternal = Greeter & { maid: __mint_Maid.Maid }
__mint_Mint.registerPhase("Startup", "Greeter", Greeter.__on_Startup_2)
local __mint_batch_0 = __mint_Scheduler.register("Heartbeat", 0, Greeter, "__on_Heartbeat_1", false, "Greeter")
function Greeter.new(): Greeter
    local self = (setmetatable({ Seen = 0 } :: any, Greeter) :: any) :: GreeterInternal
    self.maid = __mint_Maid.new() :: any
    task.spawn(function()
        if not __mint_Object.is(self) or rawget(self :: any, "__destroyed") then return end
        self.maid:Connect((Players.PlayerAdded :: any), function(...) if not __mint_Object.is(self) or rawget(self :: any, "__destroyed") or rawget(self :: any, "__destroying") then return end; Greeter.__on_Players_PlayerAdded_0(self, ...) end)
        __mint_Scheduler.add(__mint_batch_0, self)
    end)
    return self
end
function Greeter.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Greeter or (type(mt) == "table" and mt.__parent == Greeter)
end
function Greeter.cast(obj: any): Greeter?
    if Greeter.is(obj) then return obj :: Greeter end
    return nil
end
type GreeterClass = { new: () -> Greeter, is: (obj: any) -> boolean, cast: (obj: any) -> Greeter?, Destroy: (self: Greeter) -> (), HasTag: (self: Greeter, tag: string) -> boolean }
return Greeter :: GreeterClass
```

| Handler | เมื่อไหร่ที่มันรัน |
|---|---|
| `on Heartbeat(dt)`, `on Stepped(time, dt)`, `on PreSimulation(dt)`, `on PostSimulation(dt)`, `on PreAnimation(dt)` | ทุกเฟรม ทั้งสองฝั่ง สำหรับทุก object ที่ยังมีชีวิตของ class Objects ทั้งหมดของ class ใช้ connection เดียวกัน |
| `on RenderStepped(dt)`, `on PreRender(dt)` | ทุกเฟรม เฉพาะฝั่ง client |
| `on Players.PlayerAdded(player)` | service event: `Service.Event` โดย service ถูกชื่อใน header `service` |
| `on PreStartup()`, `on Startup()`, `on PostStartup()` | ครั้งเดียว ใน start-up sequence ดู [Lifecycle and ordering](../concepts/lifecycle) |
| `on Shutdown()` | ฝั่ง server เท่านั้น: เมื่อ server ปิด |

frame events และ sides ของพวกมันคือรายชื่อใน `data/events.json` ของ repository ซึ่งมาจาก API dump ของ Roblox

Event ที่ไม่มีอยู่บน side ของ class คือ [`MINT0710`](./errors#MINT0710)

handler ของเฟรมสามารถถูกจัดลำดับกับ handler ของ class อื่นของ event เดียวกัน:

```mint check id=order-a project=order
--!strict
className Physics

on Heartbeat(dt: number)
    print("physics", dt)
end
```

```mint check id=order-b project=order
--!strict
className Effects

on Heartbeat(dt: number) after Physics priority 2
    print("effects", dt)
end
```

`before X`, `after X` และ `priority n` ใช้ได้ cycle คือ [`MINT0703`](./errors#MINT0703)

## Tags {#tags}

```mint check id=tags
--!strict
className Torch
tags Flammable
dynamic tags
tracked tags Burning

func Ignite()
    AddTag("Burning")
end

func IsBurning(): boolean
    return HasTag("Burning")
end

static func CountBurning(): number
    return #Mint.getTagged("Burning")
end
```

Tags เหล่านี้เป็นของ Mint เอง บน Mint objects มันไม่ใช่ CollectionService tags; สำหรับอันนั้น ดู [`@component`](#tagged-instances)

## Pooling {#pooling}

```mint check id=pooled
--!strict
className Bullet
pooled 64

var Speed: number = 100

func _init(speed: number)
    Speed = speed
end
```

constructor ที่ generate ออกมาเอา objects จาก pool:

```luau generated=pooled
--!strict
local __mint_Pool = require(script.Parent.Mint.Pool); local __mint_Object = require(script.Parent.Mint.Object); local Bullet = {} :: any; Bullet.__index = Bullet; Bullet.__mint = true; Bullet.Destroy = __mint_Object.Destroy; Bullet.HasTag = __mint_Object.HasTag;




function Bullet._init(self: BulletInternal, speed: number)
    self.Speed = speed
end

Bullet.__pool = __mint_Pool.new(64)
function Bullet.Destroy(self: any)
    if rawget(self, "__destroyed") then
        if Bullet.__debug then warn("double Destroy on pooled Bullet") end
        return
    end
    local __thread = rawget(self, "__mintReadyThread")
    if type(__thread) == "thread" and __thread ~= coroutine.running() and coroutine.status(__thread) == "suspended" then task.cancel(__thread) end
    __mint_Object.Destroy(self)
    if rawget(self, "__destroyed") then Bullet.__pool:Put(self) end
end
-- [mint] generated
export type Bullet = { Speed: number, Destroy: (self: Bullet) -> (), HasTag: (self: Bullet, tag: string) -> boolean, _init: (self: Bullet, speed: number) -> () }
type BulletInternal = Bullet & {  }
function Bullet.new(speed: number): Bullet
    local self = (setmetatable(Bullet.__pool:Take(), Bullet) :: any) :: BulletInternal
    self.Speed = 100
    local __mint_generation = rawget(self :: any, "__mintGeneration");
    self:_init(speed)
    if rawget(self :: any, "__mintGeneration") ~= __mint_generation or rawget(self :: any, "__destroyed") then return self end
    return self
end
function Bullet.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Bullet or (type(mt) == "table" and mt.__parent == Bullet)
end
function Bullet.cast(obj: any): Bullet?
    if Bullet.is(obj) then return obj :: Bullet end
    return nil
end
type BulletClass = { new: (speed: number) -> Bullet, is: (obj: any) -> boolean, cast: (obj: any) -> Bullet?, Destroy: (self: Bullet) -> (), HasTag: (self: Bullet, tag: string) -> boolean, _init: (self: Bullet, speed: number) -> () }
return Bullet :: BulletClass
```

`Bullet.new(...)` เอา object จาก pool เมื่อมีตัวว่าง และ `Destroy` คืนมันกลับ ค่าเริ่มต้นของ fields ถูกตั้งใหม่และ `_init` รันอีกครั้ง **อย่าเก็บ reference ไปยัง pooled object หลังจาก `Destroy` เด็ดขาด**: table เดียวกันอาจเป็นกระสุนอีกนัดไปแล้ว debug build ตรวจจับการใช้งานบางอย่างหลัง `Destroy` ได้; แต่มันทำให้พวกมันปลอดภัยไม่ได้

## Systems {#systems}

System คือ singleton: module เดียว ไม่มี objects

```mint check id=system
--!strict
@server
extends System
className Matchmaker
service Players

reactive var Queued: number = 0
signal RoundStarted(round: number)

func _ready()
    print("matchmaker ready")
end

func Add()
    Queued += 1
    if Queued >= 2 then
        RoundStarted:Fire(1)
    end
end

on Players.PlayerAdded(player: Player)
    Add()
end

on Shutdown()
    print("closing with", Queued, "queued")
end
```

System compile เป็น table เดียวที่ไม่มี constructor:

```luau generated=system
--!strict
local Players = game:GetService("Players"); local __mint_Signal = require(game:GetService("ReplicatedStorage").MintShared.Mint.Signal); local __mint_Maid = require(game:GetService("ReplicatedStorage").MintShared.Mint.Maid); local Matchmaker = {} :: any; Matchmaker.RoundStarted = __mint_Signal.new(); Matchmaker.QueuedChanged = __mint_Signal.new(); Matchmaker.maid = __mint_Maid.new(); 




Matchmaker.Queued = 0


function Matchmaker._ready()
    print("matchmaker ready")
end

function Matchmaker.Add()
    do local __mint_old = Matchmaker.Queued; Matchmaker.Queued += 1; if Matchmaker.Queued ~= __mint_old then if rawget(Matchmaker :: any, "__reactive_Queued") then  else Matchmaker.QueuedChanged:Fire(Matchmaker.Queued, __mint_old) end end end
    if Matchmaker.Queued >= 2 then
        Matchmaker.RoundStarted:Fire(1)
    end
end

function Matchmaker.__mint_handler_2(player: Player)
    Matchmaker.Add()
end

function Matchmaker.__mint_handler_3()
    print("closing with", Matchmaker.Queued, "queued")
end

export type Matchmaker = { Queued: number, RoundStarted: __mint_Signal.Signal<number>, QueuedChanged: __mint_Signal.Signal<number, number>, _ready: () -> (), Add: () -> () }
function Matchmaker.__mint_cleanup() Matchmaker.maid:Destroy() end
function Matchmaker.__mint_phase_Startup() Matchmaker._ready() end
function Matchmaker.__mint_phase_Shutdown() local __mint_ok, __mint_error = pcall(function() Matchmaker.__mint_handler_3() end); Matchmaker.__mint_cleanup(); if not __mint_ok then error(__mint_error, 0) end end
Matchmaker.maid:Connect((Players.PlayerAdded :: any), function(...) Matchmaker.__mint_handler_2(...) end)
return Matchmaker :: Matchmaker
```

ทุก field และ function ของ System เป็น static ไฟล์อื่นเรียก `Matchmaker.Add()` และอ่าน `Matchmaker.Queued` ไม่มี `new` ไม่มี `Destroy` ไม่มี pooling ไม่มี tags และไม่มี subclass ของ System

`_init` ของ System รันตอนที่ module ถูก require ครั้งแรก: มันห้าม yield และห้ามใช้ System อื่น `_ready` รันใน start-up sequence และทำทั้งสองอย่างได้ ถ้า System A ใช้ System B, B จะเริ่มก่อน; cycle ระหว่าง Systems คือ [`MINT0601`](./errors#MINT0601)

## Components {#components}

Component คือส่วนที่ใช้ซ้ำได้ซึ่งถูกคอมไพล์เข้าไปใน classes ที่ใช้มัน

```mint check id=health project=compose
--!strict
extends Component
className Health

requires var hp: number
signal Died()

func TakeDamage(amount: number)
    hp -= amount
    if hp <= 0 then
        Died:Fire()
    end
end
```

```mint check id=enemy project=compose
--!strict
className Enemy
use Health

var hp: number = 30
```

- `extends Component` ทำให้ไฟล์เป็น component มันสร้างไม่ได้
- `use Health` ใน class เพิ่ม fields, methods, signals และ handlers ของ component เข้าไปใน class นั้น `Enemy` ตอนนี้มี `TakeDamage` และ `Died`
- `requires var` และ `requires func` ระบุสิ่งที่ host ต้องมีให้
- component อาจใช้ components อื่นได้ ลึกสองชั้น

ไม่รองรับใน component: static fields และ methods, `@ready` fields, dynamic และ tracked tags, replicated fields ประกาศพวกนั้นบน host

### Owned fields {#owned-fields}

```mint check id=inventory project=owned
--!strict
className Inventory

var Items: { string } = {}

func Add(item: string)
    table.insert(Items, item)
end
```

```mint check id=satchel project=owned
--!strict
className Satchel
has inventory := Inventory.new() delegates Add
```

`has` สร้าง object ที่ owned หนึ่งตัวต่อ host object และทำลายมันพร้อมกับ host `delegates Add` ให้ host มี method `Add` ที่ส่งต่อไปยัง owned object initializer ต้องเป็น `Class.new(...)`

### Interfaces {#interfaces}

```mint check id=damageable project=iface name=Damageable
interface Damageable
func TakeDamage(amount: number)
end
```

```mint check id=wall project=iface
--!strict
className Wall
implements Damageable

var Strength: number = 10

func TakeDamage(amount: number)
    Strength -= amount
end
```

Interface แสดงรายการ methods และ signals โดยไม่มี bodies class ที่ `implements` มันต้องมี members สาธารณะที่ compatible ([`MINT1314`](./errors#MINT1314)) `Damageable.is(value)` ทดสอบว่า class ของ object ใช้ interface นี้หรือไม่

## Enums {#enums}

```mint check id=enum project=data name=CombatState
enum CombatState
    Idle
    Fighting
    Defeated
end
```

Enum คือไฟล์ของตัวเอง members ของมันเป็น strings: `CombatState.Idle` module ที่ generate ออกมายัง export type ที่มีชื่อเดียวกันด้วย

## Structs {#structs}

```mint check id=struct project=data name=DamageRecord
struct DamageRecord
    amount: number = 10
    state: CombatState = CombatState.Fighting
end
```

Struct คือไฟล์ของตัวเอง: table ที่มี fields แบบ typed และ `DamageRecord.new(25)` ซึ่ง trailing arguments ที่มี default สามารถข้ามได้

## match {#match}

```mint check id=match project=data
--!strict
className Fighter

var State: CombatState = CombatState.Idle

func Describe(): string
    match State
    case CombatState.Idle
        return "waiting"
    case CombatState.Fighting
        return "active"
    case CombatState.Defeated
        return "done"
    end
    return "unknown"
end
```

`match` จับคู่ค่าเดียวกับ enum arms เขียนเป็น `case Enum.Member` (หรือหลายตัวคั่นด้วย commas) และคอมไพเลอร์ตรวจชื่อที่อยู่ใน scope match ทับ enum ต้องกล่าวถึงทุก member หรือมี `else` branch

## Type tests {#type-tests}

```mint check id=is-a project=istest
--!strict
className Barrel

var Fuel: number = 5
```

```mint check id=is-b project=istest
--!strict
className Inspector

func FuelOf(thing: any): number
    if thing is Barrel then
        return thing.Fuel
    end
    return 0
end
```

`value is Class` คือ `Class.is(value)` ใน `if` หรือ `elseif` ที่ condition เป็น `x is Class` โดยที่ `x` เป็น local หรือ parameter, `x` มี type `Class` ข้างใน branch นั้น ถ้า branch assign ให้ `x` จะไม่มี narrowing และ Mint warns ([`MINT0331`](./errors#MINT0331))

`Class.cast(value)` คืนค่าหรือ `nil`

## Built-in modules {#built-in-modules}

`Timer`, `Spring` และ `TweenHelper` ถูก import เมื่อไฟล์กล่าวถึงพวกมัน; เช่นเดียวกับ `Mint` modules ของ enabled plugins (`Input`, `ComponentService`, `Net`) ก็เช่นกัน

```mint check id=timer
--!strict
className Bomb

func _init()
    local handle = Timer.after(3, function()
        print("boom")
    end)
    maid:Add(function()
        handle:Cancel()
    end)
end
```

ดู [runtime API](./runtime/) สำหรับแต่ละ module

## Plugins {#plugins}

annotations ต่อไปนี้ต้องมี plugin เปิดอยู่ใน `mint.config` ด้วย `plugins = replication, component, input`

### Remotes {#remotes}

ต้องการ `replication` `@remote` บน `static func` ของ class ที่มี explicit side ทำให้มันถูกเรียกได้จากอีกฝั่ง

```mint check id=shop plugins=replication
--!strict
@server
className Shop

static var Revenue: number = 0

@remote(itemId = { maxLen = 32 })
static func Buy(player: Player, itemId: string)
    Revenue += 1
    print(player.Name, "bought", itemId)
end

@remote(timeout = 5, itemId = { maxLen = 32 })
static func PriceOf(player: Player, itemId: string): number
    return #itemId
end
```

- ใน class `@server` remote ถูกเรียกโดย clients parameter แรกของมันคือ `player: Player` ซึ่ง runtime เป็นคนเติมให้; client เขียน `Shop.Buy("sword")`
- remote ที่มี return type คือ request: ผู้เรียกจะรอคำตอบ ไม่นานเกิน `timeout` วินาที และได้ `nil` เมื่อ timeout, ถูกปฏิเสธ call หรือเกิด error
- ใน class `@client` remote ถูกเรียกโดย server: `@remote` ไปยังผู้เล่นคนเดียว (server ส่ง player ก่อน), `@remote(to = all)` ไปยังทุกคน, `@remote(to = except)` ไปยังทุกคนยกเว้นหนึ่งคน
- Parameters อาจเป็น numbers, strings, booleans, `Vector2`, `Vector3`, `CFrame`, `Color3`, shared enums และ structs และ optionals และ arrays ของสิ่งเหล่านี้ ([`MINT1004`](./errors#MINT1004))
- Bounds เขียนบน annotation: `{ maxLen = 32 }` สำหรับ string, `{ min = 1, max = 99 }` สำหรับ number, `{ maxCount = 16 }` สำหรับ array ถ้าไม่มี ค่า default ของ `mint.config` จะถูกใช้และ [`MINT1101`](./errors#MINT1101) บอกแบบนั้น
- `reliable = false` ใช้ `UnreliableRemoteEvent`

runtime validate types และ bounds และ rate-limit ผู้เล่นแต่ละคนก่อนที่ function ของคุณจะรัน นั่นคือทั้งหมดที่มันตรวจ ดู [Replication and security](../concepts/security)

### Replicated fields {#replicated-fields}

ต้องการ `replication` `@replicated` บน field ของ class `@server` ส่งค่าของมันไปยังทุก client

```mint check id=replicated plugins=replication
--!strict
@server
@replicated
className Beacon

@replicated var Charge: number = 0
@replicated var Log: { string } = {}

func Add(amount: number)
    Charge += amount
end

func Note(text: string)
    table.insert(Log, text)
    replicate(Log)
end
```

class ที่ generate ออกมา พร้อม mark ทุกจุดที่เขียน `table.insert` บน replicated field ถูก mark โดยคอมไพเลอร์; `replicate(Log)` หลังมันเพิ่ม second explicit mark:

```luau generated=replicated
--!strict
local __mint_Object = require(game:GetService("ReplicatedStorage").MintShared.Mint.Object); local __mint_Rep = require(game:GetService("ReplicatedStorage").MintShared.Mint.Replication); local Beacon = {} :: any; Beacon.__index = Beacon; Beacon.__mint = true; Beacon.Destroy = __mint_Object.Destroy; Beacon.HasTag = __mint_Object.HasTag; Beacon.__repId = 1297614393; Beacon.__repName = "Beacon"; __mint_Rep.describe(1297614393, "Beacon", { "Charge", "Log" }, 20); local __rmark = __mint_Rep.mark(Beacon); Beacon.__rregister = __mint_Rep.register; Beacon.__runregister = __mint_Rep.unregister;




local function __def_Log() return {} end

function Beacon.Add(self: BeaconInternal, amount: number)
    do local __rold1 = self.Charge; self.Charge += amount; if self.Charge ~= __rold1 then __rmark(self, 0) end end
end

function Beacon.Note(self: BeaconInternal, text: string)
    do __rmark(self, 1) end; table.insert(self.Log, text)
    do __rmark(self, 1) end
end

function Beacon.Destroy(self: any)
    if rawget(self, "__destroyed") then return end
    if rawget(self, "__mintReplicated") then Beacon.__runregister(self) end
    __mint_Object.Destroy(self)
end
-- [mint] generated
export type Beacon = { Charge: number, Log: { string }, Destroy: (self: Beacon) -> (), HasTag: (self: Beacon, tag: string) -> boolean, Add: (self: Beacon, amount: number) -> (), Note: (self: Beacon, text: string) -> () }
type BeaconInternal = Beacon & {  }
function Beacon.new(): Beacon
    local self = (setmetatable({ Charge = 0, Log = __def_Log() } :: any, Beacon) :: any) :: BeaconInternal
    Beacon.__rregister(self)
    return self
end
function Beacon.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Beacon or (type(mt) == "table" and mt.__parent == Beacon)
end
function Beacon.cast(obj: any): Beacon?
    if Beacon.is(obj) then return obj :: Beacon end
    return nil
end
type BeaconClass = { new: () -> Beacon, is: (obj: any) -> boolean, cast: (obj: any) -> Beacon?, Destroy: (self: Beacon) -> (), HasTag: (self: Beacon, tag: string) -> boolean, Add: (self: Beacon, amount: number) -> (), Note: (self: Beacon, text: string) -> () }
return Beacon :: BeaconClass
```

Assignments ที่คอมไพเลอร์มองเห็นถูกส่งให้อัตโนมัติ และเฉพาะเมื่อค่าเปลี่ยน `replicate(field)` mark field อย่าง explicit; มันสำหรับกรณีที่คอมไพเลอร์มองไม่เห็น เช่น การเปลี่ยนผ่าน alias ของ table บน client, `Beacon` คือ facade: `Beacon.getAll()`, `Beacon.onEach(fn)`, `Beacon.Added`, `Beacon.Removed` และบนแต่ละ replica มี fields แบบ read-only และ signal `<Field>Changed` หนึ่งตัวต่อ field

System `@server` มี `@replicated` fields ได้เช่นกัน; clients อ่าน `ScoreSystem.score` โดยตรงหลัง `ScoreSystem.onReady(...)`

ดู [Replicated fields](../guide/replicated-fields) และ [The replication model](../concepts/replication)

### Client views {#client-views}

ต้องการ `replication` `@bind(Class)` บน client class สร้าง object ของมันหนึ่งตัวต่อทุก replica ของ `Class`

```mint check id=beacon-view project=view plugins=replication
--!strict
@client
@bind(Lamp)
className LampView

func _init()
    print("a lamp appeared", target.Id)
end

on target.LitChanged(new: boolean, old: boolean)
    print("lit:", new)
end
```

```mint check id=lamp project=view plugins=replication
--!strict
@server
@replicated
className Lamp

@replicated var Lit: boolean = false
```

`target` คือ replica view ถูกทำลายเมื่อ replica ถูกถอดออก ดู [Client views](../guide/views)

### Tagged instances {#tagged-instances}

ต้องการ `component` `@component("Tag")` สร้าง object สำหรับทุก Roblox instance ที่มี CollectionService tag และทำลายมันเมื่อ tag หรือ instance หายไป

```mint check id=tagged plugins=component
--!strict
@client
@component("Spinner")
className Spinner

var Part: Instance = nil :: any

func _init(instance: Instance)
    Part = instance
end
```

นี่ไม่ใช่สิ่งเดียวกับ `extends Component` ข้างบน ซึ่งเป็น compile-time part ของ class

### Input {#input}

ต้องการ `input`; เฉพาะฝั่ง client

```mint check id=input plugins=input
--!strict
@client
className Controls

func _init()
    Input.bind("Jump", { Enum.KeyCode.Space })
end

on Input.Jump(pressed: boolean)
    print("jump", pressed)
end
```

## Comments that Mint reads {#comments-that-mint-reads}

| Comment | ความหมาย |
|---|---|
| `--!strict`, `--!nonstrict`, `--!nocheck` | บน line 1: ส่งต่อไปยังไฟล์ที่ generate สำหรับ luau-lsp |
| `-- mint:allow(name, "reason")` | ปิด lint หนึ่งตัวสำหรับบรรทัดที่มันอยู่หรือ function ที่ตามมา ต้องมี reason ดู [Lints](./lints) |

## What Mint does not have {#what-mint-does-not-have}

ไม่มี type checker ของตัวเอง ไม่มี generics นอกเหนือจากของ Luau ไม่มี multiple inheritance ไม่มี operator overloading declarations ไม่มี macros ไม่มี `async`/`await` ไม่มี import statements ดู [Limits and non-goals](../project/limits)
