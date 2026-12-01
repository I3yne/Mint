# How plugins work

A plugin is a directory in your project plus a switch in `mint.config`. It can give Mint three things: new **annotations** (handled at build time by its **templates**), a **runtime module** (a Luau file copied into the output), and a list of other plugins it depends on. That is the whole model; everything else in this page is detail and honest limitation.

Plugins exist because Mint is open about what a project is allowed to know. The compiler ships three of them (`input`, `component`, `replication`) because Mint's own docs, runtime and analyzer need them. Everything a plugin can do, your plugin can do — except the parts of the built-ins that are compiler knowledge, not plugin capability (see [Built-in plugins](../reference/plugins-built-in)).

## Where a name in `plugins` comes from

```ini
-- mint.config
plugins = input, audit
```

For each name, Mint looks, in order:

1. **A directory `plugins/<name>/` in your project** — always wins. If you write your own `plugins/input/`, the built-in `input` is silently shadowed; nothing warns you.
2. **The built-ins** — `input`, `component`, `replication`, compiled into the compiler. Their descriptors are declared in the compiler source (`builtin` in `crates/mint-core/src/plugins/mod.rs`) and there is no descriptor file the compiler reads: `plugins/input/plugin.config` and `plugins/component/plugin.config` in the repository are reference copies, and `replication` has none. The module bodies are embedded from the repository's files with `include_str!`, so those bytes are what run.
3. Nothing else. A name with no directory and no built-in is an error (`cannot read plugin '<name>'`, code `MINT0001`). A directory that is not listed in `mint.config` is never read, even if it is garbage.

Plugin files have a one-megabyte cap. `mint.config` is comma-separated with `--` comments; the descriptor (`plugins/<name>/plugin.config`) uses the same syntax.

## What lands where

The descriptor declares modules with `provides = Name:side:path` where `side` is `shared`, `server` or `client`. When (and only when) some class references the module by name:

- the file is copied **verbatim** to `out/<side>/Mint/<Name>.luau` — Mint never parses it;
- generated code requires it as `require(script.Parent.Mint.<Name>)` (an ordinary Rojo instance require);
- the `__MINT_REQUIRE_<RuntimeName>__` markers inside the provided file — and only the eleven runtime names — are replaced with Rojo-relative requires (`require(script.Parent.TableUtil)` and so on). An unknown marker fails the build (`MINT0001`), but only if the module is actually emitted; a provided module that no class references is not copied, not parsed and not checked at all — although it must exist: every declared file is validated at load time. If the file is invalid Luau, `mint build` says nothing and `mint check` points at the copy in `out/`.

In the Rojo tree the modules sit at `MintShared.Mint.<Name>`, `MintServer.Mint.<Name>` and the client equivalent — siblings of the generated class modules, so the relative require resolves.

Side visibility is enforced at the use site, in both directions: a server class cannot name a client module (`MINT0902`), a client class cannot name a server module (`MINT0901`), and a shared class can name neither (`MINT0903`). Modules of side `shared` are visible everywhere.

## What a hook is

A **hook** is a fragment of Luau text wrapped in a template that Mint inserts at four fixed points:

- `hook.init` — into the generated `__plugin_init(self)`: runs in `Class.new()`, before `_init`, per instance;
- `hook.ready` — into the generated `__plugin_ready(self)`: runs in the ready phase, after `_init`, in a new thread;
- `hook.destroy` — into the generated `__plugin_destroy(self)`: runs inside `Destroy()`, guarded against re-entry;
- `hook.epilogue` — appended verbatim at the end of the generated module (after the exported types, before `return`): runs once per class module, at require time.

Hooks run for **every class in the project**, in `mint.config` order (destroy hooks run in reverse). There is no per-class opt-in; the only guard is inside the template (`{% if class.annotationArgs.audit %}…{% endif %}`), which is how the built-in component plugin keeps its `register(...)` line behind `@component(...)`.

Inside a hook, `self` is `any` and receives no checking beyond what the analyzer does to the generated file; a hook body is never compiled by Mint, it is substituted and then analyzer-checked (if you run `mint check`).

## What an annotation is

An annotation (`@audit("combat")`) is an argument list attached to a class, a field or a method declaration. Mint collects them into the class's schema; the annotation does **nothing** by itself. Its only consumers are the plugin's own templates, through the schema JSON: the `annotations` array and the `annotationArgs.audit` string (the argument as raw source text, never evaluated — `"combat"` includes the quotes when you splice it into a string position, which is exactly what the [example](../examples/plugin) shows).

An annotation no enabled plugin owns is an error (`MINT0120`); a reserved name (`ready`, `server`, `client`, `remote`, `replicated`, `bind`) is an error; two plugins owning the same name is an error. The annotation on the wrong member kind is an error for `field` and `func` targets (`MINT0120`) but is **silently accepted** for `class` targets.

## The one line a plugin cannot cross

The built-ins change how classes are compiled — the replication plugin collects `@replicated` fields and `@remote` functions into a whole replication subsystem, the component plugin validates `@component` and the `_init(instance: Instance)` signature. A plugin of your own gets none of that: no new syntax, no member-body rewriting, no new build stages, no diagnostics of its own, no type surface for its modules. A plugin of your own is: **a directory, a `plugin.config`, any number of verbatim Luau modules, any number of templates, and a list of class/field/method annotations that your templates may react to.**

For the exact grammar of the descriptor, the template language and every error code a descriptor can produce, see the [plugin.config reference](../reference/plugin-config). For a complete, runnable, deliberately small plugin, see the [Write your own plugin guide](../guide/write-a-plugin) and the [plugin example](../examples/plugin).
