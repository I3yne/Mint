---
translationOf: reference/plugins-built-in.md
sourceHash: 1ff303e6eb10598d
reviewed: false
---

# built-in plugins

compiler มี plugins สามตัวคอมไพล์รวมอยู่ข้างใน (`builtin` ใน `crates/mint-core/src/plugins/mod.rs`) descriptors ของพวกมันถูก declare ในฟังก์ชันนั้นและไม่มี descriptor file ที่ compiler อ่าน: `plugins/input/plugin.config` และ `plugins/component/plugin.config` ใน repository เป็นสำเนาอ้างอิง (replication ไม่มี) และไม่มีอะไรใน toolchain ที่ parse มัน module bodies ของพวกมันถูกฝังจาก `plugins/` และ `runtime/Net.luau` ด้วย `include_str!` ดังนั้นไฟล์เหล่านั้นจึงเหมือนกันแบบ byte-for-byte กับสิ่งที่รัน แต่ละตัวถูกแสดงด้านล่างพร้อม descriptor ของมัน compiler behavior ที่เกินกว่า descriptor นั้น (ส่วนที่ plugin ของคุณเองเข้าถึงไม่ได้) และ module API สำหรับสิ่งที่ plugin ของคุณเองทำได้และทำไม่ได้ ดู [How plugins work](../concepts/plugins) และ [ข้อมูลอ้างอิง plugin.config](./plugin-config)

## `input` {#input}

Descriptor (ฝังอยู่ใน compiler เป็น `builtin("input")`; `plugins/input/plugin.config` ใน repository เป็นสำเนาอ้างอิงของมัน — ไม่มีอะไรอ่านมัน):

```ini plugin-parse name=input from=plugins/input
name = input
provides = Input:client:Input.luau
```

**Compiler behavior ที่เกินกว่า descriptor** client module `Input` ถูกจดจำด้วยชื่อใน codegen: debug builds emit `Input.setTrace(true)` จากทุก class ที่ import มัน (การเรียกที่ idempotent วางไว้ทันทีหลัง marker `-- [mint:debug]`); release builds ไม่เคยทำ (`crates/mint-core/src/codegen.rs`) ไม่มีอย่างอื่น: ไม่มี annotations ไม่มี hooks ไม่มี fields ไม่มี validation `Input` เป็น built-in ตัวเดียวที่ไม่มี annotations

ต้องมี `plugins = input` และ class ฝั่ง client; module นี้ใช้ `ContextActionService`

**Module API** (`Input.luau`):

| Signature | ความหมาย |
|---|---|
| `Input.bind(name: string, inputs: { any }, touchButton: boolean?): Signal` | bind action กับปุ่ม/ปุ่ม gamepad; เมื่อเป็น `true` แสดงปุ่ม touch บนอุปกรณ์ touch การ re-bind จะยิง release หนึ่งครั้งของ binding เก่าก่อน เพื่อให้การกดและการปล่อยอยู่คู่กันเสมอ |
| `Input.rebind(name, inputs, touchButton?): Signal` | แทนที่ inputs ของ action (มี semantics ของ release เหมือนกัน) |
| `Input.unbind(name)` | ลบ action; ยิง release หนึ่งครั้งถ้ามันถูกกดค้างอยู่ |
| `Input.getBindings(name): { any }` | สำเนาของ inputs ปัจจุบัน |
| `Input.touchButton(name): any?` | ปุ่ม touch ของ `ContextActionService` ถ้ามี |
| `Input.keyLabel(key: any): string` | `UserInputService:GetStringForKeyCode` |
| `Input.clear()` | unbind ทุก action โดยยิง releases ที่ค้างอยู่ |
| `Input.<Action>` | signal ต่อหนึ่ง action: `Input.Jump:Connect(function(pressed: boolean) … end)` — `on Input.Jump(pressed)` ใน `.mint` คือสิ่งนี้ |
| `Input.setTrace(enabled: boolean)` | debug tracing ของ event bind/release (ดูด้านบน) |

Actions ยิง `true` หนึ่งครั้งต่อการกด และยิง `false` หนึ่งครั้งพอดีเมื่อการกดนั้นจบลง; `Cancel` เดี่ยว ๆ โดยไม่มีการกดไม่ยิงอะไร การ bind action ที่ถูกกดค้างอยู่จะ release มันก่อน ดู [Input](../guide/input)

