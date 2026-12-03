---
translationOf: reference/plugin-config.md
sourceHash: 734c5b3500743295
reviewed: false
---

# plugin.config

ข้อมูลอ้างอิงที่เขียนด้วยมือสำหรับ descriptor `plugin.config`: grammar ของมัน key ทุกตัว template language และ error ต่าง ๆ ที่ descriptor อาจปล่อยออกมา compact generated table (ตรวจกับ parser ทุกครั้งที่ gate รัน) อยู่ที่ [Plugins](./plugins) built-ins อยู่ที่ [Built-in plugins](./plugins-built-in) conceptual model อยู่ที่ [How plugins work](../concepts/plugins)

## Grammar {#grammar}

ไฟล์นี้เป็น plain text หนึ่ง `key = value` ต่อบรรทัด `--` เริ่ม comment (ที่ใดก็ได้บนบรรทัด ก่อนหรือหลัง value) ทั้งสองฝั่งของ `=` ถูก trim; บรรทัดที่ไม่มี `=` ทำให้ build หยุด (`MINT0001: expected key = value`) รายการ comma-separated ประกอบด้วย identifiers หรือ atoms ที่ split ด้วย comma; whitespace รอบ commas ถูกละเว้น ไฟล์ใด ๆ ที่ plugin อ่าน (descriptor, provided modules, hooks, templates) ต้องไม่เกินหนึ่ง megabyte

Unknown keys และ repeated keys เป็น error ก่อนที่อะไรอื่นจะถูกโหลด รายชื่อ keys ที่ parser รับ และไม่มีอย่างอื่น:

`name`, `annotations`, `provides`, `adds.field`, `hook.init`, `hook.ready`, `hook.destroy`, `hook.epilogue`, `templates`, `requires`

## Keys {#keys}

### `name` {#name}

Required เป็น identifier; ต้องเท่ากับชื่อ directory (`plugins/<name>/`) ซึ่งต้องเท่ากับชื่อที่ listed ใน `mint.config` ชื่อที่ไม่ใช่ identifier ที่ถูกต้อง (หรือเป็นชื่อ plugin ที่ถูกจอง) ถูกปฏิเสธก่อนที่ไฟล์ใดจะถูกอ่าน: `MINT0001: invalid or reserved plugin '<name>'`

### `annotations` {#annotations}

pairs `name:target` แบบ comma-separated `name` เป็น identifier; ชื่อที่ถูกจองถูกปฏิเสธ: `ready`, `server`, `client`, `remote`, `replicated`, `bind` (`MINT0001: invalid or reserved annotation`) `target` เป็นหนึ่งใน `class`, `field`, `func`; อย่างอื่นเป็น error (`MINT0001: invalid or reserved annotation '<name>:<target>'`) plugin เดียวต่อหนึ่งโปรเจกต์เท่านั้นที่เป็นเจ้าของชื่อ annotation หนึ่งได้ (`MINT0001: annotation '<name>' has multiple owners`)

annotation สามารถปรากฏที่ไหน: `class` เหนือบรรทัด `className`, `field` บน `var`, `func` บนบรรทัด `func` annotation ที่เป็น target `field` ใช้บน class หรือ `func` หรือ annotation ที่เป็น target `func` ใช้บน class หรือ `var` คือ error ที่ declaration (`MINT0120: annotation '@x' targets <target> declarations`) annotation ที่เป็น target `class` บน `var` หรือ `func` ถูก **ยอมรับโดยเงียบ** และไม่ทำอะไร — นี่คือ behavior เดิม ไม่ใช่ feature

Annotation arguments คือ raw source text ระหว่าง outermost parentheses เก็บแบบ verbatim และไม่ถูก evaluate; มันต้อง parse เป็น Luau expression list (มิฉะนั้น `MINT0120: invalid annotation arguments` / `unclosed annotation arguments`) วงเล็บเปล่าใช้ได้; bare annotation เก็บ `""` (falsy ใน templates — ดู `{% if %}` ด้านล่าง) raw text (รวม quotes) คือสิ่งที่ path `class.annotationArgs.<name>` splice เข้าไป

annotation ที่ไม่มี enabled plugin เป็นเจ้าของมันคือ error: `MINT0120: unsupported annotation '@<name>'`

### `provides` {#provides}

triples `Name:side:path` แบบ comma-separated `Name` เป็น identifier; มันคือชื่อของ module ใน class bodies (`local X = require(script.Parent.Mint.Name)` ใน output) `side` เป็นหนึ่งใน `shared`, `server`, `client`; อย่างอื่นเป็น error (`MINT0001: invalid provided module side`) `path` สัมพัทธ์กับ plugin directory; absolute paths และ paths ที่หลุดออกนอก directory ถูกปฏิเสธ

