# plugin

The smallest plugin that does something real: an `audit` plugin that counts how many times each `@audit`-annotated class is constructed and destroyed, and records it in a shared `Audit` module. Nothing here exists outside the repository — the plugin is `examples/plugin/plugins/audit/`, and the gate builds and runs this example.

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

## The descriptor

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

- `provides = Audit:shared:Audit.luau` ships `Audit.luau` to `out/shared/Mint/Audit.luau` (and therefore `ReplicatedStorage.SharedContent.Mint.Audit` in the Rojo tree) the first time a compiled class references the bare name `Audit`. Until then it is not copied and not parsed — but it must exist: every declared file is checked for existence when the plugin loads.
- `hook.init` and `hook.destroy` run for **every** class in the project. The `{% if class.annotationArgs.audit %}` guard inside the templates is what makes them do nothing for unannotated classes.

## The runtime module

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

A `provides` file may reference Mint's runtime modules with a `__MINT_REQUIRE_<Name>__` marker (the eleven names are listed in the [plugin.config reference](../reference/plugin-config#the-eleven-runtime-module-names)); the compiler replaces the marker with a Rojo-relative `require(...)` at emit time. Everything else in the file is copied verbatim: Mint does not parse, type-check or evaluate a provided module.

## The hooks

```text file=examples/plugin/plugins/audit/audit-init.luau.template
{% if class.annotationArgs.audit %}Audit.record({{ class.annotationArgs.audit }}, "init", "{{ class.name }}"){% endif %}
```

```text file=examples/plugin/plugins/audit/audit-destroy.luau.template
{% if class.annotationArgs.audit %}Audit.record({{ class.annotationArgs.audit }}, "destroy", "{{ class.name }}"){% endif %}
```

The `class.annotationArgs.audit` path splices the annotation's argument exactly as it was written (`"combat"` — quotes and all, it is raw source text). `class.name` is the class's own name. The template root is the class's schema JSON; the [plugin.config reference](../reference/plugin-config#templates) lists the available paths.

## The annotated class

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

`Villager` enables no hook line: the plugin is enabled, but the guard in the templates excludes it, and its generated code contains no `Audit.record`.

## What the build writes

The class header imports the plugin module by bare name, and the hooks land in `__plugin_init` / `__plugin_destroy`:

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

## Try it

From the repository root:

```sh
mint build examples/plugin
mint check examples/plugin
mint build examples/plugin --target lune && (cd examples/plugin && lune run run.luau)
```

`run.luau` creates one `Enemy` and one `Villager`, destroys both, and asserts that exactly the two recorded entries are `init:Enemy` and `destroy:Enemy`.
