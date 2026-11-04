# Studio verification queue

These items require Roblox Studio or a human. They do not block implementation. Report your Studio build, server/client role, exact output, and any error trace for each test.

## Priority checks

### S01 — `read` modifier: accepted and enforced by Studio's analyzer? (decides `useReadModifier`)

- Goal: `read` modifier: accepted and enforced by Studio's analyzer? (decides `useReadModifier`)
- Steps: Enable `useReadModifier = true`, build a class with `reactive var health := 100`, then attempt `obj.health = 2` from a separate script and write `health` within a class method. The external write should be rejected and the internal write accepted.
- Report: Studio version, solver behavior, output/errors, and whether enforcement matched. luau-lsp 1.70.1 new solver passes/enforces it; old solver rejects `read`.
- Status: Not run (owner required).

### S02 — Strict analysis of generated modules in Studio (private fields hidden in exported types)

- Goal: Strict analysis of generated modules in Studio (private fields hidden in exported types)
- Steps: Pending exact scripts and expected observations as the corresponding milestone is implemented.
- Report: Studio version, role, output/errors, and whether behavior matched the stated expectation.
- Status: Not run (owner required).

### S03 — RunService event sides and parameter signatures (all 7 exposed events on server and client; also try `Misprediction`/`Rollback` to decide whether to expose)

- Goal: RunService event sides and parameter signatures (all 7 exposed events on server and client; also try `Misprediction`/`Rollback` to decide whether to expose)
- Steps: Pending exact scripts and expected observations as the corresponding milestone is implemented.
- Report: Studio version, role, output/errors, and whether behavior matched the stated expectation.
- Status: Not run (owner required).

### S04 — Scheduler: ordering, per-frame cost for 1k/10k/50k instances; debug vs release pcall strategy numbers (Script Profiler `<native>` check)

- Goal: Scheduler: ordering, per-frame cost for 1k/10k/50k instances; debug vs release pcall strategy numbers (Script Profiler `<native>` check)
- Steps: In a separate Studio test place, build/sync `tests/fixtures/schedule` so `ReplicatedStorage.SharedContent.Mint` contains Scheduler and Services. Paste `bench/studio/scheduler.server.luau` into a Script and run Play. It temporarily replaces Services' RunService override, so do not run this in a production place. Record all six CSV rows; each should show one connection and finite median ns/call. Repeat in interpreter and with `--!native` at the start of the benchmark and generated Scheduler modules; inspect Script Profiler for `<native>`. Compare ordering and cleanup separately using `tests/fixtures/schedule`; check the D023 Lune numbers only as a baseline, not a target.
- Report: Studio version, role, output/errors, and whether behavior matched the stated expectation.
- Status: Not run (owner required).

### S05 — Benchmarks: constructor styles, inheritance flatten vs chain, private local functions (re-run the Lune benchmark scripts in Studio, interpreter and `--!native`)

- Goal: Benchmarks: constructor styles, inheritance flatten vs chain, private local functions (re-run the Lune benchmark scripts in Studio, interpreter and `--!native`)
- Steps: Pending exact scripts and expected observations as the corresponding milestone is implemented.
- Report: Studio version, role, output/errors, and whether behavior matched the stated expectation.
- Status: Not run (owner required).

### S06 — Client shared-module replication and `WaitForChild`

The compiler defaults `clientWaitForChild = false`: luau-lsp 1.70.1 cannot resolve the module type through `WaitForChild` even with a Rojo sourcemap. This is a typing/replication tradeoff, not a Studio verification.

1. In Studio create a Folder named `MintRequireProbeTemplate` in `ServerStorage`. Inside it create a ModuleScript named `Marker` containing:
   ```lua
   return { value = 42 }
   ```
2. Put this Script in `ServerScriptService`:
   ```lua
   local ServerStorage = game:GetService("ServerStorage")
   local ReplicatedStorage = game:GetService("ReplicatedStorage")
   task.wait(2)
   local folder = ServerStorage.MintRequireProbeTemplate:Clone()
   folder.Name = "MintRequireProbe"
   folder.Parent = ReplicatedStorage
   ```
3. Put this LocalScript in `StarterPlayerScripts`, then run Play several times:
   ```lua
   local storage = game:GetService("ReplicatedStorage")
   local ok, value = pcall(function() return require(storage.MintRequireProbe.Marker).value end)
   print("direct", ok, value)
   local folder = storage:WaitForChild("MintRequireProbe", 10)
   local marker = folder and folder:WaitForChild("Marker", 10)
   print("wait", marker ~= nil, marker and require(marker).value)
   ```
