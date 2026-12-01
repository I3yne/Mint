---
translationOf: guide/write-a-plugin.md
sourceHash: b69a32543c90fcd9
reviewed: false
---

# เขียน plugin ของคุณเอง

คู่มือนี้สร้าง plugin `audit` จากโปรเจกต์เปล่า ด้วยการคัดลอกและวาง มันคือ plugin ตัวเดียวกับ[ตัวอย่าง plugin](../examples/plugin) — เล็กอย่างตั้งใจ แต่ใช้ทุกส่วนของระบบที่คุณจะได้ใช้ใน plugin จริง: provided module ที่มี runtime marker, class annotation, hook ของ instance สองตัว และ class ที่เป็น `.mint` ที่ opt in

สิ่งที่ต้องมี: `mint` CLI และ (เพื่อดู type) `mint check` พร้อม `rojo` อยู่ใน `PATH` ของคุณ; ถ้าจะรันตัวอย่างแบบ headless ต้องมี `lune` ทั้งหมดนี้ตรวจสอบกับ toolchain ของ repository เองแล้ว

## 1. โปรเจกต์หนึ่งตัว พร้อมเปิดสวิตช์ plugin {#_1-a-project-with-plugins-switched-on}

`mint init audit-demo && cd audit-demo` สร้างโปรเจกต์เปล่าขึ้นมา `mint.config` ที่ init สร้างไว้มีบรรทัด `plugins =` เปล่าๆ อยู่แล้ว (กลางไฟล์ หลังบรรทัด `definitions =`) — ให้**แทนที่**บรรทัดนั้นด้วย:

```ini
plugins = audit
```

อย่าต่อท้ายบรรทัดใหม่ที่ท้ายไฟล์ — key ที่ซ้ำกันจะล้มเหลวด้วย `MINT0001: duplicate key 'plugins'` ตอนนี้ Mint จะค้นหา `plugins/audit/` ในไดเรกทอรีนี้ ทุกอย่างด้านล่างนี้ไปอยู่ที่นั่น (`mint init` ยังทิ้ง `src/Hello.mint` ไว้ด้วย — มันจะคอมไพล์ไปพร้อมกับ class ของคุณ จะลบหรือปล่อยไว้ก็ได้)

## 2. descriptor: `plugins/audit/plugin.config` {#_2-the-descriptor-plugins-audit-plugin-config}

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

กฎแบบบรรทัดละอย่าง: `name` ต้องเท่ากับชื่อไดเรกทอรี; `annotations` ระบุ `name:class|field|func` คั่นด้วยจุลภาค; `provides` ระบุ `Name:shared|server|client:path`; `hook.*` และ `templates` ระบุไฟล์แบบ relative กับไดเรกทอรีของ plugin; `requires` ระบุ plugin อื่นที่เปิดใช้งานอยู่ key ที่ไม่รู้จักหรือซ้ำคือข้อผิดพลาด (`MINT0001`) เช่นเดียวกับ path ที่หลุดออกนอกไดเรกทอรีของ plugin [ข้อมูลอ้างอิง plugin.config](../reference/plugin-config) มีไวยากรณ์ที่แน่นอนและข้อความ error ทุกแบบ

provided module ถูกอ้างชื่อด้วยส่วน `Name` ของชื่อไฟล์ ในเนื้อความของ class เช่น `Audit.record(...)` ด้านล่าง plugin สองตัว provide module ชื่อเดียวกันไม่ได้ และห้าม plugin ตัวใด provide ชื่อที่ตรงกับสิบเอ็ดชื่อของ runtime (`Services`, `Signal`, `Mint`, `Object`, `Maid`, `Scheduler`, `Pool`, `Timer`, `Spring`, `TweenHelper`, `TableUtil`)

## 3. runtime module: `plugins/audit/Audit.luau` {#_3-the-runtime-module-plugins-audit-audit-luau}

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

สิ่งที่ควรสังเกต:

