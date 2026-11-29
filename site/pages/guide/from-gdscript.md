# Coming from GDScript

Mint's shape will look familiar: a file is a class, the header says what it extends, fields are `var`, and you can name a member without `self`. This page maps what you know to what Mint has, and says where the likeness ends.

## Side by side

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

## The map

| GDScript | Mint |
|---|---|
| `class_name Coin` | `className Coin` |
| `extends Node` | `extends Parent`, for Mint classes only |
| `var x: int = 1` | `var X: number = 1` |
| `var x := 1` | `var X := 1` |
| `static var`, `static func` | the same words |
| `@onready var` | `@ready var` |
| `@export var` | no counterpart; see below |
| `signal s(a)` and `s.emit(a)` | `signal S(a: T)` and `S:Fire(a)` |
| `s.connect(f)` | `on S(...)` in the class, or `S:Connect(f)` |
| `_init()`, `_ready()` | the same names |
| `_process(delta)` | `on Heartbeat(dt)` or `on RenderStepped(dt)` |
| `_physics_process(delta)` | `on PreSimulation(dt)` or `on PostSimulation(dt)` |
| `queue_free()` | `self:Destroy()` |
| `super.method()` | `super.Method()` |
| an autoload singleton | `extends System` |
| groups: `add_to_group`, `get_nodes_in_group` | `tags`, `AddTag`, `Mint.getTagged` |
| `enum`, `match` | `enum` and `match`, in a smaller form |
| `x is T`, `x as T` | `x is T`, `T.cast(x)` |
| `preload("res://...")` | nothing; classes are found by name |
| `await` | no keyword; Luau functions yield by themselves |
| `Tween`, `Timer` nodes | `TweenHelper`, `Timer` |
| `@rpc` | `@remote` |
| `MultiplayerSynchronizer` | `@replicated` |

## Where the likeness ends

- **There is no scene tree.** A Mint object is a Luau table. It has no parent, no children and no place in the world. The things in the world are Roblox Instances, which you create and hold in fields. To attach a Mint object to an Instance, see [`@component`](./components#objects-for-tagged-instances).
- **No `$Path` and no `@export`.** There is no editor that sets fields of Mint objects. Find Instances with the Roblox API (`WaitForChild`, attributes, tags).
- **Blocks end with `end`.** Indentation means nothing to the compiler.
- **Types are Luau types**, and Mint itself checks none of them; luau-lsp does. `number` covers `int` and `float`.
- **Two machines.** Every Roblox game is a server and clients. A class says where it lives with `@server` or `@client`; shared code runs on both, separately. See [Compilation model](../concepts/compilation).
- **The server is authoritative, always.** There is no peer that owns a node. Clients ask with a remote, and the server decides.
- **Nothing is freed for you.** An object lives until you call `Destroy`, and a destroyed object can still be referenced by mistake.
- **`_ready` is not "children are ready".** It is "the object is constructed, and now it may yield".
- **`match` is small:** enums, booleans, `nil` and literals. No patterns, no bindings.

## Verified

The Mint block above is compiled by the gate. The GDScript block is written by hand for comparison and is checked by nothing; this project has no GDScript tooling.