## `component` {#component}

Descriptor (ฝังอยู่ใน compiler เป็น `builtin("component")`; `plugins/component/plugin.config` ใน repository เป็นสำเนาอ้างอิงของมัน — ไม่มีอะไรอ่านมัน):

```ini plugin-parse name=component from=plugins/component
name = component
annotations = component:class
provides = ComponentService:shared:ComponentService.luau
hook.epilogue = register.luau.template
```

และ epilogue (`plugins/component/register.luau.template`):

```text file=plugins/component/register.luau.template
{% if class.annotationArgs.component %}ComponentService.register({{ class.name }}, {{ class.annotationArgs.component }}, "{{ class.name }}")
{% endif %}
```

**Compiler behavior ที่เกินกว่า descriptor**

- `@component` ต้องการ literal, non-empty string tag — อย่างอื่นคือ `error[MINT0120]: @component requires a non-empty literal tag` (`plugins/mod.rs`, `apply_fields`)
- class ที่มี `@component` ต้อง define หรือ inherit public `_init` ที่มี parameter เดียวแบบ `Instance` — มิฉะนั้น `error[MINT0120]: @component requires _init(instance: Instance)`
- ชื่อ annotation `component` ก็เหมือนกับชื่อ built-in annotation อื่น, ถูกจองไว้สำหรับ built-ins; ไม่มี user plugin ใดจองได้

ที่เหลือคือ module: `ComponentService` เป็น Luau ธรรมดา มันเก็บ binding ต่อ class/tag, เชื่อม `GetInstanceAddedSignal`/`GetInstanceRemovedSignal` และสร้าง instance ของ class ให้กับทุก instance ที่ถูก tag (เรียก `Class.new(instance)`) ทำลายมันเมื่อ tag หรือ instance หายไป `register` ถูกเรียกจาก epilogue ตอน require module และ ถ้าเกมยังไม่เริ่ม จะเลื่อนการติดตั้งไปไว้ในช่วง startup (`Mint.registerPhase`)

**Module API** (`ComponentService.luau`):

| Signature | ความหมาย |
|---|---|
| `ComponentService.register(class, tag: string, name: string)` | ถูกเรียกโดย epilogue; binding หนึ่งต่อ `class`/`tag`; tag ต้องเป็น non-empty string |
| `ComponentService.get(class, instance): any?` | object ที่ยังมีชีวิตสำหรับ `instance` ใต้ `class` หรือ nil |
| `ComponentService.stop()` | ถอดและทำลายทุก tracked object และ disconnect; ใช้โดย tests |

ดู [Components and composition](../guide/components)

## `replication` {#replication}

Descriptor (ฝังอยู่ใน compiler เป็น `builtin("replication")`; ไม่มี descriptor file ที่ใดเลย) ไม่เหมือน `input` และ `component` declaration นี้ไม่สามารถทำซ้ำเป็น plugin ของคุณเองได้: `bind`, `remote` และ `replicated` เป็นชื่อ annotation ที่ถูกจองไว้และถูกปฏิเสธใน project descriptor ด้วย `MINT0001: invalid or reserved annotation` — นั่นคือจุดของการจอง block นี้คัดลอกมาตรงตัวจาก `crates/mint-core/src/plugins/mod.rs` ไม่ได้คอมไพล์:

```ini
name = replication
annotations = bind:class, remote:func, replicated:field
provides = Net:shared:Net.luau
```

**Compiler behavior ที่เกินกว่า descriptor** ทุกอย่างเกี่ยวกับ `@remote`, `@replicated` และ `@bind` เป็นโค้ดของ compiler ไม่ใช่ templates; ไม่มีอะไรในนั้นแสดงเป็น plugin ของคุณเองได้:

