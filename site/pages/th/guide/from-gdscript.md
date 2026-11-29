---
translationOf: guide/from-gdscript.md
sourceHash: 05eb987eae9930ae
reviewed: false
---

# สำหรับคนที่มาจาก GDScript

รูปร่างของ Mint จะดูคุ้นตา: ไฟล์คือ class ส่วนหัวบอกว่ามันสืบทอดจากอะไร field ใช้ `var` และคุณเรียกชื่อสมาชิกได้โดยไม่ต้องมี `self` หน้านี้จับคู่สิ่งที่คุณรู้กับสิ่งที่ Mint มี และบอกว่าความคล้ายสิ้นสุดตรงไหน

## เทียบกัน {#side-by-side}

GDScript:

```gdscript
class_name Coin
extends Node

signal collected(value: int)

var value: int = 1
@onready var sprite = $Sprite

func _ready() -> void:
    print("coin ready")

func _process(delta: float) -> void:
    rotation += delta

func collect() -> void:
    collected.emit(value)
    queue_free()
```

Mint:

```mint check id=coin
--!strict
className Coin
service Workspace

signal Collected(value: number)

var Value: number = 1
var Rotation: number = 0
@ready var Sprite: Instance = Workspace:WaitForChild("Sprite")

func _ready()
    print("coin ready")
end

on Heartbeat(dt: number)
    Rotation += dt
end

func Collect()
    Collected:Fire(Value)
    self:Destroy()
end
```

## ตารางจับคู่ {#the-map}

| GDScript | Mint |
|---|---|
| `class_name Coin` | `className Coin` |
| `extends Node` | `extends Parent` สำหรับ class ของ Mint เท่านั้น |
| `var x: int = 1` | `var X: number = 1` |
| `var x := 1` | `var X := 1` |
| `static var`, `static func` | คำเดียวกัน |
| `@onready var` | `@ready var` |
| `@export var` | ไม่มีสิ่งที่เทียบเท่า ดูด้านล่าง |
| `signal s(a)` และ `s.emit(a)` | `signal S(a: T)` และ `S:Fire(a)` |
| `s.connect(f)` | `on S(...)` ใน class หรือ `S:Connect(f)` |
| `_init()`, `_ready()` | ชื่อเดียวกัน |
| `_process(delta)` | `on Heartbeat(dt)` หรือ `on RenderStepped(dt)` |
| `_physics_process(delta)` | `on PreSimulation(dt)` หรือ `on PostSimulation(dt)` |
| `queue_free()` | `self:Destroy()` |
| `super.method()` | `super.Method()` |
| singleton แบบ autoload | `extends System` |
| group: `add_to_group`, `get_nodes_in_group` | `tags`, `AddTag`, `Mint.getTagged` |
| `enum`, `match` | `enum` และ `match` ในรูปแบบที่เล็กกว่า |
| `x is T`, `x as T` | `x is T`, `T.cast(x)` |
| `preload("res://...")` | ไม่ต้องเขียนอะไร class ถูกหาจากชื่อ |
| `await` | ไม่มีคำสงวน ฟังก์ชันของ Luau yield ได้เอง |
| node `Tween`, `Timer` | `TweenHelper`, `Timer` |
| `@rpc` | `@remote` |
| `MultiplayerSynchronizer` | `@replicated` |

## ความคล้ายสิ้นสุดตรงไหน {#where-the-likeness-ends}

- **ไม่มี scene tree** อ็อบเจกต์ของ Mint เป็นตารางของ Luau ไม่มีแม่ ไม่มีลูก และไม่มีตำแหน่งในโลก สิ่งที่อยู่ในโลกคือ Instance ของ Roblox ซึ่งคุณสร้างและเก็บไว้ใน field ถ้าต้องการแนบอ็อบเจกต์ของ Mint กับ Instance ดู [`@component`](./components#objects-for-tagged-instances)
- **ไม่มี `$Path` และไม่มี `@export`** ไม่มี editor ที่ตั้งค่า field ของอ็อบเจกต์ของ Mint ให้หา Instance ด้วย API ของ Roblox (`WaitForChild`, attribute, tag)
- **บล็อกจบด้วย `end`** การย่อหน้าไม่มีความหมายต่อคอมไพเลอร์
- **type เป็น type ของ Luau** และ Mint เองไม่ตรวจ type ใดเลย luau-lsp เป็นผู้ตรวจ `number` ครอบคลุมทั้ง `int` และ `float`
- **สองเครื่อง** เกม Roblox ทุกเกมคือ server กับ client หลายเครื่อง class บอกว่าตัวเองอยู่ที่ไหนด้วย `@server` หรือ `@client` โค้ดแบบ shared ทำงานบนทั้งสองฝั่ง แยกจากกัน ดู[Mint คอมไพล์อย่างไร](../concepts/compilation)
- **server เป็นผู้มีอำนาจตัดสินเสมอ** ไม่มี peer ที่เป็นเจ้าของ node client ขอด้วย remote แล้ว server เป็นผู้ตัดสิน
- **ไม่มีอะไรถูกคืนหน่วยความจำให้เอง** อ็อบเจกต์มีชีวิตอยู่จนกว่าคุณจะเรียก `Destroy` และอ็อบเจกต์ที่ถูกทำลายแล้วยังอาจถูกอ้างถึงโดยไม่ตั้งใจได้
- **`_ready` ไม่ได้แปลว่า "ลูกทั้งหมดพร้อมแล้ว"** มันแปลว่า "อ็อบเจกต์ถูกสร้างแล้ว และตอนนี้ yield ได้"
- **`match` มีขนาดเล็ก:** enum, boolean, `nil` และค่า literal ไม่มี pattern ไม่มีการผูกตัวแปร

## ตรวจสอบแล้ว {#verified}

บล็อก Mint ด้านบนถูกคอมไพล์โดยชุดตรวจ ส่วนบล็อก GDScript เขียนด้วยมือเพื่อเปรียบเทียบ และไม่มีอะไรตรวจ โปรเจกต์นี้ไม่มีเครื่องมือของ GDScript