4. Expect the deliberately delayed direct lookup to fail and the wait lookup to print `42`. Also test your real Rojo-mapped shared folders without the artificial delay; record whether direct requires ever race and the Studio/client versions. If waiting is required, set `clientWaitForChild = true` and expect the documented analyzer limitation until a typed solution is available.
- Status: Not run (owner required).

### S07 — Bootstrap scripts: startup phases, `game:IsLoaded()` waiting, `ReplicatedFirst` implications

- Goal: Bootstrap scripts: startup phases, `game:IsLoaded()` waiting, `ReplicatedFirst` implications
- Steps: Build `tests/fixtures/startup` as a Roblox target (`mint build tests/fixtures/startup`), sync its `default.project.json` with Rojo, and open it in Studio. In both server and client Play output expect startup handlers to run once, `PreStartup` before `Startup` and `PostStartup` after all yielding Startup handlers finish. Set `startupWarnSeconds = 0.001` to observe a single warning during the deliberately yielding handler. Inspect `Mint.started` and subscribe via `Mint.onStarted` before and after startup. Place a separate diagnostic LocalScript in ReplicatedFirst to print `game:IsLoaded()` before/after `game.Loaded:Wait()` and compare its timing against `MintBootstrap.client` in StarterPlayerScripts; bootstrap does not block ReplicatedFirst scripts. Confirm repeated manual `Mint.runPhases` after completion does not rerun handlers.
- Report: Studio version, role, output/errors, ordering, game-load observations, and whether behavior matched the stated expectation.
- Status: Not run (owner required).

### S08 — `task.spawn`-based ready phase behavior with yielding `_ready`

- Goal: `task.spawn`-based ready phase behavior with yielding `_ready`
- Steps: Pending exact scripts and expected observations as the corresponding milestone is implemented.
- Report: Studio version, role, output/errors, and whether behavior matched the stated expectation.
- Status: Not run (owner required).

### S09 — `.luaurc` in `out/` and Rojo: no stray Instances

- Goal: `.luaurc` in `out/` and Rojo: no stray Instances
- Steps: Pending exact scripts and expected observations as the corresponding milestone is implemented.
- Report: Studio version, role, output/errors, and whether behavior matched the stated expectation.
- Status: Not run (owner required).

### S10 — `Input` plugin on desktop/mobile/gamepad; `Component` plugin with tagged Instances (add/remove at runtime, destroy)

- Goal: `Input` plugin on desktop/mobile/gamepad; `Component` plugin with tagged Instances (add/remove at runtime, destroy)
- Steps: Pending exact scripts and expected observations as the corresponding milestone is implemented.
- Report: Studio version, role, output/errors, and whether behavior matched the stated expectation.
- Status: Not run (owner required).

### S11 — Trove/SignalPlus behavior in Studio once vendor files are in

- Goal: Trove/SignalPlus behavior in Studio once vendor files are in
- Steps: Pending exact scripts and expected observations as the corresponding milestone is implemented.
- Report: Studio version, role, output/errors, and whether behavior matched the stated expectation.
- Status: Not run (owner required).

### S12 — Stack traces: confirm Studio error lines match `.mint` lines for a deliberately failing method in each side; test `mint map` on a real traceback

- Goal: Stack traces: confirm Studio error lines match `.mint` lines for a deliberately failing method in each side; test `mint map` on a real traceback
- Steps: Pending exact scripts and expected observations as the corresponding milestone is implemented.
- Report: Studio version, role, output/errors, and whether behavior matched the stated expectation.
- Status: Not run (owner required).

### S13 — Unverified side-table entries in `data/sides.json`

- Goal: Unverified side-table entries in `data/sides.json`
- Steps: Pending exact scripts and expected observations as the corresponding milestone is implemented.
- Report: Studio version, role, output/errors, and whether behavior matched the stated expectation.
- Status: Not run (owner required).

### S14 — VS Code extension manual checklist (install VSIX, highlighting, diagnostics, snippets, semantic tokens)

- Goal: VS Code extension manual checklist (install VSIX, highlighting, diagnostics, snippets, semantic tokens)
- Steps: Pending exact scripts and expected observations as the corresponding milestone is implemented.
- Report: Studio version, role, output/errors, and whether behavior matched the stated expectation.
- Status: Not run (owner required).

## Owner: verify pinned versions locally