- ไฟล์นี้เป็น Luau ไม่ใช่ Mint มันถูกคัดลอกแบบ **verbatim** ไปยัง `out/shared/Mint/Audit.luau` — มีแต่ marker `__MINT_REQUIRE_TableUtil__` เท่านั้นที่ถูกแทนที่ และแทนที่ด้วย require ของสิบเอ็ด runtime module เท่านั้น การพิมพ์ผิดตรงไหนก็ตามในไฟล์นี้คือบั๊กที่ไม่มีอะไรจับได้ตอน `mint build`; `mint check` คือสิ่งที่ตรวจไฟล์นี้ (เพราะมันเป็นส่วนหนึ่งของ output tree)
- module ถูก emit แบบ **lazy**: ถ้าไม่มี class ใดในโปรเจกต์อ้างชื่อ `Audit` เลย ไฟล์นี้จะไม่ถูกคัดลอกและไม่ถูกตรวจ (แต่ไฟล์ต้องมีอยู่จริง — ไฟล์ `provides` ที่หายไปทำให้ `mint build` ล้มเหลวที่บรรทัด descriptor ก่อนที่ class ใดจะคอมไพล์) เขียน class ก่อน แล้วค่อยตรวจ

## 4. hook template: `plugins/audit/audit-init.luau.template` และ `audit-destroy.luau.template` {#_4-the-hook-templates-plugins-audit-audit-init-luau-template-and-audit-destroy-luau-template}

```text file=examples/plugin/plugins/audit/audit-init.luau.template
{% if class.annotationArgs.audit %}Audit.record({{ class.annotationArgs.audit }}, "init", "{{ class.name }}"){% endif %}
```

```text file=examples/plugin/plugins/audit/audit-destroy.luau.template
{% if class.annotationArgs.audit %}Audit.record({{ class.annotationArgs.audit }}, "destroy", "{{ class.name }}"){% endif %}
```

สองสิ่งที่ควรสังเกต:

- **hook ทำงานกับทุก class** — ไม่ว่าจะ annotate หรือไม่ก็ตาม `{% if class.annotationArgs.audit %}` คือสิ่งที่ทำให้ `Villager` (ขั้นตอนถัดไป) เงียบ ถ้าไม่มีมัน ทุก class ในโปรเจกต์จะต้องจ่ายต้นทุนและปรากฏใน audit log ของคุณ
- path `class.annotationArgs.audit` คือ argument ของ annotation **ณ ที่ที่เขียนใน source** (`"combat"` รวมเครื่องหมายคำพูดมาด้วย) path `class.name` คือชื่อของ class `@audit` เปล่าๆ (ไม่มีวงเล็บ) เก็บค่า `""` ซึ่งเป็น false ใน `{% if %}` — build ที่ใช้ bare `@audit` จะไม่มีอะไรถูกพิมพ์ออกมาจาก template เหล่านี้ ซึ่งมักไม่ใช่สิ่งที่คุณต้องการ ควรระบุรูปแบบ argument ที่คุณ document ไว้เป็นข้อบังคับ

