# Write your own plugin

This guide builds the `audit` plugin from an empty project, by copy-paste. It is the same plugin as the [plugin example](../examples/plugin) — small on purpose, but it uses every part of the system you will use in real plugins: a provided module with a runtime marker, a class annotation, two instance hooks, and the `.mint` classes that opt in.

Requirements: the `mint` CLI and (to see the types) `mint check` with `rojo` on your `PATH`; to run the example headlessly, `lune`. All of these are verified against the repository's own toolchain.

## 1. A project, with plugins switched on

`mint init audit-demo && cd audit-demo` creates a fresh project. The `mint.config` it writes already contains an empty `plugins =` line (mid-file, after `definitions =`); **replace** it with:

```ini
plugins = audit
```

Do not append a second line at the end — a repeated key fails with `MINT0001: duplicate key 'plugins'`. Mint now looks for `plugins/audit/` in this directory. Everything below goes there. (`mint init` also leaves a `src/Hello.mint`; it compiles along with your classes — delete or ignore it.)

## 2. The descriptor: `plugins/audit/plugin.config`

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

Rules in one line each: `name` must equal the directory; `annotations` lists `name:class|field|func`, comma-separated; `provides` lists `Name:shared|server|client:path`; `hook.*` and `templates` list files relative to the plugin directory; `requires` lists other enabled plugins. An unknown or repeated key is an error (`MINT0001`), as are paths that escape the plugin directory. The [plugin.config reference](../reference/plugin-config) has the exact grammar and every error message.

A provided module is named by its file's `Name` part, in class bodies, like `Audit.record(...)` below. Two plugins may not provide the same module name, and no plugin may provide one of the eleven runtime names (`Services`, `Signal`, `Mint`, `Object`, `Maid`, `Scheduler`, `Pool`, `Timer`, `Spring`, `TweenHelper`, `TableUtil`).

## 3. The runtime module: `plugins/audit/Audit.luau`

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

What to notice:

- The file is Luau, not Mint. It is copied **verbatim** into `out/shared/Mint/Audit.luau` — only the `__MINT_REQUIRE_TableUtil__` marker is substituted, and only with a require of the eleven runtime modules. A typo anywhere else in the file is a bug nothing catches at `mint build` time; `mint check` is what checks this file (it is part of the output tree).
- The module is emitted **lazily**: if no class in the project ever names `Audit`, the file is not copied and not checked. (It must still exist — a missing `provides` file fails `mint build` at the descriptor line before any class compiles.) Write the classes first, then check.

## 4. The hook templates: `plugins/audit/audit-init.luau.template` and `audit-destroy.luau.template`

```text file=examples/plugin/plugins/audit/audit-init.luau.template
{% if class.annotationArgs.audit %}Audit.record({{ class.annotationArgs.audit }}, "init", "{{ class.name }}"){% endif %}
```

```text file=examples/plugin/plugins/audit/audit-destroy.luau.template
{% if class.annotationArgs.audit %}Audit.record({{ class.annotationArgs.audit }}, "destroy", "{{ class.name }}"){% endif %}
```

Two things to notice:

- **The hook runs for every class** — annotated or not. The `{% if class.annotationArgs.audit %}` is what keeps `Villager` (next step) silent. Without it, every class in the project pays for and appears in your audit log.
- The `class.annotationArgs.audit` path is the annotation's argument **as written in source** (`"combat"`, quotes included). `class.name` is the class's name. A bare `@audit` (no parentheses) also stores `""`, which is false in an `{% if %}`; the templates then render empty. `Villager` has no annotation at all and behaves the same way. Prefer the argument form you document.

The template language has three constructs (a substitution, `if` and `for`; the [plugin.config reference](../reference/plugin-config#templates) lists them and every path) — and the root is the class's schema JSON (`class.name`, `class.fields`, `class.methods`, `class.annotations`, `class.annotationArgs`, …). The [plugin.config reference](../reference/plugin-config#templates) lists every path.

## 5. The classes: `src/Enemy.mint` and `src/Villager.mint`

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

`Enemy` carries `@audit("combat")`; `Villager` does not. In class member bodies the module is named by its bare name — `Audit.record(...)` resolves to the plugin module without any `require`, and the generated code requires `script.Parent.Mint.Audit` for you.

## 6. Build, check, look at what you got

```sh
mint build
mint check
rojo build default.project.json -o demo.rbxlx
```

Without `rojo` on your `PATH`, `mint check` fails instead with `cannot run rojo sourcemap: No such file or directory (os error 2)` and exit code 2 — the message never mentions `rojo`, so if you see it, add `rojo` to `PATH` and try again.

`mint check` must print `Mint check passed.` — it is what actually parsed your `Audit.luau` and resolved the `require(script.Parent.Mint.TableUtil)` inside it (through `rojo`'s sourcemap). `mint build` alone verifies only that your templates render and the `.mint` files compile; it does not analyze anything.

Open `out/shared/Enemy.luau` and read the `Enemy.__plugin_init` function:

```luau generated-file=examples/plugin:shared/Enemy.luau lines=12-17
function Enemy.__plugin_init(self: any)
    do
Audit.record("combat", "init", "Enemy")

    end
end
```

and `out/shared/Villager.luau`: its `__plugin_init` contains only `do end` with nothing in it (the templates rendered empty), and no `Audit` import appears at all — the provided module is emitted only because `Enemy.luau` references it.

## 7. Try it headlessly

The example repository runs this without Roblox:

The next command only works inside a Mint repository checkout, where the example ships:

```sh
mint build examples/plugin --target lune && (cd examples/plugin && lune run run.luau)
```

which prints `audit entries: init:Enemy, destroy:Enemy` and `plugin example runtime passed`. If you are in your own project, there is no headless runner installed by this guide — headless verification of the plugin you just wrote stops at `mint check` and at reading `out/`.

## What you have, and what you don't

You have a plugin that compiles code into every class and at module-require time, ships a verbatim Luau module, and carries an annotation that your templates can react to. You do not have: diagnostics of your own, type checking of your module in `mint build`, conditional hook execution (it is `{% if %}` or nothing), versioning or distribution of the plugin anywhere (copy the directory and add `plugins = audit` to the project that wants it — there is no registry), or any way to change how a class body is compiled. If you need those, the answer is the built-in plugins or a change to Mint itself (see [How plugins work](../concepts/plugins#the-one-line-a-plugin-cannot-cross)).