The owner accepted sandbox fallback versions; this does not block implementation. On an unrestricted local machine, install Rust/cargo 1.99.1, luau-lsp 1.70.1, Lune 0.11.1 and Rojo 7.7.1. Run:

```sh
rustc --version
cargo --version
luau-lsp --version
lune --version
rojo --version
scripts/check-all.sh
```

Report the versions and failures, if any. Do not copy the sandbox's generated `.cargo/config.toml` or Git-source vendor tree into the local checkout.

### S15 — Lazy registry can require on first `__index`
1. In `ReplicatedStorage`, create a ModuleScript named `LazyProbeTarget` with:
   ```lua
   print("LazyProbeTarget loaded")
   return { value = 42 }
   ```
2. Create a second ModuleScript named `LazyProbeRegistry` alongside it:
   ```lua
   local loaders = { Target = function() return require(script.Parent.LazyProbeTarget) end }
   local registry = {}
   return setmetatable(registry, { __index = function(t, key)
       local load = loaders[key]
       if not load then return nil end
       local value = load()
       rawset(t, key, value)
       return value
   end })
   ```
3. In a server Script, run:
   ```lua
   local registry = require(game:GetService("ReplicatedStorage").LazyProbeRegistry)
   print("before", rawget(registry, "Target"))
   print("first", registry.Target.value)
   print("again", registry.Target.value)
   ```
4. Expect `before nil`, one `LazyProbeTarget loaded`, and two `42` values without a yield-boundary error. Repeat from a LocalScript. Report Studio version, output and errors. Lune 0.10.5 currently requires preloading before a registry lookup; also retry the pinned Lune 0.11.1 locally.
- Status: Not run (owner required).

### S16 — Trove typing and generated Maid cleanup

- Build the lifecycle/combat example with Maid usage and open the generated modules in Studio's current analyzer. Check whether unchanged Trove `Once` reports an error and whether the protected Maid API typechecks at use sites.
- Destroy a derived object whose parent registered cleanup; confirm child then parent hooks run before Trove cleanup and a second Destroy does nothing. Report Studio version, solver behavior and exact diagnostics/output.
- Status: Not run (owner required).

### S17 — SignalPlus typing and scheduling

- In Studio, analyze the unchanged bundled SignalPlus and a typed `Signal<number>` Connect/Fire use; compare diagnostics at vendor lines 69, 73, 97 and 107 with D018.
- Confirm Connect, Once, Fire and Destroy behavior and whether Deferred ModuleScript attribute changes callback timing as expected. Report Studio version, output and diagnostics.
- Status: Not run (owner required).

### S18 — Static, dynamic and tracked Mint tags

- Goal: Verify class-tag inheritance, per-instance isolation, snapshots, signals and Destroy cleanup in Roblox Studio.
- Steps: Build/sync `tests/fixtures/tags/default.project.json` with Rojo. In a separate server Script paste:
  ```luau
  local root = game:GetService("ReplicatedStorage"):WaitForChild("SharedContent")
  local Mint = require(root.Mint.Mint)
  local T = require(root.Tracked)
  local C = require(root.TrackedChild)
  Mint.TagAdded:Connect(function(tag, obj) print("added", tag, obj) end)
  Mint.TagRemoved:Connect(function(tag, obj) print("removed", tag, obj) end)
  local a, b = T.new(), C.new()
  print("initial", a:HasTag("Enemy"), b:HasTag("Flying"), #Mint.getTagged("Enemy"), #Mint.getTagged("Flying"))
  a:AddTag("Flying"); a:RemoveTag("Enemy")
  print("changed", a:HasTag("Flying"), b:HasTag("Enemy"), #Mint.getTagged("Enemy"), #Mint.getTagged("Flying"))
  local snapshot = Mint.getTagged("Flying"); table.clear(snapshot)
  print("snapshot", #Mint.getTagged("Flying"))
  a:Destroy(); b:Destroy()
  print("after destroy", #Mint.getTagged("Enemy"), #Mint.getTagged("Flying"))
  ```
  Expect `initial true true 2 1`, `changed true true 1 2`, `snapshot 2`, and `after destroy 0 0`, plus one added/removed event per actual tracked membership transition; callback print order can be asynchronous. Repeat in a separate client context. `tracked tags` selects which already-present tags are tracked; it does not assign them (D027).
- Report: Studio version, role, counts/events, errors, and whether the expected values matched.
- Status: Not run (owner required).
### S19 — Built-in timer, spring and tween helpers

