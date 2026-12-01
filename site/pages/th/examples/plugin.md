---
translationOf: examples/plugin.md
sourceHash: befd2317c2fb22d0
reviewed: false
---

# plugin

plugin ที่เล็กที่สุดที่ทำสิ่งจริง: plugin `audit` ที่นับว่า class ที่ถูก annotate ด้วย `@audit` แต่ละตัวถูกสร้างและถูกทำลายกี่ครั้ง แล้วบันทึกลงใน module `Audit` ที่แชร์กัน ไม่มีอะไรในนี้ที่อยู่นอก repository — plugin อยู่ที่ `examples/plugin/plugins/audit/` และชุดตรวจ build และรันตัวอย่างนี้

```text
examples/plugin/
  plugins/audit/
    plugin.config                 name, annotation, hooks, provides
    Audit.luau                    the runtime module (Luau)
    audit-init.luau.template      renders in __plugin_init
    audit-destroy.luau.template   renders in __plugin_destroy
  src/
    Enemy.mint                    @audit("combat")
    Villager.mint                 no annotation: nothing recorded
  run.luau                        lune smoke test
```

## descriptor ของ plugin {#the-descriptor}

```ini plugin-parse name=audit from=examples/plugin/plugins/audit
-- An example Mint plugin. `mint.config` lists it as `plugins = audit`;
-- Mint finds it at plugins/audit/plugin.config.
name = audit
-- One class annotation. The argument is stored as the raw source text of
-- the parentheses and never evaluated; the init/destroy templates below
-- splice it back into the generated code.
annotations = audit:class
-- Two instance hooks and one runtime module. The hooks run for every
-- class in a project that enables the plugin; the `{% if %}` inside each
-- template keeps them quiet for classes that are not annotated.
hook.init = audit-init.luau.template
hook.destroy = audit-destroy.luau.template
provides = Audit:shared:Audit.luau
```

- `provides = Audit:shared:Audit.luau` นำส่ง `Audit.luau` ไปยัง `out/shared/Mint/Audit.luau` (และด้วยเหตุนั้นก็คือ `ReplicatedStorage.SharedContent.Mint.Audit` ใน Rojo tree) ในครั้งแรกที่ class ที่คอมไพล์แล้วอ้างชื่อ bare name `Audit` ก่อนหน้านั้นมันไม่ถูกคัดลอกและไม่ถูกแยกวิเคราะห์ — แต่ไฟล์ต้องมีอยู่จริง: ไฟล์ที่ประกาศไว้ทุกไฟล์ถูกตรวจว่ามีอยู่ตอนโหลด plugin
- `hook.init` และ `hook.destroy` ทำงานกับ class **ทุกตัว** ในโปรเจกต์ ตัวป้องกัน `{% if class.annotationArgs.audit %}` ภายใน template คือสิ่งที่ทำให้มันไม่ทำอะไรเลยกับ class ที่ไม่ได้ถูก annotate

## runtime module {#the-runtime-module}

```luau file=examples/plugin/plugins/audit/Audit.luau
--!strict
-- The runtime half of the `audit` plugin: a plain Luau module, copied
-- verbatim to out/shared/Mint/Audit.luau when a class references it
-- (it is emitted only then). The marker below is replaced, at build time,
-- with a require of the TableUtil runtime module that ships with Mint.
-- It is one of the eleven modules a provides-file may ask for with a
-- __MINT_REQUIRE_<Name>__ marker.
local TableUtil = __MINT_REQUIRE_TableUtil__

export type AuditEntry = { category: string, event: string, className: string }

local Audit = {}

local log: { AuditEntry } = {}

function Audit.record(category: string, event: string, className: string)
	table.insert(log, { category = category, event = event, className = className })
end

function Audit.entries(): { AuditEntry }
	return TableUtil.deepClone(log)
end

function Audit.count(): number
	return #log
end

function Audit.clear()
	table.clear(log)
end

return Audit
```

