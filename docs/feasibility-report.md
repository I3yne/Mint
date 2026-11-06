# Mint feasibility report

> Historical research snapshot (2026-11-03 spikes). Parser corpus counts such
> as 50/58 and 119/127 are measurements of one parser build in one
> environment, not current guarantees; the published crates.io full-moon
> 3.0.0 parses differently from older same-versioned revisions (it accepts
> `if local`). Current state: `docs/parser-gaps.md` and D045 in
> `docs/DECISIONS.md`.

## Executive Summary

- **คำตัดสิน:** Mint มีความเป็นไปได้ในฐานะโปรเจ็กต์ แต่ยังไม่ควรล็อก parser ก่อนทดสอบ Luau รุ่นปัจจุบันด้วยเครื่องมือ/Studio จริง
- **ความเสี่ยง 1:** `full-moon 3.0.0` ผ่าน 119/127 corpus แต่ไม่ครบ—ต้องมี parser fallback หรือ syntax-compatibility gate
- **ความเสี่ยง 2:** รูปแบบ private field ใช้ได้ใน CLI; `read` ต้องเปิด `LuauSolverV2=true` และยังไม่ยืนยันกับ Studio
- **ความเสี่ยง 3:** Lune benchmarks และ API dump ไม่ใช่ Roblox runtime; Studio-only event/performance behavior ยังไม่ทดสอบ
- **Spike 0 — PARTIAL:** toolchain/Rojo smoke ผ่าน; อย่าถือว่า process 10+ นาทีหรือ Git push ได้รับการยืนยัน
- **Spike A — PARTIAL:** ใช้ dump เป็น snapshot เท่านั้น; กัก Misprediction/Rollback ไว้จน Studio ยืนยันฝั่งที่ใช้ได้
- **Spike B — PARTIAL:** ใช้ full-moon เป็น prototype พร้อม regression corpus/fallback; tree-sitter ที่ทดสอบรองรับน้อยกว่า
- **Spike C — PASS:** แนะนำ exported public type + internal private fields และ `cast` narrowing; เปิด solver ใหม่เมื่อใช้ `read`
- **Spike D — PASS:** ใช้ผล Lune แบบ JIT/interpreter เป็นทิศทางเท่านั้น; วัดซ้ำใน Studio Profiler ก่อนตัดสินใจออกแบบ
- **Spike E — PASS:** คง `out/server`/`out/client`/`out/shared` ไว้ตาม Rojo mapping; ยืนยันการ require จริงใน Studio ภายหลัง

## Status table