- Build `tests/fixtures/builtins` with `mint build tests/fixtures/builtins`, sync its Rojo project, then paste into a server Script:
  ```luau
  local root = game:GetService("ReplicatedStorage"):WaitForChild("SharedContent")
  local Helpers = require(root.Helpers)
  local instance = Helpers.new()
  local handle = instance:Schedule(function() print("timer fired") end)
  local spring = instance:MakeSpring()
  spring.Target = 1
  for _ = 1, 120 do spring:Step(1 / 120) end
  print("spring", spring.Position)
  local part = Instance.new("Part")
  part.Parent = workspace
  local tween = instance:TweenPart(part, TweenInfo.new(0.2))
  task.wait(1)
  print("transparency", part.Transparency)
  handle:Cancel(); tween:Cancel(); instance:Destroy(); part:Destroy()
  ```
- Expect `timer fired` once, spring near 1, and transparency 1. Inspect the generated module in Studio for type errors. Also test multiple handles and cancellation from inside a callback. Report version, output and diagnostics.
- Status: Not run (owner required).

### S20 — Pooled lifecycle and reuse

- Build and sync `tests/fixtures/pool/default.project.json`, then paste in a server Script:
  ```luau
  local root = game:GetService("ReplicatedStorage"):WaitForChild("SharedContent")
  local Pooled = require(root.Pooled)
  local Mint = require(root.Mint.Mint)
  local a = Pooled.new(20)
  a.Values[1] = 99
  print("before", a.Value, #Mint.getTagged("Enemy"))
  a:Destroy()
  print("untracked", #Mint.getTagged("Enemy"))
  local b = Pooled.new(30)
  print("reused", rawequal(a, b), b.Value, b.Values[1], #Mint.getTagged("Enemy"))
  b:Destroy()
  ```
- Expect `before 20 1`, `untracked 0`, `reused true 30 1 1`. With `--mode debug`, call `a:Destroy()` twice **before** a subsequent `new` and expect one double-destroy warning. Repeat with a yielded `_ready` (see `Queued.mint`) and verify a prior generation does not resume after Destroy. Never use stale references after reuse (D035). Report Studio version, output and diagnostics.
- Status: Not run (owner required).

### S21 — Input actions across desktop, touch and gamepad

- Build `tests/fixtures/input` with `mint build tests/fixtures/input`, sync its Rojo project, then paste in a **LocalScript** under StarterPlayerScripts:
  ```luau
  local root = game:GetService("Players").LocalPlayer:WaitForChild("PlayerScripts"):WaitForChild("ClientCode")
  local Input = require(root.Mint.Input)
  local Controller = require(root.Controller)
  local controller = Controller.new()
  task.wait() -- allow the generated on-handler to connect
  controller:Configure()
  Input.Jump:Connect(function(pressed, input) print("Jump", pressed, input and input.UserInputType) end)
  print("bindings", #Input.getBindings("Jump"), "touch button", Input.touchButton("Jump"))
  task.wait(15) -- press Space, mouse button 1, gamepad A, and the touch button
  print("counts", controller.Presses, controller.Releases)
  controller:Reconfigure() -- W, preserving touch-button setting
  print("rebound", #Input.getBindings("Jump"))
  task.wait(10) -- press W and the touch button
  controller:Destroy(); Input.unbind("Jump"); Input.clear()
  ```
- Expect three initial bindings, one after rebind, matching press/release events and cleanup. Run desktop, mobile emulator and gamepad; record Studio version, button behavior, counts and diagnostics. Roblox enum arrays spanning different enum categories need an explicit `{EnumItem}` annotation (as in the fixture).
- Status: Not run (owner required).

### S22 — CollectionService components

- Build/sync `tests/fixtures/component/default.project.json` (fixture uses `bootstrap = false`), then paste in a **server Script**:
  ```luau
  local root = game:GetService("ReplicatedStorage"):WaitForChild("SharedContent")
  local CollectionService = game:GetService("CollectionService")
  local Mint = require(root.Mint.Mint)
  local Components = require(root.Mint.ComponentService)
  local Enemy = require(root.EnemyComponent) -- registers before startup
  local part = Instance.new("Part"); part.Name = "ComponentProbe"; part.Parent = workspace
  CollectionService:AddTag(part, "Enemy")
  Mint.runPhases(5)
  local object = Components.get(Enemy, part)
  print("attached", object ~= nil, object and object.Instance == part)
  CollectionService:RemoveTag(part, "Enemy")
  print("removed", Components.get(Enemy, part) == nil, part:GetAttribute("Cleaned"))
  part:SetAttribute("Cleaned", nil); CollectionService:AddTag(part, "Enemy")
  print("readded", Components.get(Enemy, part) ~= nil)
  part:Destroy()
  task.wait()
  print("destroying", Components.get(Enemy, part) == nil)
  Components.stop()
  ```