ข้อจำกัด:

- `path` ถูกตรวจว่ามีอยู่จริงเมื่อ plugin โหลด — ไฟล์ `provides` ที่ไม่มีอยู่ทำให้ build ล้มเหลวที่บรรทัด `provides` ก่อนที่อะไรจะคอมไพล์ แม้ว่า class ไหนจะไม่เคยอ้างถึง module นั้นก็ตาม มันยังคงไม่ถูก copy ไม่ถูก parse และไม่ถูกตรวจ จนกว่า class ใดจะอ้างถึงมัน
- `Name` ต้องไม่ใช่หนึ่งใน eleven runtime names: `Object Mint Services Scheduler Maid Signal Pool Timer Spring TweenHelper TableUtil` (`MINT0001: plugin module '<name>' collides with a Mint runtime module`)
- ไม่มีสอง plugins ใด provide `Name` เดียวกัน บน side ใดก็ตาม (`MINT0001: duplicate provided module '<name>' on <side>`)
- ไฟล์นี้ถูก copy **ตรงตัว** ไปที่ `out/<side>/Mint/<Name>.luau` และเฉพาะเมื่อ class ใด (หรือ provided module อีกตัวที่ถูก emit) อ้างถึง `Name`เท่านั้น; มิฉะนั้นมันไม่ถูก copy ไม่ถูก parse และไม่ถูกตรวจ
- Mint ไม่ parse มัน `mint build` สำเร็จกับ Luau ที่ไม่ถูกต้องใน provided module; `mint check` คือสิ่งที่จับมัน
- `Name` ที่ชนกับ **project class** ถูกยอมรับโดยเงียบ; class ทับ module ข้างใน member bodies ไม่มีอะไรวินิจฉัย และการเรียกล้มเหลวที่ runtime อย่าทำ

Visibility ที่จุดใช้ (errors ไม่ใช่ warnings):

| naming class | server module | shared module | client module |
|---|---|---|---|
| server class | OK | OK | `MINT0902` |
| shared class | `MINT0903` | OK | `MINT0903` |
| client class | `MINT0901` | OK | OK |

### `adds.field` {#adds-field}