ภาษา template มีสาม construct (substitution, `if` และ `for`; [ข้อมูลอ้างอิง plugin.config](../reference/plugin-config#templates) ระบุทุกตัวและทุก path) — และ root คือ schema JSON ของ class (`class.name`, `class.fields`, `class.methods`, `class.annotations`, `class.annotationArgs`, …) [ข้อมูลอ้างอิง plugin.config](../reference/plugin-config#templates) ระบุทุก path

## 5. class: `src/Enemy.mint` และ `src/Villager.mint` {#_5-the-classes-src-enemy-mint-and-src-villager-mint}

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

`Enemy` มี `@audit("combat")`; `Villager` ไม่มี ในเนื้อความของสมาชิกของ class โมดูลถูกอ้างด้วยชื่อ bare name — `Audit.record(...)` resolve ไปยัง module ของ plugin โดยไม่ต้อง `require` และโค้ดที่สร้างขึ้นจะ require `script.Parent.Mint.Audit` ให้คุณ

## 6. build, check แล้วดูสิ่งที่ได้ {#_6-build-check-look-at-what-you-got}

```sh
mint build
mint check
rojo build default.project.json -o demo.rbxlx
```

ถ้าไม่มี `rojo` ใน `PATH` ของคุณ `mint check` จะล้มเหลวด้วย `cannot run rojo sourcemap: No such file or directory (os error 2)` และ exit code 2 แทน — ข้อความไม่ได้เอ่ยถึง `rojo` เลย ถ้าเจอแบบนี้ให้เพิ่ม `rojo` เข้า `PATH` แล้วลองใหม่

`mint check` ต้องพิมพ์ `Mint check passed.` — มันคือสิ่งที่แยกวิเคราะห์ `Audit.luau` ของคุณจริงๆ และ resolve `require(script.Parent.Mint.TableUtil)` ภายในไฟล์นั้น (ผ่าน sourcemap ของ `rojo`) `mint build` อย่างเดียวตรวจเพียงว่า template ของคุณ render สำเร็จและไฟล์ `.mint` คอมไพล์ผ่านเท่านั้น มันไม่ได้ analyze อะไรเลย

เปิด `out/shared/Enemy.luau` แล้วอ่านฟังก์ชัน `Enemy.__plugin_init`:

```luau generated-file=examples/plugin:shared/Enemy.luau lines=12-17
function Enemy.__plugin_init(self: any)
    do
Audit.record("combat", "init", "Enemy")

    end
end
```

และ `out/shared/Villager.luau`: `__plugin_init` ของมันมีแค่ `do end` ว่างเปล่า (template render ออกมาว่าง) และไม่มีการ import `Audit` ปรากฏเลย — provided module ถูก emit เพราะ `Enemy.luau` อ้างถึงมันเท่านั้น

## 7. ลองรันแบบ headless {#_7-try-it-headlessly}

repository ตัวอย่างรันสิ่งนี้โดยไม่ต้องมี Roblox:

คำสั่งถัดไปใช้ได้เฉพาะใน checkout ของ Mint repository ที่มีตัวอย่างนี้อยู่เท่านั้น:

```sh
mint build examples/plugin --target lune && (cd examples/plugin && lune run run.luau)
```

ซึ่งพิมพ์ `audit entries: init:Enemy, destroy:Enemy` และ `plugin example runtime passed` ถ้าคุณอยู่ในโปรเจกต์ของตัวเอง คู่มือนี้ไม่ได้ติดตั้ง headless runner ให้ — การตรวจสอบแบบ headless ของ plugin ที่เพิ่งเขียนเสร็จจะหยุดอยู่ที่ `mint check` และการอ่าน `out/` เท่านั้น

## สิ่งที่คุณได้ และสิ่งที่คุณไม่ได้ {#what-you-have-and-what-you-don-t}

คุณได้ plugin ที่คอมไพล์โค้ดเข้าไปในทุก class และ ณ เวลา require โมดูล แจกจ่าย verbatim Luau module และถือ annotation ที่ template ของคุณตอบสนองได้ คุณไม่ได้: diagnostic ของตัวเอง, การตรวจ type ของ module ของคุณใน `mint build`, การรัน hook แบบมีเงื่อนไข (มีแค่ `{% if %}` หรือไม่มีเลย), การทำ versioning หรือแจกจ่าย plugin ไปที่ไหน (คัดลอกไดเรกทอรีแล้วเพิ่ม `plugins = audit` ในโปรเจกต์ที่ต้องการ — ไม่มี registry) หรือวิธีใดๆ ที่จะเปลี่ยนวิธีคอมไพล์เนื้อความของ class ถ้าคุณต้องการสิ่งเหล่านั้น คำตอบคือ built-in plugin หรือการเปลี่ยน Mint เอง (ดู [การทำงานของ plugin](../concepts/plugins#the-one-line-a-plugin-cannot-cross))