- Expect `attached true true`, `removed true true`, `readded true`, and `destroying true`. Repeat with a tagged instance present before startup, one added afterwards, and removal while an `_init` is yielding (the fixture intentionally warns MINT0420 for this race test). Report Studio version, output, diagnostics, and observed replication behavior on server/client.
- Status: Not run (owner required).

### S23 — VS Code extension (owner machine)

- Goal: Verify the actual VS Code UI and VSIX installation, which are not available in this sandbox.
- From the repository root run `cd extension && npm ci && npm test && npm run package`; install `extension/mint-language-0.1.0.vsix` using **Extensions: Install from VSIX**. Ensure the pinned `mint` and `rojo` executables are on PATH or set `mint.executablePath` / `mint.rojoPath` in VS Code settings.
- Open `tests/fixtures/signals` as a workspace. Verify `.mint` file association, Luau/Mint highlighting, comment/bracket indentation and the class/func/signal/on/enum/struct/match snippets. Trigger **Mint: Build**, **Mint: Watch**, and **Mint: Check**; introduce a syntax error, save, and confirm the Problems entry points to the right Mint line/column and clears after fixing. Include a line containing an emoji before the error to verify UTF-16 positioning.
- In a class with `signal Damaged(amount: number)`, type `Damaged:Con` inside a function and accept **Connect → _onDamaged**. Confirm it inserts a callback and appends `private func _onDamaged(amount: number)` with a blank body line, then save/build it. Verify fields use semantic property colors while locals do not; ctrl/cmd-click a named class, enum and struct reference.
- Build `tests/fixtures/input`, then invoke **Mint: Map Roblox Error** with `StarterPlayer.StarterPlayerScripts.ClientCode.Controller:7` and confirm the editor opens the corresponding `.mint` source; also try a generated file path with a column and an ambiguous Roblox path. Save schema changes and verify suggestions/navigation refresh. Test Windows paths if available.
- Report VS Code and OS versions, installed VSIX size, each result, exact error messages and whether the external Luau grammar was installed.
- Status: Not run (owner required).

### S24 — Complete combat example

- Goal: exercise the example's real server/client startup, pooled lifecycle, signals, scheduler, tracked tags and Input plugin in Studio.
- From the repository root run `mint build examples/combat`, then sync `examples/combat/default.project.json` using Rojo. Enter Play and confirm `Combat is ready` once in the server output. Paste this into a server Script under ServerScriptService:
  ```luau
  local shared = game:GetService("ReplicatedStorage"):WaitForChild("SharedContent")
  local Combatant = require(shared.shared.Combatant)
  local DamageRecord = require(shared.shared.DamageRecord)
  local Mint = require(shared.Mint.Mint)
  local unit = Combatant.new()
  unit.HealthChanged:Connect(function(new, old) print("health", new, old) end)
  unit.Hit:Connect(function(amount) print("hit", amount) end)
  unit:ApplyDamage(DamageRecord.new(25))
  unit:Enrage()
  task.wait(0.2)
  print("unit", unit.Health, unit:Describe(), unit.Elapsed > 0, #Mint.getTagged("Enraged"))
  unit:Destroy()
  print("cleaned", #Mint.getTagged("Enraged"))
  local reused = Combatant.new()
  print("reset", reused.Health, reused:Describe())
  reused:Destroy()
  ```
- Expect health `75 100`, hit `25`, unit `75 fighting true 1`, cleaned `0`, reset `100 waiting`. Do not use the old `unit` after it is destroyed. In a LocalScript under StarterPlayerScripts:
  ```luau
  local client = game:GetService("Players").LocalPlayer:WaitForChild("PlayerScripts"):WaitForChild("ClientCode")
  local CombatInput = require(client.client.CombatInput)
  local controller = CombatInput.new()
  task.wait(); controller:Configure()
  task.wait(15) -- press F, mouse button 1, gamepad X or the touch button
  print("attacks", controller.Attacks)
  controller:Destroy()
  require(client.Mint.Input).clear()
  ```
- Expect one increment for each press, none for release. Repeat desktop, gamepad and mobile emulator and both debug and release builds. Report Studio version, output, analyzer diagnostics and cleanup results.
- Status: Not run (owner required).
