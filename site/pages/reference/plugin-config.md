# plugin.config

Hand-written reference for the `plugin.config` descriptor: its grammar, every key, the template language, and the errors a descriptor can produce. The compact generated table (checked against the parser on every gate run) lives at [Plugins](./plugins). The built-ins are at [Built-in plugins](./plugins-built-in). The conceptual model is at [How plugins work](../concepts/plugins).

## Grammar

The file is plain text, one `key = value` per line. `--` starts a comment (anywhere on the line, before or after the value). Both sides of `=` are trimmed; a line without `=` stops the build (`MINT0001: expected key = value`). Comma-separated lists contain identifiers or atoms split on commas; whitespace around commas is ignored. Any file the plugin reads (the descriptor, provided modules, hooks, templates) may not exceed one megabyte.

Unknown keys and repeated keys are errors before anything else is loaded. The list of keys the parser accepts, and nothing else:

`name`, `annotations`, `provides`, `adds.field`, `hook.init`, `hook.ready`, `hook.destroy`, `hook.epilogue`, `templates`, `requires`

## Keys

### `name`

Required. An identifier; must equal the directory name (`plugins/<name>/`), which must equal the name listed in `mint.config`. A name that is not a valid identifier (or a reserved plugin name) is rejected before any file is read: `MINT0001: invalid or reserved plugin '<name>'`.

### `annotations`

Comma-separated `name:target` pairs. `name` is an identifier; reserved names are refused: `ready`, `server`, `client`, `remote`, `replicated`, `bind` (`MINT0001: invalid or reserved annotation`). `target` is one of `class`, `field`, `func`; anything else is an error (`MINT0001: invalid or reserved annotation '<name>:<target>'`). Only one plugin per project may own an annotation name (`MINT0001: annotation '<name>' has multiple owners`).

Where the annotation may appear: `class` above the `className` line, `field` on a `var`, `func` on a `func` line. A `field`-target annotation used on a class or a `func`, or a `func`-target annotation used on a class or a `var`, is an error at the declaration (`MINT0120: annotation '@x' targets <target> declarations`). A `class`-target annotation on a `var` or a `func` is **silently accepted** and does nothing — this is existing behaviour, not a feature.

Annotation arguments are the raw source text between the outermost parentheses, stored verbatim and never evaluated; they must parse as a Luau expression list (`MINT0120: invalid annotation arguments` / `unclosed annotation arguments` otherwise). Empty parentheses are fine; a bare annotation stores `""` (falsy in templates — see `{% if %}` below). The raw text (including quotes) is what the `class.annotationArgs.<name>` path splices.

An annotation that no enabled plugin owns is an error: `MINT0120: unsupported annotation '@<name>'`.

### `provides`

Comma-separated `Name:side:path` triples. `Name` is an identifier; it is the module's name in class bodies (`local X = require(script.Parent.Mint.Name)` in the output). `side` is one of `shared`, `server`, `client`; anything else is an error (`MINT0001: invalid provided module side`). `path` is relative to the plugin directory; absolute paths and paths that escape the directory are rejected.

Constraints:

- The `path` is checked for existence when the plugin loads — a `provides` file that does not exist fails the build at the `provides` line before anything compiles, even if no class ever references the module. It is still not copied, not parsed and not checked until a class references it.
- `Name` may not be one of the eleven runtime names: `Object Mint Services Scheduler Maid Signal Pool Timer Spring TweenHelper TableUtil` (`MINT0001: plugin module '<name>' collides with a Mint runtime module`).
- No two plugins may provide the same `Name`, on any sides (`MINT0001: duplicate provided module '<name>' on <side>`).
- The file is copied **verbatim** to `out/<side>/Mint/<Name>.luau`, and only when some class (or another emitted provided module) references `Name`; otherwise it is not copied, not parsed and not checked.
- Mint does not parse it. `mint build` succeeds on invalid Luau inside a provided module; `mint check` is what catches it.
- `Name` colliding with a **project class** is silently accepted; the class shadows the module inside member bodies, nothing diagnoses it, and the call fails at runtime. Do not do it.

Visibility at the use site (errors, not warnings):

| naming class | server module | shared module | client module |
|---|---|---|---|
| server class | OK | OK | `MINT0902` |
| shared class | `MINT0903` | OK | `MINT0903` |
| client class | `MINT0901` | OK | OK |

### `adds.field`