| Spike | Question | Result | Evidence |
|---|---|---|---|
| 0 | Environment, toolchains, network, Rojo, process limits | PARTIAL | [Spike 0](#spike-0-environment), [Rust smoke](../spikes/rust-hello/src/main.rs), [TypeScript smoke](../spikes/node/src/index.ts), [Rojo project](../spikes/rojo/default.project.json) |
| A | RunService API facts and side availability | PARTIAL | [event table](roblox-runservice-events.md), [extractor](../spikes/roblox/extract_runservice.py), [API dump](../spikes/roblox/API-Dump.json) |
| B | Full-moon Luau syntax, corpus, positions, body parsing, resolver | PARTIAL | [full-moon evidence](../spikes/fullmoon/evidence-parser.txt), [tree-sitter comparison](../spikes/fullmoon/tree-sitter/evidence.txt), [resolver README](../spikes/fullmoon/resolve/README.md) |
| C | luau-lsp visibility/types/solver/line mapping/performance | PASS | [solver outputs](../spikes/analyze/), [50-file timing](../spikes/analyze/50-file-timing.txt), [resolved-body check](../spikes/analyze/resolved-body-analyze.txt) |
| D | Lune relative require, JIT/interpreter benchmarks and memory | PASS | [benchmark results](../spikes/bench/benchmark-jit.txt), [interpreter results](../spikes/bench/benchmark-interpreter.txt), [native/JIT evidence](../spikes/bench/lune-native-evidence.txt) |
| E | Rojo target hierarchy and require paths | PASS | [layout project](../spikes/layout/default.project.json), [sourcemap](../spikes/layout/sourcemap.json), [hand-written output tree](../spikes/layout/out/) |

## Spike 0: Environment

### What was checked

Commands run from `/home/user`:

```sh
uname -a
cat /etc/os-release
getconf _NPROCESSORS_ONLN
free -h
df -h / /home/user
bash --version
git --version
node -v && npm -v
```

Observed: Debian GNU/Linux 13 (trixie), Linux 6.1.158, x86_64; 2 logical CPUs; 1.9 GiB RAM (about 1.5 GiB available); 21 GiB free disk; Bash 5.2.37; Git 2.47.3; Node v20.20.2; npm 10.8.2.

### Network probes

`curl -sS -L --max-time 12 -o /dev/null -w 'HTTP %{http_code}' https://HOST/` returned:

| Host | Root probe | Follow-up evidence / result |
|---|---:|---|
| `crates.io` | 403 | Crates.io root/API probe is 403; Cargo's index and actual crate artifacts were reachable (see Rust builds below). |
| `index.crates.io` | 200 | `https://index.crates.io/config.json` returned 200. |
| `static.crates.io` | 403 | Root is 403; concrete `full_moon-3.0.0.crate`, `serde_json-1.0.154.crate`, and `clap-4.6.7.crate` URLs returned 200. |
| `static.rust-lang.org` | 200 | rustup installed the stable toolchain successfully. |
| `github.com` | 200 | GitHub release ZIPs downloaded successfully. |
| `raw.githubusercontent.com` | 200 | API dump, analyzer definitions, and Roblox docs downloaded successfully. |
| `registry.npmjs.org` | 200 | npm package installs succeeded. |
| `pypi.org` | 200 | Root probe returned 200. |

### Rust

`rustc`/`cargo` were initially absent. Installed with rustup into temporary `/tmp/mint-rustup` and `/tmp/mint-cargo` (so toolchain binaries are not part of the deliverable). Pinned for this run: `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `cargo 1.99.1 (5f94df478 2026-08-27)`.

- `cargo build --manifest-path spikes/rust-hello/Cargo.toml`: first build completed in 0.186 s; running it printed `hello from Rust`.
- `cargo build --manifest-path spikes/rust-deps/Cargo.toml`: cold dependency build with `serde_json = 1` and `clap = 4` completed in 9.365 s. It resolved 28 packages, including `serde_json 1.0.154` and `clap 4.6.7`.
- `cargo build --manifest-path spikes/fullmoon/Cargo.toml` built `full_moon = 3.0.0` with the `luau` feature successfully; first full-moon spike build took 12.409 s. See [Cargo manifest](../spikes/fullmoon/Cargo.toml) and [lockfile](../spikes/fullmoon/Cargo.lock).

### Node, TypeScript, and VSIX

- `npm install --save-dev typescript` in `spikes/node`: 2.738 s; `npm run build`: 0.604 s; compiled program ran and printed `Mint toolchain smoke test`. Installed TypeScript was 7.0.2.
- Minimal extension packaging: first `NPM_CONFIG_YES=true npx @vscode/vsce package` failed with `Manifest needs the 'activationEvents' property, given it has a 'main' property.` Added `"activationEvents": []`; retry succeeded with `@vscode/vsce 4.1.0`, producing `spikes/vsce/mint-vsix-smoke-0.0.1.vsix` (1.41 KB, four files). A timed repeat of that command took **17.954 s** ([output](../spikes/vsce/package-time.txt)); it emitted missing-repository/license/ignore warnings. The skeleton is in [spikes/vsce](../spikes/vsce/package.json).
- `code` and `xvfb-run` are absent. `@vscode/test-electron 3.1.0` installed from npm; it warns that Node >=22 is required (this environment is Node 20). The VS Code stable download endpoint returned HTTP 200 and 373,212,043 bytes when streamed to `/dev/null;` no VS Code executable was saved or launched.

### Lune, luau-lsp, and Rojo versions

Initially `lune`, `luau-lsp`, `rojo`, and Rust were not on PATH. Downloaded Linux x86_64 binaries from GitHub Releases and ran them from `spikes/tools/`:

```text
luau-lsp --version  -> 1.70.1
lune --version      -> lune 0.11.1
rojo --version      -> Rojo 7.7.1
```

This re-verifies release installation, but not GitHub push. [Release binaries](../spikes/tools/).

### Rojo smoke and limits

`cd spikes/rojo && ../../spikes/tools/rojo build -o /tmp/test.rbxl` succeeded in **0.0151 s** (`Built project to test.rbxl`, 986 bytes); timed output is [`build-time.txt`](../spikes/rojo/build-time.txt). Project maps `out/server`, `out/client`, and `out/shared` to `ServerScriptService`, `StarterPlayer.StarterPlayerScripts`, and `ReplicatedStorage`; see [project](../spikes/rojo/default.project.json).

A six-second `start_process` background job completed and logged `process-smoke-finished`; the agent can start and observe background processes. A process running for 10+ minutes was **not tested**. This runner exposes one-shot bash timeouts and background-process tools; no stronger long-duration guarantee was established.

### Git/push blocker

The initial `git rev-parse --show-toplevel` returned `fatal: not a git repository (or any of the parent directories): .git`; `git remote -v` also failed because there is no repository. The workspace contains only the uploaded prompt, not the Mint repository. Therefore no section can be committed or pushed from this workspace. I did not create a new Git repository or invent a remote. The user's earlier confirmation of push support cannot be re-verified without the actual repo/remote.

**Spike 0 conclusion:** PARTIAL. Required installers and build/package smoke tests work; resource limits are modest but adequate for the small prototypes in this run. Ten-minute process durability and push are unverified/blocked.

## Spike A: Roblox API facts

### What was done and evidence

Downloaded the API dump from `https://raw.githubusercontent.com/MaximumADHD/Roblox-Client-Tracker/roblox/API-Dump.json` to [the saved dump](../spikes/roblox/API-Dump.json), the Creator Hub RunService reference to [RunService.md](../spikes/roblox/RunService.md), and the `luau-lsp` 1.70.1 Roblox definitions from `https://raw.githubusercontent.com/JohnnyMorganz/luau-lsp/1.70.1/scripts/globalTypes.d.luau` to [globalTypes.d.luau](../spikes/analyze/globalTypes.d.luau). Reproduce the extraction with `python3 spikes/roblox/extract_runservice.py`; the timed run exited 0 in 0.116 s and reported `API dump schema Version=1; RunService events=10` ([captured output](../spikes/roblox/extraction-output.txt)).

The dump snapshot is repository commit `84e5cc5fd8405e75c9f8c70116e450aef327ff56`, committed `2026-10-27T10:54:28Z`. Its `Version: 1` is schema metadata, not a Roblox engine release. The dump contains no client build number or Luau language version, so the exact Roblox/Luau version is **not established by the source**. The Creator Hub page's saved `last_updated` value is `2026-10-30T19:55:53Z`.

The extractor finds these 10 events: `Heartbeat`, `Misprediction`, `PostSimulation`, `PreAnimation`, `PreRender`, `PreSimulation`, `RenderStepped`, `RobloxGuiFocusedChanged`, `Rollback`, and `Stepped`. Every one has `ThreadSafety: Unsafe` and an empty API `Tags` list; nine have `Security: None`, while `RobloxGuiFocusedChanged` has `RobloxScriptSecurity`. Parameter names/types and the docs-based side/availability interpretation are in the complete [RunService event table](roblox-runservice-events.md).

Availability evidence is not equally strong: Creator Hub explicitly calls `PreRender` client-side; `RenderStepped` is a client render event and is superseded by `PreRender`. The standard frame/simulation events (`Heartbeat`, `Stepped`, `PreAnimation`, `PreSimulation`, `PostSimulation`) have no client-only restriction in their docs, so the report classifies them as usable on both sides, subject to Studio confirmation. `Misprediction` and `Rollback` are client-oriented in their descriptions, but the public page does not explicitly say whether they are server-accessible; the table labels them client-only **pending Studio verification**, not as a fact encoded in the dump. `RobloxGuiFocusedChanged` is not available to ordinary game scripts because of its security tag.

### Conclusion and recommendation

**PARTIAL.** The dump gives reproducible signatures, parameters, security, thread-safety, and tags for all events, but it cannot answer the requested engine/Luau version and leaves side availability for `Misprediction`/`Rollback` uncertain. Treat the saved dump commit as a dated API snapshot, not a version pin. Keep the two uncertain events gated or undocumented as supported until the client/server Studio scripts in [`spikes/studio/`](../spikes/studio/README.md) are run; do not expose the Roblox-script-security event as an ordinary Mint API.

## Spike B: Luau parser and resolver

### Setup, syntax coverage, and corpus

The Rust spike is a Cargo project pinned to `full_moon = 3.0.0` with the `luau` feature (`spikes/fullmoon/Cargo.toml` and `Cargo.lock`). The syntax suite covers annotations, generics/type packs, `typeof`, casts, compound assignment, `continue`, if-expressions, interpolation, generalized iteration, `@native`/`@checked`, `read`/`write` table properties, exported and singleton/union/intersection types, strict/native directives, number formats, and varargs. The built spike command `spikes/fullmoon/target/debug/fullmoon-spike syntax` reports **17/18**; the only failure is `goto`/labels, which are not standard Luau syntax. The source-rebuild form `cargo run --manifest-path spikes/fullmoon/Cargo.toml -- syntax` was also run and reports the same result. Full output: [evidence-parser.txt](../spikes/fullmoon/evidence-parser.txt).

For the permitted temporary corpus test, shallow/sparse clones were kept only under `/tmp/mint-corpus/`: `Roblox/luau` at commit `e3275c2` and `sleitnick/RbxUtil` at `31f9120`. Reproduce with:

```sh
spikes/fullmoon/target/debug/fullmoon-spike corpus \
  /tmp/mint-corpus/luau/tests/conformance /tmp/mint-corpus/RbxUtil
```

Result: Luau conformance **50/58**, RbxUtil **69/69**, total **119/127**; corpus pass took **0.269 s**. Failures group as 3 `expected ')'` parse errors, 2 unexpected-statement-expression errors, 1 missing `while` condition, and 2 invalid-UTF-8 files (`literals.luau` and `pm.luau`). They include files exercising class syntax, integer literal cases, and `whilelocal`; I did **not** run the Luau compiler over each rejected file to classify intentionally-invalid tests versus accepted syntax, so all 8 are compatibility risk rather than confirmed valid-code failures. The exact failing paths, groups, and repository commits are in [parser evidence](../spikes/fullmoon/evidence-parser.txt) and [corpus timings](../spikes/fullmoon/timing-corpus.txt).

### Positions and body-only parsing

`spikes/fullmoon/target/debug/fullmoon-spike positions spikes/fullmoon/positions-sample.luau` round-trips the AST byte-for-byte (`AST_ROUNDTRIP_IDENTICAL true`). It found 50 tokens, 8 identifier tokens, 25 trivia tokens, 8 identifier AST nodes, and zero token-span mismatches when each byte range was checked against the original UTF-8 source. This demonstrates exact spans for the sample, not a proof for every possible Unicode/invalid source.

`.../fullmoon-spike body-test` wrapped the extracted body in a synthetic function while padding it to the method-header line. The identifier `missing` mapped to **line 6, column 5**, exactly the `.mint` fixture position; the wrapper also round-tripped unchanged. See the positions and body sections in [evidence-parser.txt](../spikes/fullmoon/evidence-parser.txt).

### Name-resolution prototype

The prototype in [`spikes/fullmoon/src/main.rs`](../spikes/fullmoon/src/main.rs) parses a wrapper AST, gathers lexical bindings/references and source offsets, then inserts `self.` at byte positions without adding newlines. `spikes/fullmoon/target/debug/fullmoon-spike resolve-test` passes 18 rewrite cases plus the line-count assertion. Coverage includes reads/writes/compound assignment, nested closures/varargs, numeric and generic loops, repeat-until scope, table keys versus values, dot/colon member names, field method calls, interpolation, casts, globals, and helper functions. It intentionally leaves `typeof(x)` inside a type annotation alone while rewriting value expressions. A plain local helper is not rewritten; a helper that references a Mint field fails with a diagnostic.

CLI fixtures and output are under [`spikes/fullmoon/resolve/`](../spikes/fullmoon/resolve/). The captured diagnostics are `SHADOW_LOCAL 5:11`, `SHADOW_PARAMETER 4:11`, and `LOCAL_FUNCTION_FIELD_ERROR 3:16`, with explanations; see `local-shadow-diagnostic.txt`, `parameter-shadow-diagnostic.txt`, and `helper-field-diagnostic.txt`. The valid-output fixture shows inserted `self.` references while preserving user line count. `goto`/labels are unsupported because the parser rejects them as nonstandard Luau.

To satisfy the requested analyzer check, the resolver generated [`analyzer-generated.luau`](../spikes/fullmoon/resolve/analyzer-generated.luau) from `analyzer-body.luau`; a typed class wrapper was added around that rewritten method, then `luau-lsp analyze` checked [`ResolvedBody.luau`](../spikes/analyze/src/ServerScriptService/ResolvedBody.luau) in strict mode. Command: from `spikes/analyze`, `../tools/luau-lsp analyze --sourcemap sourcemap.json --defs globalTypes.d.luau --flag:LuauSolverV2=true --formatter gnu src/ServerScriptService/ResolvedBody.luau`. It exited **0** with only the normal Sourcemap-watch warning; captured output is [`resolved-body-analyze.txt`](../spikes/analyze/resolved-body-analyze.txt). The resolver itself does not synthesize Mint types or a production class header; the typed wrapper is a test fixture.

### Alternative and verdict

A Rust comparison used `tree-sitter-luau = 1.2.0` and `tree-sitter = 0.24.7` (see its Cargo manifest/lockfile). It passed **13/18** syntax cases and **109/127** corpus files (Luau **47/58**, RbxUtil **62/69**) in **1.231 s**. It rejects type packs, `typeof`, attributes, `read`/`write` properties, and `goto` in these tests; detailed output is [`tree-sitter/evidence.txt`](../spikes/fullmoon/tree-sitter/evidence.txt). Its positions/trivia, body mapping, and name-resolution behavior were **not tested**.

**PARTIAL; full-moon is not sufficient as-is for an unrestricted current-Luau frontend.** It is a strong prototype choice for AST-based name resolution and preserved source spans, but 119/127 corpus parsing is not full compatibility. Pin the parser and add a supported-Luau regression corpus with a real Luau compiler/analyzer oracle; reject unsupported constructs with source-mapped errors or evaluate a fallback before Mint accepts them. Tree-sitter performed worse here. Calling Lune/`luau-lsp` as a parse fallback, other Rust parser crates, and a hand-written minimal parser were **not tested**.

## Spike C: Luau analyzer

### Setup and reproducible command

The fixtures live in [`spikes/analyze/`](../spikes/analyze/), with a Rojo-style sourcemap and the saved Roblox definitions. `luau-lsp 1.70.1` CLI help identifies `--flag:KEY=VALUE`, `--sourcemap`, `--defs`, and formatter values; see [`analyze-help.txt`](../spikes/analyze/analyze-help.txt). From `spikes/analyze`, the tested command form is:

```sh
../tools/luau-lsp analyze --sourcemap sourcemap.json \
  --defs globalTypes.d.luau --flag:LuauSolverV2=true --formatter gnu \
  src/ServerScriptService/ProbeStrict.luau
```

The old-solver fixtures use the same command with `--flag:LuauSolverV2=false`; strict/nonstrict and readonly/inheritance probes are saved separately in the directory. `../tools/luau-lsp --show-flags | grep LuauSolverV2` prints `LuauSolverV2=false`, so the solver value is passed explicitly rather than inferred from a CLI default. `--formatter json` was tried and rejected (`Invalid argument "json" - allowed options: {default, plain, gnu}`); the tested error output is [`formatter-json-rejected.txt`](../spikes/analyze/formatter-json-rejected.txt). GNU output retains file, line, and range and is captured in the evidence files.

### Visibility, methods, narrowing, readonly, and inheritance

The internal class type is `Player & { hp: number }`; exported `Player` contains only `x`, `y`, and `Move`. Under `--!strict`, `player.x`, `player:Move(1)`, and the constructor's `Player` return type produced no type errors, while outside access to `player.hp` failed with `Key 'hp' not found in table 'Player'`. This private-field result reproduced with both explicit solver values (`strict-new-solver.txt`, `strict-old-solver.txt`). The corresponding `--!nonstrict` probe suppresses that private-field type error (`nonstrict-new-solver.txt`; nonstrict/old output is also saved).

`PlayerClass.is(candidate): boolean` did not narrow `number | Player`; strict output reports `Key 'x' is missing from 'number' in the type 'Player | number'`. `PlayerClass.cast(candidate): Player?` followed by a nil check did narrow, and `narrowed.x` passed. See [`ProbeStrict.luau`](../spikes/analyze/src/ServerScriptService/ProbeStrict.luau) and the strict outputs.

For `export type ReadOnlyView = { read health: number }`, new solver + strict accepted the declaration and rejected the external write: `Property health of table 'ReadOnlyView' is read-only` ([`readonly-strict-new.txt`](../spikes/analyze/readonly-strict-new.txt)). New solver + nonstrict emitted no readonly error. With `LuauSolverV2=false`, both strict and nonstrict fixtures reported `read keyword is illegal here` at the declaration; that solver does not accept this syntax in 1.70.1 (`readonly-strict-old.txt`, `readonly-nonstrict-old.txt`). Thus readonly checking is conditional on both strict analysis and the new solver flag in this test.

Single-level structural inheritance was tested as `export type Child = Parent & { speed: number }`; the child probe accessed inherited `health`/`Heal` and child `speed` without diagnostics under both explicit solver settings ([`inheritance-new-solver.txt`](../spikes/analyze/inheritance-new-solver.txt), [`inheritance-old-solver.txt`](../spikes/analyze/inheritance-old-solver.txt)). This is a local exported-type intersection test, not proof of runtime metatable inheritance or cross-module parent-type composition. An earlier dynamic `game`/`script` inheritance fixture did not resolve; the final passing fixture deliberately tests structural composition instead.

### Line mapping and analyzer timing

`GeneratedError.luau` keeps the deliberately mistyped user statement on line 4 and appends generated boilerplate below it. `--formatter gnu` reports `GeneratedError.luau:4...` (line 4); the explicit old-solver run also reports line 4. The generated-line fixtures and both outputs are in [`spikes/analyze/`](../spikes/analyze/). This confirms the line-preserving shape, not a general mapping for arbitrary inserted/deleted lines.

`python3 generate_50.py` generated 50 strict modules. With the new solver, the exact analyzer command was:

```sh
../tools/luau-lsp analyze --sourcemap sourcemap.json --defs globalTypes.d.luau \
  --flag:LuauSolverV2=true --formatter gnu src/ServerScriptService/synthetic
```

Three runs exited 0 in **1.012 s, 0.990 s, and 0.975 s** (median **0.990 s**); the captured command, outputs, and wall times are in [`50-file-timing.txt`](../spikes/analyze/50-file-timing.txt). Each run emitted only the normal definitions-load and sourcemap-watch messages.

### Conclusion and recommendation

**PASS for the tested CLI behavior.** Use exported public structural types to hide private fields; prefer `cast(): Player?` for narrowing rather than `is(): boolean`. Use `{ read ... }` only when the new solver is explicitly enabled and strict mode is used; do not assume a user's Studio/CLI solver matches. Keep generated user code line-preserving and report the analyzer's source line. The tests do not establish Studio analyzer behavior or runtime object privacy; those remain in the [Studio follow-up](../spikes/studio/README.md).

## Spike D: Lune and micro-benchmarks

### Runtime smoke and native/JIT mode

Pinned runtime is Lune **0.11.1**. `lune run` successfully loaded the relative `require("./relative")` module and used `os.clock()`; the JIT-on output was `relative require / os.clock: 100010000 0.000197...` (see [`relative-require-clock-jit.txt`](../spikes/bench/relative-require-clock-jit.txt)). A separate file with `--!native` executed and printed `--!native ran: 50005000` ([JIT and interpreter smoke outputs](../spikes/bench/)).

The pinned Lune 0.11.1 CLI source says JIT is on by default; `LUNE_LUAU_JIT=0`, `false`, or `off` disables it. `lune help run` exposes no native/JIT command-line option. The benchmark is therefore run once with `LUNE_LUAU_JIT=1` (JIT/native-codegen path) and once with `LUNE_LUAU_JIT=0` (interpreter). Source excerpts/URLs and the CLI help are saved in [`lune-native-evidence.txt`](../spikes/bench/lune-native-evidence.txt) and [`lune-help-run.txt`](../spikes/bench/lune-help-run.txt). The `--!native` directive is present to mirror Roblox; script execution alone does not prove which individual functions the runtime compiled. Lune's separate `luau.load` API has a `codegenEnabled` option defaulting to false; that is distinct from the `lune run` path.

### Harness and results

[`bench.luau`](../spikes/bench/bench.luau) uses two warmup passes, seven timed trials, a median, and a consumed checksum to keep results observable. Object cases use 100,000 objects; call/lookup cases use 500,000 iterations. Values below are median **ns/op (ops/s)** from [`benchmark-jit.txt`](../spikes/bench/benchmark-jit.txt) and [`benchmark-interpreter.txt`](../spikes/bench/benchmark-interpreter.txt); command wall times were 1.007 s and 2.173 s respectively.

| Experiment | JIT on: ns/op (ops/s) | JIT off: ns/op (ops/s) |
|---|---:|---:|
| Create literal + metatable | 161.29 (6,200,193) | 201.52 (4,962,185) |
| Create empty + field assignments | 198.18 (5,046,018) | 272.11 (3,675,022) |
| `__index` method lookup, colon call | 26.74 (37,391,413) | 53.27 (18,771,840) |
| Method copied to object, colon call | 19.39 (51,584,894) | 43.27 (23,110,936) |
| `Class.method(obj)` | 21.45 (46,629,294) | 45.17 (22,139,761) |
| Inheritance `__index` chain | 61.42 (16,280,659) | 79.50 (12,578,047) |
| Flattened child method table | 27.96 (35,766,055) | 56.43 (17,720,187) |
| Private local/upvalue function | 4.63 (215,859,267) | 18.64 (53,662,423) |
| Normal instance method | 28.50 (35,088,148) | 58.91 (16,974,916) |
| Eight repeated `self.x` reads | 4.63 (216,051,690) | 98.32 (10,170,374) |
| Cache `self.x` in a local, then read eight times | 4.65 (214,982,565) | 41.37 (24,169,358) |

The separate-process `collectgarbage("count")` probes for 100,000 objects measured **18.29 MiB** for literal+metatable and **18.29 MiB** for empty+assignments in both modes. Captured results are [`memory-literal-jit.txt`](../spikes/bench/memory-literal-jit.txt), [`memory-assignments-jit.txt`](../spikes/bench/memory-assignments-jit.txt), and the corresponding `*-interpreter.txt` files. `collectgarbage("collect")` was separately probed and exited 1 with `stdin:1: collectgarbage called with invalid option`; the captured failure is [`collectgarbage-probe.txt`](../spikes/bench/collectgarbage-probe.txt). The memory probe therefore uses the supported count query and separate processes.

### Conclusion and recommendation

**PASS for the Lune experiments, not a Roblox performance claim.** The harness shows the chosen comparisons can be measured in both modes; some results shift substantially under JIT, especially repeated field access. The process wall times are local to Debian 13 x86_64 with 2 CPUs and 1.9 GiB RAM. Lune does not reproduce Roblox's server/client engine, `Instance` allocation, replication, or Studio profiler. Re-run the paired [`BenchmarkNative.server.luau`](../spikes/studio/BenchmarkNative.server.luau) and [`BenchmarkInterpreter.server.luau`](../spikes/studio/BenchmarkInterpreter.server.luau) scripts in Studio, confirm `<native>` in Script Profiler, and profile memory there before making a design decision; the exact steps are in [`spikes/studio/README.md`](../spikes/studio/README.md). Studio runs are **not tested** here.

## Spike E: Project-structure smoke test

### Structure and commands

[`spikes/layout/src/`](../spikes/layout/src/) contains `combat/Enemy.mint` (`@server`), `EnemyView.mint` (`@client`), `Stats.mint` (shared), and `MathUtil.luau`. The expected Luau files were hand-written under [`out/server|client|shared`](../spikes/layout/out/); they are fixtures, **not** Mint compiler output. [`default.project.json`](../spikes/layout/default.project.json) maps `out/server` to `ServerScriptService`, `out/client` to `StarterPlayer.StarterPlayerScripts`, and `out/shared` to `ReplicatedStorage`.

From `spikes/layout`, the exact smoke commands were:

```sh
../tools/rojo build -o /tmp/mint-layout-smoke.rbxl
../tools/rojo sourcemap -o sourcemap.json
python3 verify_paths.py
cmp src/combat/MathUtil.luau out/shared/combat/MathUtil.luau
```

All exited 0. Rojo 7.7.1 built the place file in **0.0131 s**, generated the sourcemap in **0.0126 s**, and the path verifier passed in **0.0273 s**; full command/output evidence is [`smoke-evidence.txt`](../spikes/layout/smoke-evidence.txt). The sourcemap resolves the five ModuleScripts to:

```text
game.MintLayoutSmoke.ReplicatedStorage.combat.MathUtil
game.MintLayoutSmoke.ReplicatedStorage.combat.Stats
game.MintLayoutSmoke.ServerScriptService.combat.Enemy
game.MintLayoutSmoke.ServerScriptService.combat.EnemyManager
game.MintLayoutSmoke.StarterPlayer.StarterPlayerScripts.combat.EnemyView
```

The hand-written files show the required paths: client `EnemyView` -> `game:GetService("ReplicatedStorage").combat.Stats`; server `Enemy` -> the same shared module; server `EnemyManager` -> `script.Parent.Enemy` and the shared `Stats`. The verifier checked those references against the sourcemap and confirmed `MathUtil.luau` is byte-identical from source to output ([`verify_paths.py`](../spikes/layout/verify_paths.py), [`sourcemap.json`](../spikes/layout/sourcemap.json)). This establishes that the names/paths are expressible in the Rojo hierarchy; it does **not** execute `require()` in Roblox. A separate temporary naming smoke verified `.server.luau` -> `Script`, `.client.luau` -> `LocalScript`, and `.luau` -> `ModuleScript` in the sourcemap; see [`naming-smoke.txt`](../spikes/layout/naming-smoke.txt).

### Pitfalls and recommendation

**PASS for the structure/build smoke test.** Keep shared ModuleScripts in `ReplicatedStorage`; client scripts/modules under `StarterPlayerScripts` are client-side copies and should not be used as shared or server dependencies. Roblox documents that `ServerScriptService` is for server scripts and that scripts in `ServerStorage` do not run there (though server code can require ModuleScripts there); see [Script types and locations](https://create.roblox.com/docs/scripting/locations) and [Data model](https://create.roblox.com/docs/projects/data-model). Rojo's tested `.server.luau`/`.client.luau` suffixes map to `Script`/`LocalScript`; plain `.luau` maps to `ModuleScript`, so startup code needs a server/client entry point while modules need to be required. Basenames and folder names become Instance names and therefore form the generated `require` paths. `EnemyManager.luau` is a ModuleScript and is not automatically started by this smoke project. Runtime side permissions and actual client/server requires remain **not tested**; see the Studio steps in [`spikes/studio/README.md`](../spikes/studio/README.md).

## Open questions for the owner

- Which exact Roblox Studio/engine build and Luau syntax level is Mint required to target? The API dump does not encode an engine or Luau release; its dated commit is only a snapshot.
- Must Mint accept every Luau form in the current conformance corpus inside `.mint` bodies, or may unsupported syntax be rejected/copied through? The parser choice needs a compatibility policy and a real Luau compiler oracle.
- Can the target Studio analyzer use `LuauSolverV2` consistently? The CLI `read` experiment needs the new solver and `--!strict`; Studio behavior was not tested.
- Is the desired inheritance model only structural public-type intersection, or must Mint support imported parent types and runtime method lookup? Only the local intersection case passed.
- Which server/client hardware and workload should define the performance acceptance threshold? Lune results are not Roblox measurements.
- The requested per-section Git commits/pushes remain blocked until the actual Mint repository and remote are mounted; this workspace has neither.

## Pinned versions

- Environment: Debian GNU/Linux 13 (trixie), Linux 6.1.158, x86_64; Bash 5.2.37; Git 2.47.3; Python 3.13.16; 2 logical CPUs; 1.9 GiB RAM; 21 GiB free disk at measurement time.
- Rust toolchain: `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `cargo 1.99.1 (5f94df478 2026-08-27)`; installed under temporary `/tmp/mint-rustup` and `/tmp/mint-cargo`.
- Rust crates: `full_moon = 3.0.0` with `luau` feature ([manifest](../spikes/fullmoon/Cargo.toml), [lockfile](../spikes/fullmoon/Cargo.lock)); `tree-sitter-luau = 1.2.0` and `tree-sitter = 0.24.7` ([manifest](../spikes/fullmoon/tree-sitter/Cargo.toml), [lockfile](../spikes/fullmoon/tree-sitter/Cargo.lock)); smoke dependencies `serde_json = 1.0.154`, `clap = 4.6.7` ([lockfile](../spikes/rust-deps/Cargo.lock)).
- Node: v20.20.2; npm 10.8.2; TypeScript 7.0.2; `@vscode/vsce` 4.1.0; `@vscode/test-electron` 3.1.0 (the latter warns it requires Node >=22; see [VSIX package](../spikes/vsce/package.json)).
- Tool binaries: `luau-lsp 1.70.1` (definitions downloaded from tag 1.70.1); Lune 0.11.1 (its [changelog](../spikes/bench/lune-changelog.md) pins Luau 0.740); Rojo 7.7.1 ([tools directory](../spikes/tools/)).
- External test data: Roblox API dump commit `84e5cc5fd8405e75c9f8c70116e450aef327ff56` (2026-10-27; schema `Version: 1`, not an engine version; [snapshot commit](https://github.com/MaximumADHD/Roblox-Client-Tracker/commit/84e5cc5fd8405e75c9f8c70116e450aef327ff56)); official RunService page last updated `2026-10-30T19:55:53Z`; temporary corpus commits [`Roblox/luau e3275c2`](https://github.com/Roblox/luau/commit/e3275c2) and [`sleitnick/RbxUtil 31f9120`](https://github.com/sleitnick/RbxUtil/commit/31f9120).
- No Roblox Studio build/version was available or tested.

## What the user must test in Roblox Studio

The paste-ready files and optional Rojo project are in [`spikes/studio/`](../spikes/studio/); exact placement and steps are in [`README.md`](../spikes/studio/README.md). Rojo's sourcemap and place build both succeeded ([`sourcemap.json`](../spikes/studio/sourcemap.json), [`rojo-build.txt`](../spikes/studio/rojo-build.txt)). All eight Luau files pass the available full-moon syntax smoke ([`syntax-check.txt`](../spikes/studio/syntax-check.txt)). The CLI type-check of the RunService scripts exited 0 ([`runservice-analyze.txt`](../spikes/studio/runservice-analyze.txt)); the class/read-only fixture produced the expected private-field, non-narrowing, and readonly-write diagnostics ([`analyzer-smoke.txt`](../spikes/studio/analyzer-smoke.txt)). These are CLI checks only: **none of the scripts has been run or type-checked in Studio**.

1. **RunService:** place `RunServiceServer.server.luau` in `ServerScriptService` and `RunServiceClient.client.luau` in `StarterPlayer > StarterPlayerScripts`; run one server/one client and compare event callbacks. Trigger a server-authority correction/resimulation before judging `Misprediction`/`Rollback`; `RobloxGuiFocusedChanged` is intentionally omitted because of `RobloxScriptSecurity`.
2. **Analyzer:** create the sibling ModuleScript/Script pairs `ClassPatternProvider` + `ClassPatternConsumer.server.luau` and `ReadOnlyProvider` + `ReadOnlyConsumer.server.luau`. Record Studio's version and expected diagnostics: external `hp` access, boolean `is` not narrowing, `cast` after nil-check narrowing, and a write to the `read health` property. Confirm whether `read` parses and is enforced under the Studio solver.
3. **Performance:** run `BenchmarkNative.server.luau` and `BenchmarkInterpreter.server.luau` separately on the same server; repeat at least three times. Record output, Studio build, device, role, and warm/cold state; use Script Profiler to confirm `<native>` per function and profile memory. The harness measures tables/dispatch, not Roblox `Instance` creation or replication.
4. **Runtime require/Rojo:** open the built `spikes/layout` place or sync it in Studio and execute a small consumer that requires client-to-shared, server-to-shared, and server-to-server modules. Rojo hierarchy was verified; actual `require()` and runtime permissions were not.

## Environment limits observed

- The sandbox had 2 logical CPUs, 1.9 GiB RAM (about 1.5 GiB available), and 21 GiB free disk. Cold Rust `clap`/`serde_json` build took 9.365 s; full-moon build took 12.409 s; parser corpus checks took 0.269 s (full-moon) and 1.231 s (tree-sitter); 50-file analyzer median was 0.990 s. These small-spike timings are not a full-project build estimate.
- `/usr/bin/time` is absent; wall times were captured with Python `time.monotonic()`. Concrete crates and npm/GitHub assets were reachable, although root probes to `crates.io` and `static.crates.io` returned 403. See the network table in Spike 0.
- Rustup/Cargo homes and corpus clones were temporary under `/tmp`; `target/` build outputs are excluded from workspace snapshots. Rebuild Rust binaries when needed. The downloaded binaries under `spikes/tools/` may need `chmod +x spikes/tools/*` after a reset.
- A six-second background process completed and was observed; background process tools are available. Survival for 10+ minutes is **not tested**.
- `code` and `xvfb-run` are absent. VS Code stable download was streamed successfully but not launched; `@vscode/test-electron` installed with a Node >=22 warning. Roblox Studio was unavailable, so Studio analyzer flags, event sides, actual code generation, and profiler results remain untested.
- No Git repository or remote exists at `/home/user`; no commits or pushes could be made. I did not initialize a repository or invent a remote. Incremental updates were saved to `docs/feasibility-report.md` after each completed section.