- `@bind(TargetClass)` — `bind` เป็น class-header annotation; compiler inject **synthetic `target` field** ที่มี type ตามที่กำหนดเข้าไปใน class (identifier-checked; ถ้าชนกับของที่มีอยู่คือ `error[MINT1501]`), เขียน reads/writes ของ bound members ใหม่ให้เป็น remote traffic และลงทะเบียน handle กับ `Binding.luau` ตอน require (epilogue-style แต่ emit โดย compiler)
- `@remote func` — รวบรวม remote signatures เข้าไปใน IR (`build/remote_ir.rs`), declare/ลงทะเบียน instances `RemoteEvent`/`RemoteFunction`/`UnreliableRemoteEvent` ใต้โฟลเดอร์ที่ตั้งค่าไว้ (`remoteFolder`, ค่าเริ่มต้น `MintRemotes`), emit argument validation, per-player rate limiting (`remoteRate`/`remoteWindow`), timeout handling และ facades ฝั่ง client/server argument lists ของ annotations ต้องเป็น Luau expressions ที่ valid; `remoteBackend = remoteevent | buffer` มีอยู่โดยที่ `buffer` ยังไม่ implement
- `@replicated` — field replication: snapshot ที่ `replicationRate` Hz ต่อ class (override ด้วย `@replicated(rate = n)` บน class header), batched (`replicationMaxBatchValues`), chunked (`replicationSnapshotChunk`), พร้อม join snapshot, desync audit ใน debug builds (`replicationAudit`) และ traffic report แบบเลือกได้ (`replicationReport`) build stages `replication_ir_collect`/`replication_ir_commit` เขียน manifest
- ชื่อที่จองไว้: `bind`, `remote`, `replicated` (บวกกับชื่อที่จองไว้อื่น ๆ ที่แสดงใน [ข้อมูลอ้างอิง plugin.config](./plugin-config#annotations)) ใช้โดย user plugins ไม่ได้

**Module API** (`runtime/Net.luau`; ชื่อฝั่งผู้ใช้สำหรับ remotes คือ facades ที่ generate ออกมา แต่ module นี้ require ทางอ้อมได้ในชื่อ `Net`):

| Signature | ความหมาย |
|---|---|
| `Net.declare(spec)` | server: ทำให้ remote instance มีอยู่ (ใช้สำหรับ server→client remotes; โดยปกติ emit โดย compiler) |
| `Net.handle(spec, fn, expected?)` | server/client: ลงทะเบียน handler สำหรับ remote ที่ declare ไว้ที่อื่น |
| `Net.fireServer(spec, ...)` | client→server event |
| `Net.invokeServer(spec, ...): any` | client→server call; คืน reply หรือ `nil` เมื่อ timeout/validation failure/handler error (ไม่แยกแยะ; ดู timeout comment ใน `Net.luau`) |
| `Net.fireClient(spec, player, ...)` | server→client ไปยังผู้เล่นคนเดียว (dropped ถ้า remote ยังไม่มี) |
| `Net.fireAllClients(spec, ...)` / `Net.fireAllExcept(spec, except, ...)` | server→client fan-out |
| `Net.setDebug(value)` / `Net.isDebug()` | debug mode ที่ validate-on-fire; warnings `MINT2113` (signal `Net.Violation`) |
| `Net.setFolderName(name)` | เปลี่ยน remotes folder (ค่าเริ่มต้น `MintRemotes`); server-owned |
| `Net.dump(): string` / `Net.stats(): { [string]: Stats }` / `Net.reset()` | report แบบอ่านรู้เรื่อง / counters แบบ machine-readable / teardown สำหรับ tests |
| `Net.Violation:Connect(fn(player, remote, reason))` | signal เล็ก ๆ ที่ยิงเมื่อ call ถูกปฏิเสธ |

ดู [Remotes](../guide/remotes), [Replicated fields](../guide/replicated-fields), [Client views](../guide/views) และ [replication model](../concepts/replication) `Net` ไม่ใช่ API ที่ให้คุณเรียกด้วยมือในโค้ดปกติ — facades ที่ compiler generate คือ interface

## Debug builds และ `setTrace(true)` {#debug-builds-and-settrace-true}

built-ins สองตัวถูกปรับ debug switch ให้อัตโนมัติโดย compiler: ทุก debug-build class ที่ import `Timer` หรือ `Input` จะมี `Timer.setTrace(true)` / `Input.setTrace(true)` emit ทันทีหลัง marker `-- [mint:debug]` ของมัน การเรียกเหล่านี้ idempotent และ release builds ไม่เคยมี (`crates/mint-core/src/codegen.rs`) นี่คือความรู้เกี่ยวกับ codegen ไม่ใช่ mechanism ของ plugin