One pair `name:Type`. The field is injected into **every class in the project whose parent is exactly `Object`** — no annotation gate, no opt-out, and classes with `extends` are skipped silently. The field is public, not static, in the exported type (initialized to `nil` in the constructor's defaults table). A name colliding with any member of the class is an error (`MINT0101: plugin '<plugin>' field '<field>' conflicts with a class member`); a `Type` that full_moon cannot parse is an error (`MINT0101: plugin '<plugin>' field '<field>' has an invalid type`). The type text is syntax-checked only, never resolved.

### `hook.init`, `hook.ready`, `hook.destroy`

One path each, relative to the plugin directory. The file is a template; the rendered text is substituted at the four fixed points:

| Key | Rendered into | When it runs |
|---|---|---|
| `hook.init` | `__plugin_init(self)` | in `Class.new()`, before `_init`, per instance; if a plugin's init sets the destroyed flag, `_init` never runs |
| `hook.ready` | `__plugin_ready(self)` | in the ready phase, after `_init`, in a spawned thread |
| `hook.destroy` | `__plugin_destroy(self)` | in `Destroy()`, behind an `__mintPluginDestroying` re-entry guard, before object teardown (pooled classes use a different wrapper with the same guard) |
| `hook.epilogue` | appended verbatim at module end | once per class module, at require time, after the exported types and before `return` |
| `templates` | same position as `hook.epilogue` | same |

All of them run for **every class** in the project, in `mint.config` order (destroy in reverse order). The hooks receive `self: any` — no static checking beyond what the analyzer does to the generated file; there is no per-class opt-out other than an `{% if %}` inside the template. In init/ready/destroy output the body is wrapped in `do … end`.

A template that does not render stops the build at the current class: unknown template variable or path (`MINT0101: plugin '<name>' epilogue template: unknown template path '<path>'`), unterminated template text (`MINT0101 … unclosed template expression`), rendered text that is not Luau (`MINT0101 … emits invalid Luau`), nesting over 32 levels or output over one megabyte. Render errors are blamed at the class header of the class being compiled, never at the template file.

### `templates`

Comma-separated paths. Each is rendered at the epilogue position for every class, after `hook.epilogue` in the same plugin, in the order listed. Identical to `hook.epilogue` in effect; the split exists for readability.

### `requires`

Comma-separated plugin names that must also be listed in `mint.config` (built-ins count). A required plugin that is missing fails the load (`MINT0001: plugin '<name>' requires enabled plugin '<dependency>'`), as does a cycle (`MINT0001: plugin dependency cycle involving '<name>'`). `requires` is validation only — it does not change hook order; order is always the `mint.config` list.

## Templates

The template language is small and deterministic. Three constructs, no expressions:

```text
{{ dotted.path }}
{% if dotted.path %}…{% else %}…{% endif %}
{% for name in dotted.path %}…{% endfor %}
```

| Construct | Meaning |
|---|---|
| Substitution | a scalar is spliced: string (verbatim, no escaping), number, boolean. `null`, arrays and objects are errors (`not scalar` / `is null`) |
| `if` / `else` | truthiness: `null`, `false`, `0`, `""`, empty array and empty object are false; everything else true |
| `for` | iterate a JSON array; the path must resolve to a list; `name` is a fresh scope per iteration |

Paths are `identifier(.identifier)*` only. An unknown head variable is an error (`unknown template variable '<name>'`); an unknown tail is an error (`unknown template path '<path>'`). Nesting is capped at 32 levels; rendered output is capped at one megabyte.

The scope root is `{ "class": <the class's schema JSON> }` (template root is reached as `class.*`), with camelCase keys:

`class.schemaVersion`, `class.name`, `class.className`, `class.side`, `class.explicitSide`, `class.parent`, `class.annotations` (array of strings), `class.annotationArgs` (object of name → **raw source string** of the argument list), `class.fields`, `class.methods`, `class.signals`, `class.ons`, `class.trackedTags`, `class.dynamicTags`, `class.usesMaid`

and each `class.fields[i]` carries `name`, `line`, `annotations` and `annotationArgs`, and each `class.methods[i]` carries `name`, `kind`, `params`, `returns`, `line`, `annotations` and `annotationArgs` (with any per-member fields the class literal happens to set, such as `private` or `isStatic`, present as Mint serializes them). `mint schema <file.mint>` prints exactly this JSON (verified), which is the same object the template sees.

Two worked examples from the repository:

The built-in component plugin gates its register call on the annotation's presence (`plugins/component/register.luau.template`):

```text file=plugins/component/register.luau.template
{% if class.annotationArgs.component %}ComponentService.register({{ class.name }}, {{ class.annotationArgs.component }}, "{{ class.name }}")
{% endif %}
```

`class.annotationArgs.component` is `"\"Enemy\""` in the source above — splicing it raw yields `register(Tag, "Enemy", "Tagged")`.

## The eleven runtime module names

The only names a `__MINT_REQUIRE_<Name>__` marker may use in a provided module:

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

In `.mint` bodies, auto-import covers `Timer`, `Spring`, `TweenHelper` and the modules of the plugins the project enables — `TableUtil` is **not** importable by name in a `.mint` body (a file that names it reports `MINT0320`; use the Luau `table` library). A marker in a *hook template* is never substituted: the raw text lands verbatim in the class module. Markers in a *provided module* that no class references are neither seen nor substituted. An unknown marker fails the build (`MINT0001: unknown runtime dependency placeholder '<token>'`), but only for emitted modules.

## Error quick reference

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

Every `MINT0001` above reports line 1:1 of `mint.config` (or the plugin.config line for descriptor errors); `MINT0101` template errors are blamed at the class header of the class being compiled.