ไฟล์ `provides` อ้างถึง runtime module ของ Mint ได้ด้วย marker `__MINT_REQUIRE_<Name>__` (สิบเอ็ดชื่ออยู่ใน[ข้อมูลอ้างอิง plugin.config](../reference/plugin-config#the-eleven-runtime-module-names)); คอมไพเลอร์แทนที่ marker ด้วย `require(...)` แบบ Rojo-relative ตอน emit ทุกอย่างที่เหลือในไฟล์ถูกคัดลอกแบบ verbatim: Mint ไม่แยกวิเคราะห์ ไม่ตรวจ type และไม่ประเมินค่า provided module

## hook {#the-hooks}

```text file=examples/plugin/plugins/audit/audit-init.luau.template
{% if class.annotationArgs.audit %}Audit.record({{ class.annotationArgs.audit }}, "init", "{{ class.name }}"){% endif %}
```

```text file=examples/plugin/plugins/audit/audit-destroy.luau.template
{% if class.annotationArgs.audit %}Audit.record({{ class.annotationArgs.audit }}, "destroy", "{{ class.name }}"){% endif %}
```

path `class.annotationArgs.audit` splice argument ของ annotation ตรงตามที่เขียนไว้ทุกประการ (`"combat"` — รวมเครื่องหมายคำพูดด้วย มันคือข้อความต้นฉบับดิบ) path `class.name` คือชื่อของ class นั้นเอง root ของ template คือ schema JSON ของ class [ข้อมูลอ้างอิง plugin.config](../reference/plugin-config#templates) ระบุ path ที่ใช้ได้

## class ที่ถูก annotate {#the-annotated-class}

```mint file=examples/plugin/src/Enemy.mint
--!strict
@audit("combat")
className Enemy
var Health: number = 100
func _init()
end
func TakeDamage(amount: number): number
	Health -= amount
	return Health
end
```

```mint file=examples/plugin/src/Villager.mint
--!strict
className Villager
func _init()
end
func Greet(): string
	return "Hello"
end
```

`Villager` ไม่ได้เปิดใช้ hook ใดๆ: plugin ถูกเปิดใช้งาน แต่ตัวป้องกันใน template ตัดมันออกไป และโค้ดที่สร้างขึ้นของมันไม่มี `Audit.record`

## สิ่งที่การ build เขียนออกมา {#what-the-build-writes}

หัวของโมดูล class import module ของ plugin ด้วย bare name และ hook จะไปอยู่ใน `__plugin_init` / `__plugin_destroy`:

```luau generated-file=examples/plugin:shared/Enemy.luau lines=12-24
function Enemy.__plugin_init(self: any)
    do
Audit.record("combat", "init", "Enemy")

    end
end

function Enemy.__plugin_destroy(self: any)
    do
Audit.record("combat", "destroy", "Enemy")

    end
end
```

```luau generated-file=examples/plugin:shared/Mint/Audit.luau lines=1-9
--!strict
-- The runtime half of the `audit` plugin: a plain Luau module, copied
-- verbatim to out/shared/Mint/Audit.luau when a class references it
-- (it is emitted only then). The marker below is replaced, at build time,
-- with a require of the TableUtil runtime module that ships with Mint.
-- It is one of the eleven modules a provides-file may ask for with a
-- __MINT_REQUIRE_<Name>__ marker.
local TableUtil = require(script.Parent.TableUtil)

```

## ลองรัน {#try-it}

จาก root ของ repository:

```sh
mint build examples/plugin
mint check examples/plugin
mint build examples/plugin --target lune && (cd examples/plugin && lune run run.luau)
```

`run.luau` สร้าง `Enemy` หนึ่งตัวและ `Villager` หนึ่งตัว ทำลายทั้งคู่ และตรวจว่า entry ที่บันทึกพอดีสองรายการคือ `init:Enemy` และ `destroy:Enemy`