คู่เดียว `name:Type` field ถูก inject เข้าไปใน **ทุก class ในโปรเจกต์ที่ parent คือ `Object` เป๊ะ** — ไม่มี annotation gate ไม่มี opt-out และ class ที่มี `extends` จะถูกข้ามโดยเงียบ field เป็น public, ไม่ใช่ static, ใน exported type (initialize เป็น `nil` ใน constructor's defaults table) ชื่อที่ชนกับ member ใด ๆ ของ class คือ error (`MINT0101: plugin '<plugin>' field '<field>' conflicts with a class member`); `Type` ที่ full_moon parse ไม่ได้คือ error (`MINT0101: plugin '<plugin>' field '<field>' has an invalid type`) type text ถูก syntax-check เท่านั้น ไม่ถูก resolve

### `hook.init`, `hook.ready`, `hook.destroy` {#hook-init-hook-ready-hook-destroy}

หนึ่ง path ต่อแต่ละตัว สัมพัทธ์กับ plugin directory ไฟล์เป็น template; text ที่ render แล้วถูกแทนที่ที่จุดสี่จุดที่กำหนดตายตัว:

| Key | Rendered into | เมื่อไหร่ที่มันรัน |
|---|---|---|
| `hook.init` | `__plugin_init(self)` | ใน `Class.new()` ก่อน `_init` ต่อ instance; ถ้า init ของ plugin set destroyed flag ไว้ `_init` จะไม่รัน |
| `hook.ready` | `__plugin_ready(self)` | ใน ready phase หลัง `_init` ใน spawned thread |
| `hook.destroy` | `__plugin_destroy(self)` | ใน `Destroy()` หลัง `__mintPluginDestroying` re-entry guard ก่อน object teardown (pooled classes ใช้ wrapper คนละตัวและมี guard เดียวกัน) |
| `hook.epilogue` | appended ตรงตัวที่ท้าย module | ครั้งเดียวต่อ class module ตอน require หลัง exported types และก่อน `return` |
| `templates` | ตำแหน่งเดียวกับ `hook.epilogue` | เหมือนกัน |

ทั้งหมดรันสำหรับ **ทุก class** ในโปรเจกต์ ตามลำดับ `mint.config` (destroy ในลำดับกลับกัน) hooks รับ `self: any` — ไม่มี static checking นอกเหนือจากที่ analyzer ทำกับไฟล์ที่ generate ออกมา; ไม่มี per-class opt-out นอกจาก `{% if %}` ข้างใน template ใน init/ready/destroy output body ถูกห่อด้วย `do … end`

template ที่ render ไม่ได้หยุด build ที่ class ปัจจุบัน: ตัวแปรหรือ path ของ template ที่ไม่รู้จัก (`MINT0101: plugin '<name>' epilogue template: unknown template path '<path>'`), template text ที่ไม่มี terminator (`MINT0101 … unclosed template expression`), text ที่ render แล้วไม่ใช่ Luau (`MINT0101 … emits invalid Luau`), nesting เกิน 32 levels หรือ output เกินหนึ่ง megabyte render errors ถูก blame ที่ class header ของ class ที่กำลังคอมไพล์ ไม่ใช่ที่ไฟล์ template

### `templates` {#templates}

paths แบบ comma-separated แต่ละอันถูก render ที่ตำแหน่ง epilogue สำหรับทุก class หลัง `hook.epilogue` ใน plugin เดียวกัน ตามลำดับที่ listed เหมือน `hook.epilogue` ในผลลัพธ์; การแยกออกมาเพื่อความอ่านง่าย

### `requires` {#requires}

ชื่อ plugins ที่เป็น comma-separated ที่ต้องถูก listed ใน `mint.config` ด้วย (built-ins นับด้วย) required plugin ที่หายไปทำให้ load ล้มเหลว (`MINT0001: plugin '<name>' requires enabled plugin '<dependency>'`) เช่นเดียวกับ cycle (`MINT0001: plugin dependency cycle involving '<name>'`) `requires` เป็น validation เท่านั้น — มันไม่เปลี่ยน hook order; order คือ list ใน `mint.config` เสมอ

## Templates {#templates-1}

template language เล็กและ deterministic สาม construct ไม่มี expressions:

```text
{{ dotted.path }}
{% if dotted.path %}…{% else %}…{% endif %}
{% for name in dotted.path %}…{% endfor %}
```

| Construct | ความหมาย |
|---|---|
| Substitution | scalar ถูก splice: string (verbatim, ไม่ escape), number, boolean `null`, arrays และ objects เป็น errors (`not scalar` / `is null`) |
| `if` / `else` | truthiness: `null`, `false`, `0`, `""`, empty array และ empty object เป็น false; อย่างอื่น true |
| `for` | iterate over JSON array; path ต้อง resolve เป็น list; `name` คือ fresh scope ต่อ iteration |

Paths เป็น `identifier(.identifier)*` เท่านั้น unknown head variable คือ error (`unknown template variable '<name>'`); unknown tail คือ error (`unknown template path '<path>'`) Nesting ถูกจำกัดที่ 32 levels; rendered output ถูกจำกัดที่หนึ่ง megabyte

scope root คือ `{ "class": <the class's schema JSON> }` (template root ถึงได้เป็น `class.*`) โดย keys เป็น camelCase:

`class.schemaVersion`, `class.name`, `class.className`, `class.side`, `class.explicitSide`, `class.parent`, `class.annotations` (array of strings), `class.annotationArgs` (object of name → **raw source string** ของ argument list), `class.fields`, `class.methods`, `class.signals`, `class.ons`, `class.trackedTags`, `class.dynamicTags`, `class.usesMaid`

และแต่ละ `class.fields[i]` ถือ `name`, `line`, `annotations` และ `annotationArgs` และแต่ละ `class.methods[i]` ถือ `name`, `kind`, `params`, `returns`, `line`, `annotations` และ `annotationArgs` (พร้อม per-member fields ใด ๆ ที่ class literal เกิด set ไว้ เช่น `private` หรือ `isStatic` ที่ปรากฏตามที่ Mint serialize มัน) `mint schema <file.mint>` พิมพ์ JSON นี้ตรงเป๊ะ (verified) ซึ่งเป็น object เดียวกับที่ template เห็น

ตัวอย่าง worked examples สองตัวจาก repository:

built-in component plugin gates การเรียก register ด้วยการมีอยู่ของ annotation (`plugins/component/register.luau.template`):

```text file=plugins/component/register.luau.template
{% if class.annotationArgs.component %}ComponentService.register({{ class.name }}, {{ class.annotationArgs.component }}, "{{ class.name }}")
{% endif %}
```

`class.annotationArgs.component` คือ `"\"Enemy\""` ใน source ข้างบน — การ splice มันแบบ raw ได้ `register(Tag, "Enemy", "Tagged")`

## The eleven runtime module names {#the-eleven-runtime-module-names}

ชื่อเดียวที่ marker `__MINT_REQUIRE_<Name>__` อาจใช้ใน provided module:

| Name | Role |
|---|---|
| `Services` | Rojo/Roblox service lookup |
| `Signal` | the signal implementation |
| `Mint` | runtime bootstrap (`Mint.started`, phase registry) |
| `Object` | base class (`Destroy`, `is`, `cast`, tags) |
| `Maid` | the Maid cleanup helper |
| `Scheduler` | the scheduler (task dispatch) |
| `Pool` | object pooling |
| `Timer` | `Timer.after`/`every` |
| `Spring` | spring integrator |
| `TweenHelper` | tween helper |
| `TableUtil` | `clone`, `merge`, `freeze`, `deepClone`, `deepFreeze` |

ใน bodies `.mint`, auto-import ครอบคลุม `Timer`, `Spring`, `TweenHelper` และ module ของ plugins ที่โปรเจกต์ enable — `TableUtil` **ไม่** importable ด้วยชื่อใน body `.mint` (ไฟล์ที่ระบุชื่อมันจะรายงาน `MINT0320`; ใช้ Luau `table` library แทน) marker ใน *hook template* ไม่ถูก substitute เลย: raw text ลงไปตรงตัวใน class module markers ใน *provided module* ที่ไม่มี class อ้างถึงมองไม่เห็นและไม่ถูก substitute เลย unknown marker ทำให้ build ล้มเหลว (`MINT0001: unknown runtime dependency placeholder '<token>'`) แต่เฉพาะสำหรับ emitted modules

## Error quick reference {#error-quick-reference}

| Code | Message (first words) | Triggered by |
|---|---|---|
| `MINT0001` | `cannot read plugin '<name>'` | directory missing, `plugin.config` missing, unreadable file |
| `MINT0001` | `invalid or reserved plugin '<name>'` | bad identifier in `mint.config` |
| `MINT0001` | `duplicate plugin '<name>'` | same name twice in `mint.config` |
| `MINT0001` | `plugin name must match directory '<name>'` | `name` ≠ directory |
| `MINT0001` | `expected key = value` | line without `=` |
| `MINT0001` | `unknown plugin key '<key>'` | key outside the ten |
| `MINT0001` | `duplicate plugin key '<key>'` | same key twice |
| `MINT0001` | `plugin file exceeds one megabyte` | any plugin file |
| `MINT0001` | `invalid provided module side` | `provides` side not shared/server/client |
| `MINT0001` | `plugin module '<name>' collides with a Mint runtime module` | reserved name |
| `MINT0001` | `duplicate provided module '<name>' on <side>` | module name provided twice |
| `MINT0001` | `invalid or reserved annotation '<name>:<target>'` | bad target / reserved annotation name |
| `MINT0001` | `annotation '<name>' has multiple owners` | two plugins claim it |
| `MINT0001` | `plugin '<name>' requires enabled plugin '<dep>'` | dependency not listed |
| `MINT0001` | `plugin dependency cycle involving '<name>'` | cycle in `requires` |
| `MINT0001` | `unknown runtime dependency placeholder '<token>'` | marker with an unknown name |
| `MINT0101` | `plugin '<name>' <phase> template: <reason>` | template render failure |
| `MINT0101` | `plugin '<name>' <phase> emits invalid Luau: …` | rendered text does not parse |
| `MINT0101` | `plugin '<name>' field '<field>' conflicts with a class member` | `adds.field` collision |
| `MINT0101` | `plugin '<name>' field '<field>' has an invalid type` | `adds.field` type not parseable |
| `MINT0120` | `unsupported annotation '@<name>'` | no enabled plugin owns it |
| `MINT0120` | `annotation '@<name>' targets <target> declarations` | annotation on the wrong kind |
| `MINT0120` | `invalid annotation arguments`, `unclosed annotation arguments` | bad argument list |
| `MINT0901` | `plugin module '<name>' is not visible on the client side` | client class naming a server module |
| `MINT0902` | `plugin module '<name>' is not visible on the server side` | server class naming a client module |
| `MINT0903` | `plugin module '<name>' is not visible on the shared side` | shared class naming a server/client module |
| `MINT1501` | `invalid binding target field` | `@bind` injection failure (built-in) |

ทุก `MINT0001` ข้างต้นรายงาน line 1:1 ของ `mint.config` (หรือบรรทัด plugin.config สำหรับ descriptor errors); template errors `MINT0101` ถูก blame ที่ class header ของ class ที่กำลังคอมไพล์
