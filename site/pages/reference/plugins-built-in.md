# The built-in plugins

The compiler carries three plugins, compiled in (`builtin` in `crates/mint-core/src/plugins/mod.rs`). Their descriptors are declared in that function and there is no descriptor file the compiler reads: `plugins/input/plugin.config` and `plugins/component/plugin.config` in the repository are reference copies (replication has none), and nothing in the toolchain parses them. Their module bodies are embedded from `plugins/` and `runtime/Net.luau` with `include_str!`, so those files are byte-identical to what runs. Each is listed below with its descriptor, the compiler behavior beyond that descriptor (the part your own plugin cannot reach), and its module API. For what a plugin of your own can and cannot do, see [How plugins work](../concepts/plugins) and the [plugin.config reference](./plugin-config).

## `input`

Descriptor (embedded in the compiler as `builtin("input")`; `plugins/input/plugin.config` in the repository is a reference copy of it — nothing reads it):

```ini plugin-parse name=input from=plugins/input
name = input
provides = Input:client:Input.luau
```

**Compiler behavior beyond the descriptor.** The client module `Input` is recognized by name in codegen: debug builds emit `Input.setTrace(true)` from every class that imports it (an idempotent call, placed right after the `-- [mint:debug]` marker); release builds never do (`crates/mint-core/src/codegen.rs`). Nothing else: no annotations, no hooks, no fields, no validation. `Input` is the only built-in with no annotations.

Requires `plugins = input` and client classes; the module uses `ContextActionService`.

**Module API** (`Input.luau`):

| Signature | Meaning |
|---|---|
| `Input.bind(name: string, inputs: { any }, touchButton: boolean?): Signal` | bind an action to keys/buttons/gamepad buttons; with `true`, show a touch button on touch devices. A re-bind fires one release of the old binding first, so presses and releases stay paired |
| `Input.rebind(name, inputs, touchButton?): Signal` | replace an action's inputs (same release semantics) |
| `Input.unbind(name)` | remove the action; fires one release if it was held |
| `Input.getBindings(name): { any }` | a copy of the current inputs |
| `Input.touchButton(name): any?` | the `ContextActionService` touch button, if any |
| `Input.keyLabel(key: any): string` | `UserInputService:GetStringForKeyCode` |
| `Input.clear()` | unbind every action, firing pending releases |
| `Input.<Action>` | a signal per action: `Input.Jump:Connect(function(pressed: boolean) … end)` — `on Input.Jump(pressed)` in `.mint` is this |
| `Input.setTrace(enabled: boolean)` | debug tracing of bind/release events (see above) |

Actions fire `true` once per press and `false` exactly once when that press ends; a bare `Cancel` without a press fires nothing. Binding an action that is already held releases it first. See [Input](../guide/input).

## `component`

Descriptor (embedded in the compiler as `builtin("component")`; `plugins/component/plugin.config` in the repository is a reference copy of it — nothing reads it):

```ini plugin-parse name=component from=plugins/component
name = component
annotations = component:class
provides = ComponentService:shared:ComponentService.luau
hook.epilogue = register.luau.template
```

and the epilogue (`plugins/component/register.luau.template`):

```text file=plugins/component/register.luau.template
{% if class.annotationArgs.component %}ComponentService.register({{ class.name }}, {{ class.annotationArgs.component }}, "{{ class.name }}")
{% endif %}
```

**Compiler behavior beyond the descriptor.**

- `@component` requires a literal, non-empty string tag — anything else is `error[MINT0120]: @component requires a non-empty literal tag` (`plugins/mod.rs`, `apply_fields`).
- `@component` classes must define or inherit a public `_init` with exactly one `Instance` parameter — otherwise `error[MINT0120]: @component requires _init(instance: Instance)`.
- The annotation name `component` is, like the other built-in annotation names, reserved for built-ins; no user plugin may claim it.

The rest is the module: `ComponentService` is ordinary Luau. It keeps a binding per class/tag, connects `GetInstanceAddedSignal`/`GetInstanceRemovedSignal`, and creates an instance of the class for every tagged instance (calling `Class.new(instance)`), destroying it when the tag or the instance goes away. `register` is called from the epilogue at module-require time and, if the game has not started yet, defers installation to the startup phase (`Mint.registerPhase`).

**Module API** (`ComponentService.luau`):

