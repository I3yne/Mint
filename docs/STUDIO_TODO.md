# Studio verification queue

These items require Roblox Studio or a human. They do not block implementation. Report your Studio build, server/client role, exact output, and any error trace for each test.

## Priority checks

### S01 — `read` modifier: accepted and enforced by Studio's analyzer? (decides `useReadModifier`)

- Goal: `read` modifier: accepted and enforced by Studio's analyzer? (decides `useReadModifier`)
- Steps: Pending exact scripts and expected observations as the corresponding milestone is implemented.
- Report: Studio version, role, output/errors, and whether behavior matched the stated expectation.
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
- Steps: Pending exact scripts and expected observations as the corresponding milestone is implemented.
- Report: Studio version, role, output/errors, and whether behavior matched the stated expectation.
- Status: Not run (owner required).

### S05 — Benchmarks: constructor styles, inheritance flatten vs chain, private local functions (re-run the Lune benchmark scripts in Studio, interpreter and `--!native`)

- Goal: Benchmarks: constructor styles, inheritance flatten vs chain, private local functions (re-run the Lune benchmark scripts in Studio, interpreter and `--!native`)
- Steps: Pending exact scripts and expected observations as the corresponding milestone is implemented.
- Report: Studio version, role, output/errors, and whether behavior matched the stated expectation.
- Status: Not run (owner required).

### S06 — Client `require` of shared modules: direct indexing vs `WaitForChild` (does it race at startup?) -> decides `clientWaitForChild`

- Goal: Client `require` of shared modules: direct indexing vs `WaitForChild` (does it race at startup?) -> decides `clientWaitForChild`
- Steps: Pending exact scripts and expected observations as the corresponding milestone is implemented.
- Report: Studio version, role, output/errors, and whether behavior matched the stated expectation.
- Status: Not run (owner required).

### S07 — Bootstrap scripts: startup phases, `game:IsLoaded()` waiting, `ReplicatedFirst` implications

- Goal: Bootstrap scripts: startup phases, `game:IsLoaded()` waiting, `ReplicatedFirst` implications
- Steps: Pending exact scripts and expected observations as the corresponding milestone is implemented.
- Report: Studio version, role, output/errors, and whether behavior matched the stated expectation.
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