| Signature | Meaning |
|---|---|
| `ComponentService.register(class, tag: string, name: string)` | called by the epilogue; one binding per `class`/`tag`; the tag must be a non-empty string |
| `ComponentService.get(class, instance): any?` | the live object for `instance` under `class`, or nil |
| `ComponentService.stop()` | detach and destroy every tracked object and disconnect; used by tests |

See [Components and composition](../guide/components).

## `replication`

Descriptor (embedded in the compiler as `builtin("replication")`; there is no descriptor file anywhere). Unlike `input` and `component`, this declaration cannot be reproduced as a plugin of your own: `bind`, `remote` and `replicated` are reserved annotation names and are refused in a project descriptor with `MINT0001: invalid or reserved annotation` — that is the point of the reservation. The block is copied verbatim from `crates/mint-core/src/plugins/mod.rs`, not compiled:

```ini
name = replication
annotations = bind:class, remote:func, replicated:field
provides = Net:shared:Net.luau
```

**Compiler behavior beyond the descriptor.** Everything about `@remote`, `@replicated` and `@bind` is compiler code, not templates; none of it is expressible in a plugin of your own:

- `@bind(TargetClass)` — `bind` is class-header annotation; the compiler injects a **synthetic `target` field** of the given type into the class (identifier-checked; a collision is `error[MINT1501]`), rewrites reads/writes of bound members into remote traffic, and registers the handle with `Binding.luau` at require time (epilogue-style, but emitted by the compiler).
- `@remote func` — collects remote signatures into an IR (`build/remote_ir.rs`), declares/registers `RemoteEvent`/`RemoteFunction`/`UnreliableRemoteEvent` instances under the configured folder (`remoteFolder`, default `MintRemotes`), emits argument validation, per-player rate limiting (`remoteRate`/`remoteWindow`), timeout handling, and the client/server facades. The annotations' argument lists are validated Luau expressions; `remoteBackend = remoteevent | buffer` exists with `buffer` not implemented.
- `@replicated` — field replication: snapshotted at `replicationRate` Hz per class (override with `@replicated(rate = n)` on the class header), batched (`replicationMaxBatchValues`), chunked (`replicationSnapshotChunk`), with a join snapshot, desync audit in debug builds (`replicationAudit`) and an optional traffic report (`replicationReport`). The `replication_ir_collect`/`replication_ir_commit` build stages write the manifest.
- Reserved names: `bind`, `remote`, `replicated` (plus the other reserved names listed in the [plugin.config reference](./plugin-config#annotations)) may not be used by user plugins.

**Module API** (`runtime/Net.luau`; the user-facing names for remotes are the generated facades, but the module is requireable indirectly as `Net`):

| Signature | Meaning |
|---|---|
| `Net.declare(spec)` | server: ensure the remote instance exists (used for server→client remotes; usually emitted by the compiler) |
| `Net.handle(spec, fn, expected?)` | server/client: register the handler for a remote declared elsewhere |
| `Net.fireServer(spec, ...)` | client→server event |
| `Net.invokeServer(spec, ...): any` | client→server call; returns the reply or `nil` on timeout/validation failure/handler error (not distinguished; see the timeout comment in `Net.luau`) |
| `Net.fireClient(spec, player, ...)` | server→client to one player (dropped if the remote does not exist yet) |
| `Net.fireAllClients(spec, ...)` / `Net.fireAllExcept(spec, except, ...)` | server→client fan-out |
| `Net.setDebug(value)` / `Net.isDebug()` | validation-on-fire debug mode; `MINT2113` warnings (`Net.Violation` signal) |
| `Net.setFolderName(name)` | change the remotes folder (default `MintRemotes`); server-owned |
| `Net.dump(): string` / `Net.stats(): { [string]: Stats }` / `Net.reset()` | human-readable report / machine-readable counters / teardown for tests |
| `Net.Violation:Connect(fn(player, remote, reason))` | a tiny signal fired on rejected calls |

See [Remotes](../guide/remotes), [Replicated fields](../guide/replicated-fields), [Client views](../guide/views) and the [replication model](../concepts/replication). `Net` is not an API you are meant to call by hand in normal code — the facades the compiler generates are the interface.

## Debug builds and `setTrace(true)`

Two built-ins get their debug switch flipped automatically by the compiler: every debug-build class that imports `Timer` or `Input` has `Timer.setTrace(true)` / `Input.setTrace(true)` emitted right after its `-- [mint:debug]` marker. The calls are idempotent, and release builds never contain them (`crates/mint-core/src/codegen.rs`). This is codegen knowledge, not a plugin mechanism.
