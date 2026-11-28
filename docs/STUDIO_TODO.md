# Studio verification queue

## Round 9 Studio sitting: run by the owner, S65 to S72 PASS in debug and in release

The owner ran both files and reported the results below ("Results"). Studio 0.748.0.7481526 (64bit), run through Vinegar on Linux; server only, Run (F8), no clients. Recorded on 2026-11-28 (the clock of the build sandbox; the owner gave no date for the sitting).

What the sitting did not ask stays **not seen in Studio**: errors Mint does not catch, errors Mint catches and raises again, the texts of errors the engine itself raises, and anything on a client (`MINT2005`, `MINT2006` and the replication lints). `MINT2002` to `MINT2004` and the runtime lints other than `MINT2101` and `MINT2102` were not in it either.

The recipe as the owner followed it is kept below. It was written before the run, checked only in Lune against a stand-in DataModel (`bash scripts/check-r9-studio.sh`). The sitting is two runs of one server-only place, about a minute each. It needs no player, no attribute and no live sync.

**Build, on the Linux machine** (fish, repository root, the installed `mint` and `rojo` on `PATH`):

```fish
mint build examples/explain --mode debug
rojo build examples/explain/studio.project.json -o explain-debug.rbxlx
mint build examples/explain --mode release
rojo build examples/explain/studio.project.json -o explain-release.rbxlx
```

Copy `explain-debug.rbxlx` and `explain-release.rbxlx` to the Windows machine. (Written for the earlier setup. For this sitting the owner ran Studio through Vinegar on the Linux machine, so nothing was copied.)

**In Studio, once per file:**

1. Open the file. Show the Output window (View > Output) and clear it.
2. Test tab > **Run** (F8). Not Play: the probe is a Script in `ServerScriptService.ExplainProbe` and needs no player.
3. Wait for the line `PROBE done; paste the PROBE SUMMARY block, plus any red errors` (about 10 seconds).
4. Copy the Output from `EXPLAIN PROBE build=` to `PROBE done`. Press Stop.

**Expected, debug file:** `EXPLAIN PROBE build=debug debug=true`, eight `RESULT S..: PASS` lines, `TOTALS: PASS=8`. Above them, in orange: one report that starts `[MINT2001] Mint scheduler: a Heartbeat handler of ProbeTicker raised an error` and has the lines `where: src/ProbeTicker.mint:11, in ProbeTicker.Heartbeat`, `error: ServerScriptService.ServerCode.ProbeTicker:11: attempt to index nil with 'ticks'`, `possible causes (...)` with one cause about the field `target`, and `traceback:`; a second report for line 14 with `hints: none; Mint has no hints for this error`; and one line `[MINT2102] use after Destroy` followed by a creation traceback. No red error.

The `[MINT2102]` entry has three lines, and all three are one warning (`docs/PROGRESS.md`, "R9 M7 note", says where each comes from in the code): the lint text; `Mint instance created`, the heading of the traceback a debug build takes when an object is created; and the place where the object was created, here `ServerScriptService.ExplainProbe:419`, the line `local enemy = ProbeEnemy.new()` of the probe. It is orange and not an error because this example sets `lint.use-after-destroy = warn` in its `mint.config`; the default of the lint is `deny`, which raises an error.

**Expected, release file:** `EXPLAIN PROBE build=release debug=false`, `TOTALS: PASS=8`. In orange, two plain lines: `Mint scheduler: ServerScriptService.ServerCode.ProbeTicker:11: attempt to index nil with 'ticks'` and the same for line 14 with `probe failure 4711, raised on purpose`. No `[MINT....]` code, no `where:`, no `possible causes` anywhere. No red error.

**The probes** (`examples/explain/studio/ExplainProbe.server.luau`; every FAIL line carries `reason=` and at most eight lines of what the Output held):

| Probe | Debug build | Release build |
|---|---|---|
| S65 | `Mint/Explain` exists; the probe can read the Output through `LogService.MessageOut` | `Mint/Explain` does not exist; the Output can be read |
| S66 | the facts of `ProbeTicker` are in `_G.__mintFacts` under the module's full name | `_G.__mintFacts` is nil |
| S67 | nil read in a handler: header with `MINT2001`, the `.mint` line, the VM's message, possible causes, a traceback; no `fix:`, no `help:` | the one line `Mint scheduler: <message>`; no code, no `where:`, no causes |
| S68 | an `error("...")` of the game's own: header, `.mint` line, message, `hints: none; Mint has no hints for this error`; no causes | the one line |
| S69 | each of the two messages is in the Output exactly once; both objects keep running | the same |
| S70 | frame handlers of 2000 objects, idle against loaded: `idle_us`, `loaded_us`, `per_object_ns` | the same, to compare |
| S71 | `lint.use-after-destroy = warn`: a read after `Destroy` returns the value; `[MINT2102] use after Destroy` is printed once for two reads | the read returns the value; nothing is printed |
| S72 | `lint.double-destroy-pooled = deny`: the second `Destroy` raises `[MINT2101] double Destroy on pooled ProbeBullet` at the probe script; nothing is printed | the second `Destroy` returns; nothing is printed |

S70 has no threshold. Compare `per_object_ns` of the two files on the same machine; in Lune on the build machine it was about 190 ns in debug and 70 to 90 ns in release, which is not a prediction for Studio. `PARTIAL` there means the measurement is not usable and says why (`handler-order` if the three load handlers did not run in name order inside one Heartbeat).

**What the probes test that Lune could not, and what a failure would mean:**

| Assumption about Studio | Probe | If it is wrong | In the owner's sitting |
|---|---|---|---|
| `_G` is one table for all scripts and modules of the server | S66 `reason=no-shared-_G` | a debug report has no `where:` line and no causes (S67 fails with `missing-where,missing-causes`); the error message itself is still printed | held: S66 PASS, `modules=6` |
| `debug.info(1, "s")` in a ModuleScript, the position in an error message and `GetFullName()` are the same text | S66 `reason=key-mismatch` (prints three of the names it found) | as above | held: S66 `key=ServerScriptService.ServerCode.ProbeTicker`, and the pasted error line starts with the same text |
| the VM's message is `attempt to index nil with 'ticks'` | S67 `missing-message` | the pattern in `Mint/Explain` needs the Studio wording | held, for this one text (pasted) |
| a server Script receives its own prints and warnings through `LogService.MessageOut` in Run mode | S65 `reason=no-MessageOut-within-3s` | S67, S68, S69 and S71 report SKIP; compare the Output with the expected text above by eye | held: S65 `output_readable=true`, both files |
| `getfenv().warn` inside `Mint/Explain` is the engine's `warn` | S71 prints `kind=MessageWarning`; `kind=MessageOutput` means the fallback to `print` was taken | runtime-lint lines are white instead of orange; nothing is lost | held: S71 `kind=MessageWarning`; the entry was orange |
| handlers of the same rank run in name order inside one Heartbeat | S70 `PARTIAL reason=handler-order` | only the measurement is affected | held: S70 PASS in both files, no `handler-order` |

**The eight questions of the M0 spike (`docs/PROGRESS.md`, "M0.5") and where each went:**

| # | Question | In this sitting | Answer from the owner's run |
|---|---|---|---|
| 1 | chunk name in front of an error, and `debug.info(1, "s")` | S66, S67 | The chunk name is the module's path in the DataModel, `ServerScriptService.ServerCode.ProbeTicker`. The facts were found under that name (S66) and the error message carries the same one (paste). Answered |
| 2 | are the VM's message texts the ones from Lune | S67, for one text (`attempt to index nil with '<key>'`); the others are not asked | `attempt to index nil with 'ticks'` is the Lune wording. Answered for this one text; the other texts of the M0.1 table are not seen in Studio |
| 3 | how a `warn` of several lines looks in Output | paste-back: S67 prints `lines=1` when the report arrived as one entry; the pasted Output shows whether the indentation is kept and whether anything is cut | One `warn` of several lines is one Output entry (S67 `lines=1`), drawn in orange as one block, indentation kept (the owner's statement). The time stands in front of the first line only. Nothing was cut in a report of nine lines. Answered |
| 4 | errors Mint does not catch (`_ready`, signal handlers, timers): are any lost | not asked; open | not seen in Studio |
| 5 | an error Mint catches and raises again: what Output shows | not asked; open | not seen in Studio |
| 6 | release: the scheduler line unchanged; a remote handler error prints nothing | S67 and S68 for the scheduler; the remote half needs a client and is not asked | Scheduler: S67 and S68 PASS in the release file, each one plain warning with no code, no `where:` and no causes. The release Output itself was not pasted. The remote half: not seen in Studio |
| 7 | debug overhead when nothing fails, idle against loaded | S70, both files | debug `idle_us=2.1 loaded_us=420.7 per_object_ns=209`; release `idle_us=2.4 loaded_us=161.2 per_object_ns=79`; 2000 objects, 120 of 120 samples each. One run each on one machine |
| 8 | texts of errors the engine itself raises | not asked; open. The pasted Output of S67 is the only engine text collected | not seen in Studio |

Not covered by this sitting, and not seen in Studio: `MINT2002` to `MINT2006` (start phases, System startup and shutdown, `@remote` handlers, `@bind` views), the runtime lints other than `MINT2101` and `MINT2102`, and anything on a client. They pass in Lune (`scripts/check-r9-entry.sh`, `scripts/check-r9-lints.sh`, `tests/runtime`).

**Paste back:** the Studio version; for each file the Output from `EXPLAIN PROBE build=` to `PROBE done`; any red line; if a probe fails, the whole Output of that run.

**Results (owner, Studio 0.748.0.7481526 64bit through Vinegar on Linux; server only, Run (F8), no clients):**

On the owner's machine, before the sitting, for the head `4cf37bb`: install exit 0, clippy exit 0, `scripts/check-all.sh` exit 0.

| Probe | `explain-debug.rbxlx` (`build=debug debug=true checks=8`) | `explain-release.rbxlx` (`build=release debug=false checks=8`) |
|---|---|---|
| S65 | PASS `explain_module=true output_readable=true` | PASS `explain_module=false output_readable=true` |
| S66 | PASS `modules=6 key=ServerScriptService.ServerCode.ProbeTicker` | PASS, no facts in a release build |
| S67 | PASS `lines=1 kind=MessageWarning` | PASS `lines=1 kind=MessageWarning` |
| S68 | PASS `lines=8 kind=MessageWarning` | PASS `lines=7 kind=MessageWarning` |
| S69 | PASS `nil_message=1 custom_message=1 handlers_running=true` | PASS `nil_message=1 custom_message=1 handlers_running=true` |
| S70 | PASS `objects=2000 idle_us=2.1 loaded_us=420.7 per_object_ns=209 samples=120/120` | PASS `objects=2000 idle_us=2.4 loaded_us=161.2 per_object_ns=79 samples=120/120` |
| S71 | PASS `reads=70/70 printed=1 kind=MessageWarning` | PASS `reads=70/70 printed=0 kind=none` |
| S72 | PASS, raised at the caller with `[MINT2101]` | PASS, silent in a release build |
| Totals | `PASS=8` | `PASS=8` |

What the debug place printed in Output, as the owner pasted it. The owner's words: all of it drawn in orange, indentation kept.

```
  03:17:52.769  [MINT2001] Mint scheduler: a Heartbeat handler of ProbeTicker raised an error
  where: src/ProbeTicker.mint:11, in ProbeTicker.Heartbeat
  error: ServerScriptService.ServerCode.ProbeTicker:11: attempt to index nil with 'ticks'
  possible causes (Mint cannot tell which applies; check each):
    - field `target` is declared `ProbeTicker?` and is read on line 11; `ticks` is a member of that class
  traceback:
    ServerScriptService.ServerCode.ProbeTicker:11 function __on_Heartbeat_0
    ReplicatedStorage.SharedContent.Mint.Scheduler:83 function dispatch
    ReplicatedStorage.SharedContent.Mint.Scheduler:166  -  Server - Explain:350
  03:17:56.317  [MINT2001] Mint scheduler: a Heartbeat handler of ProbeTicker raised an error
  where: src/ProbeTicker.mint:14, in ProbeTicker.Heartbeat
  error: ServerScriptService.ServerCode.ProbeTicker:14: probe failure 4711, raised on purpose
  hints: none; Mint has no hints for this error
  traceback:
    ServerScriptService.ServerCode.ProbeTicker:14 function __on_Heartbeat_0
    ReplicatedStorage.SharedContent.Mint.Scheduler:83 function dispatch
    ReplicatedStorage.SharedContent.Mint.Scheduler:166  -  Server - Explain:350
  03:18:01.250  [MINT2102] use after Destroy
Mint instance created
ServerScriptService.ExplainProbe:419
```

- The owner reads the first two reports as clear.
- The owner did not know what the last three lines are. They are one `[MINT2102]` warning of three lines; see the paragraph under "Expected, debug file" above and the "R9 M7 note" in `docs/PROGRESS.md`.
- `-  Server - Explain:350` at the end of each report is not text Mint writes. Line 350 of `runtime/Explain.luau` is the call that prints the report, so this reads as Studio naming the script and line that called `warn`. That is a reading of the paste, not something checked.
- The traceback has a third frame, `Scheduler:166`, which the Lune sample in `docs/LANGUAGE.md` does not show. Line 166 of `runtime/Scheduler.luau` is the function Mint connects to the RunService event.
- `lines=` is the number of Output entries between two markers of the probe. S68 counted 8 entries in debug and 7 in release where S67 counted 1. The checks passed on them and S69 found each message exactly once, so the report was not repeated; what the other entries were is not in the result line and not in the paste. Not explained.
- The release Output was not pasted. The release column rests on the probe's result lines.
- S70: 209 ns per object per frame in debug against 79 ns in release. In Lune on the build sandbox the last gate gave 220 and 80. One run each; no threshold was set.
- Not tried: `typeStrict` and the facts on a real game. The owner has none yet.

## Round 4 Studio recipe — optional and UNRUN (owner decision)

The owner decided there will be no further Studio testing for Round 4. Keep the following recipe only as an optional reference; do not treat it as a required closeout or imply it was run.

### Round 4 Studio data actually obtained

On Windows Studio 0.745.0.7451137, the owner ran debug with two clients, then release with one client. S57, S52, S54 and S54-SHUTDOWN passed. Debug S51 (`replicas=1 views=3`), S58I (`views=1`) and S58 (`views=41`) failed because the probes counted all bound views rather than per-class views; task A fixed this, but it was not rerun in Studio. Release, one-client S58I/S58: idle 5.016 ms, loaded 5.079 ms (ratio 1.013); server frames=805, avg=5.10 ms, ops_s=155.94, est_bytes_s=6237, flush_us_s=159.59; client apply_us_s=495. These are 40 synthetic enemies, a short window and one machine—not a performance budget. During human play, HUD showed Lobby, Playing, then Lost within seconds; bounded no-shot loss (~1.2 s) is by design, with no balance tuning. A quick restart hit the server rate limit as designed.

**Open observation, not a resolved design:** a late-joining client reported seeing no other players' objects, only its own. Headless fixture observations do not confirm the Studio report. Revisit this only if it matters in a real game, with an explicit Studio check; do not claim all clients globally see every player object.

1. In fish at the repo root, use the installed `mint` and pinned tools already on `PATH`; do not source `tools/env.sh` or use `$CARGO_TARGET_DIR`.
2. Build functional probes: `mint build examples/arena --mode debug`; start `rojo serve examples/arena/studio.project.json` and connect Studio on Windows.
3. After every Rojo reconnect, manually re-set `ArenaProbe` attributes `Only` and `ExpectedClients` before starting a session.
4. Any check needing more than one client uses **Test > Clients and Servers**; start with one and add the next when prompted. Normal Play has exactly one client and is reserved for the Stop-button shutdown check (S54-SHUTDOWN) with `ExpectedClients=1`. Copy multi-client output before closing: session output is lost at close.
5. Run **S61**, **Only=`S61`**, `ExpectedClients=2`, Test > Clients and Servers, debug. Expect `RESULT S61: PASS` on server and both clients; server says `bounded forced-center loss`.
6. Run **S62**, **Only=`S62`**, `ExpectedClients=2`, Test > Clients and Servers, debug. Expect `RESULT S62: PASS` on server and both clients; server says `scripted Lobby->Playing->Won`.
7. Run **S63**, **Only=`S63`**, `ExpectedClients=2`, Test > Clients and Servers, debug. Expect server `RESULT S63: PASS ... nonunit=true nan=true range=true dead=true` and client `RESULT S63: PASS` lines.
8. Run **S64**, **Only=`S64`**, `ExpectedClients=2`, Test > Clients and Servers, debug. It deliberately kicks the first client; expect server `RESULT S64: PASS kicked_user=... player-state removed`.
9. Run **S53**, **Only=`S53`**, `ExpectedClients=2`, Test > Clients and Servers, debug. Start with one client and add the second at the server prompt; expect `RESULT S53: PASS clients=2 snapshot=3 changed=4` and client results.
10. Run **S54**, **Only=`S54`**, `ExpectedClients=1`, **normal Play**. This is the only Stop-button check; expect `RESULT S54: PASS yielding base ready before dependent`.
11. Press Studio **Stop** and copy `RESULT S54-SHUTDOWN: PASS dependent,base` before closing the output.
12. Build the measurement mode: `mint build examples/arena --mode release`.
13. For real gameplay measurement, use Test > Clients and Servers with two clients, **Only=`PLAY`**, `ExpectedClients=2`, release. Expect server `S51 build=release runtime_debug=false expected_clients=2` and both HUDs to show Playing after client two; play the arena flow and record Studio Network stats/output. No `RESULT` line is expected for `PLAY`; this is a smoke/measurement session, not gameplay acceptance.
14. For the legacy synthetic comparison, use a fresh Test > Clients and Servers session, **Only=`S58`**, `ExpectedClients=2`, release. Expect `RESULT S58I: PASS`, `RESULT S58: PASS`, `S58 server frames=...`, and client idle/loaded lines; label these as the 40-enemy synthetic workload, not real-gameplay results.
15. Paste back Studio version, build/mode, every `Only`/`ExpectedClients`, full server output, each client result, Stop/shutdown output, S58 idle/loaded numbers, real-gameplay Network stats, and exact failures/traces.
16. Same-player rejoin cannot be tested in Studio: each added client receives a new Player. Human aiming/playtest is optional, not acceptance. The known Color3-to-number plugin noise is harmless.

**Optional recipe results (not run; owner decision):**
- Studio/version and mode:
- S61–S64 / S53 / S54 and shutdown output:
- PLAY real-gameplay Network stats:
- S58I/S58 synthetic report:
- Errors / notes:


These items require Roblox Studio or a human. They do not block implementation. Report your Studio build, server/client role, exact output, and any error trace for each test.

## Round 3 owner results — reported 2026-11-16

The owner ran Studio through Vinegar on Linux with the pinned toolchain; their
`scripts/check-all.sh` returned exit 0. **Owner-verified:** debug A with two
clients S51, S52, S54, S55, S56, S57, S58I and S58; clients joined 90 seconds
apart and lockstep waited. S56 was fast=81, slow=20 in four seconds; the S55
traceback top frame was `ProbeMixin:14`. S54-SHUTDOWN passed `dependent,base`.
The separate S53 late join passed: client 2 joined about 1m45s after client 1,
`before=3 after=4 ready=1 events=1 old=3 new=4 replicas=3 views=3`.

Release B with one client passed the same checks and S54-SHUTDOWN; S56 was
fast=78, slow=20. S58 reported server frames=245, avg=16.67 ms,
flush_us_s=129.97, ops_s=146.94 and est_bytes_s=5877 for 40 enemies; the client
loaded/idle ratio was 1.000. Frames were pinned at 60 Hz: this shows the load fit
that observed budget, **not** how much margin remained. The scoped grep found
debug output matches and no release matches.

In a ten-minute release S59/S60 run with one client, the owner observed flat
minute-by-minute registries: server roster=10, live_objects=11 (including the
replicated probe singleton), tracked_players=1, syncing_players=0,
pooled_available=22, and client replicas=views=10. Cleanup was roster=0,
live_objects=1, pooled_available=32, replicas=views=0; **S60 PASS**. The old
S59 server verdict was **FAIL** (`stable=true samples=9 churned=5980
expected>=6000`), despite the client's stable ten samples: the clocks drifted
and the criterion assumed an exact rate. Each nominal minute took about 60.8 s:
the server's t=540s line appeared at +546.8s, and the client's 600s timer fired
at about +606s, before the server's tenth sample (about 9.9 churns/s). The registry data are owner-verified;
the corrected server-driven S59 verdict is **verified headlessly only**, not
rerun in Studio. Process memory was 2683–2702 MB at minute 1 and 2729–2730 MB
at minute 10 (+27–47 MB), unexplained and process-wide; flat registries and this
memory change alone do not prove or disprove a leak.

**Known harmless Studio/plugin noise:** the owner confirmed the unlabelled
`value of type Color3 cannot be converted to a number` line on server and clients
is Studio/plugin noise, not Mint.

**Still not Studio-verified:** generated client LocalScript `Destroying` and
cleanup when the script is destroyed; `Destroying` delivery on player disconnect;
a handler yielding longer than a short `shutdownTimeout`; total shutdown time;
S49 measurement; S25 `if local`; server-initiated kick; same-player rejoin; and
true performance margin while frames are pinned at 60 Hz. S50 native Windows
watch/path verification is also unverified and deferred because the owner left
Windows. A passing S54-SHUTDOWN order does not prove those other behaviors.

### Linux/fish and Vinegar setup

The owner uses fish and pinned tools. Install Node.js **and npm** for the full
gate, plus **ripgrep (`rg`)** for release grep; on Arch/CachyOS, for example,
`sudo pacman -S nodejs npm ripgrep`. `scripts/check-all.sh` is Bash: invoke it
as `bash scripts/check-all.sh`; in fish inspect `echo $status`, not `$?`.
Fish does not accept Bash's `${VAR:-default}` or `export PATH=...`; use
`set -gx`/`fish_add_path`, or explicitly run Bash for a Bash-only recipe. Do not
source the Bash `tools/env.sh` into fish. With a default Cargo target directory:

```fish
cargo build -p mint-cli
fish_add_path (pwd)/target/debug
bash scripts/check-all.sh
echo $status
```

If `CARGO_TARGET_DIR` is set, use `fish_add_path $CARGO_TARGET_DIR/debug`
instead of the default target path. Studio through Vinegar has limited RAM:
open clients **one at a time** if necessary; the server waits indefinitely for
`ExpectedClients`, so staggered joins are supported. Studio can add any number
of clients at any time. Rojo does not persist Script attributes: **re-set the
probe attributes after every Rojo reconnect**, before starting the session.
For S54-SHUTDOWN use a normal Play session and Studio's Stop button: Test >
Clients and Servers has no Stop button and loses output when its session ends.

## Replication round 1 summary

- **Date:** 2026-11-12 (five passes, closing the replication sections S26–S38).
- **Studio:** 0.745.0.7451137. **VS Code:** 1.144.1 on **native Windows** with native Windows tooling. The host matters for BUG K: the compiler reports a source file the way that host saw it, so the same project yields `.\examples\...` on Windows and `examples/...` on POSIX. That difference is invisible when everything — the editor, the CLI and the tests — runs on one platform, which is why it took a native Windows run to surface.
- **Passed: 13 of 13** — S26, S27, S28, S29, S30, S31, S32, S33, S34, S35, S36, S37, S38. **One item in the whole file remains open and it is optional:** S25 (`if local` runtime support, which needs a Luau runtime newer than the sandbox's fallback).
- **Bugs found by the replication checks and fixed.** Letters are used only where the project already named a bug G–K; the rest are identified by decision. Every one was invisible to the offline suite for the same reason: the harness reproduced what the bootstrap was *supposed* to do instead of what it did. Each was reproduced headlessly, fixed, and given a test that fails on the old code.

  | # | Bug | Symptom | Where |
  |---|---|---|---|
  | G | `invokeServer` resumed a parked caller | A request that timed out resumed the caller with `task.spawn` while it sat in `task.wait`, which Roblox rejects — "Cannot call `task.spawn` on a thread that is already 'waiting'". Intermittent, and only under a slow handler | S28 / D064 |
  | H | Command Bar read a different VM | `require(...Mint.Net):dump()` from the Command Bar reported all-zero counters, and `isDebug()` reported `false`, in a server that was demonstrably in debug mode and counting. The Command Bar has its own `require` cache, so it can hold a second copy of a module | S27 / D070 |
  | I | `Net.setDebug` never emitted | The bootstrap never called `setDebug`, so debug-only behaviour was dead in a real build: the client did not validate before sending, and the server's violations were silent | S30 / D067 |
  | J | Handler traceback had no frames | `pcall` discards the stack, so the `[mint net]` warning held only the message and `Mint: Map Roblox Error` had nothing to map. Then, once frames were captured, the message was printed twice — `debug.traceback(msg)` puts the message in front of the first frame — and the docs had invented a `Stack Begin`/`Stack End` wrapper that `debug.traceback` never returns | S31, S33 / D069 |
  | K | Completion ignored the class name | `Shop.` typed in `Hud.mint` offered Hud's remotes. The provider captured the identifier but filtered the *current* file's schema with it; `mint schema` was correct throughout. On Windows the class index also could not match `mint schema`'s `.\examples\...` spellings against the editor's `C:/...`, and `node:path` made the normaliser host-dependent | S34 / D071 |
  | — | Struct validation accepted extra fields | The validator checked the declared fields but not the key set, so a client could add `bonus = 999` to a `Purchase` and the handler would read an attacker's value. S30's step had confidently listed "an extra field" among rejected payloads and would have failed in Studio | S30 / D065 |
  | — | `remoteFolder` config was dead | The setting parsed, defaulted and validated — an invalid name was a hard error — and then nothing read it: remotes always landed in `MintRemotes`. The harness passed because it hardcoded the same default. The generated loader now calls `setFolderName` when the config differs, so the common case still emits no call | S26 / D063 |
  | — | `MINT1101` was unreachable | A remote parameter with no explicit bound silently took the default limit, and the warning meant to say so never fired: the resolved type cannot distinguish "unset" from "written as the default". `RemoteParam.limited` now records the difference | S26 / D062 |

- **Two doc bugs the round exposed**, both of which would have cost another pass: several steps invited a Command Bar read of module state (always a different instance — the rule is now stated once, above S26), and S37 told the owner to `Hud.Announce:Connect(...)` from a client `LocalScript`, where `Hud.Announce` is a facade *stub*, not a signal. Receiving is the class's own handler.
- **Known limitation, stated rather than hidden:** `rejected` counts on the server only see payloads the client sent. In a debug build the client validates first, so a bad payload is rejected before it leaves and the server's count stays 0; `rejected 1` requires a release build. Both are correct behaviour, and S38 now says which is which.

## Replication round 2 session A summary (2026-11-04)

- **Studio:** 0.745.0.7451137, Windows, **2 clients + server**, `ExpectedClients=2`.
- **Passed: 0 of the planned sections.** Every client-side step stalled: both clients
  reported the same error forever and never sent `Ready`, so the server waited on a
  check that could not start.
- **Four bugs, all invisible to the offline suite** because the Lune e2e requires the
  facades directly and starts the client runtime in an order that hides them. Each is
  now reproduced headlessly, fixed, and covered by a test with a firing negative
  control.

  | # | Bug | Symptom | Fix |
  |---|---|---|---|
  | 1 | A replica facade never registered its class | `Mint: unknown replication class key 1004962635; dropping the rest of the batch`, repeated every frame. `snapshot=false` forever, `Ready` never fired. **`1004962635` is `Enemy`** — the main class, not an edge case | The facade now calls `Replication.describe` at load; the client bootstrap eagerly requires **every** replicated facade from the IR before `start`; an unknown key is skipped (not fatal), warns once per key, and names the classes the client knows / D088 |
  | 2 | Class signals did not exist before the runtime started | `[mint startup] Startup handler ERROR EnemyView: …ClientCode.client.EnemyView:37: attempt to index nil with 'Connect'` at 0.000 s of the phase | Signals are created by `Replication.signals` when the facade is *required*: `Added`, `Removed`, one `<Field>Changed` each. Also fixed the debug proxy that returned nil for them / D088 |
  | 3 | The settle rule could never be satisfied under Studio throttling | `worst_frame_ms=31882` then `62092`; the healthy streak reset forever, the client never reported, the server waited indefinitely | Rule extracted to `ProbeSettle`: **0.5 s** hitch, minimum measured from **(snapshot done)**, criterion named every 10 s; client sends `Progress`, server prints which criterion blocked a client for >60 s / D087 |
  | 4 | `build=release debug=true` and `S41: SKIP … only in a debug build` | Both values on the `PROBE build=` line came from `Replication.isDebug()`, so the line could not disagree with itself — it documented the mismatch instead of catching it | `mint build` writes `out/shared/MintBuildInfo.luau`; the probe compares it with the runtime flag and prints `BUILD MISMATCH: …`. `--mode` does win over `mint.config` (verified), so the contradiction was a stale `out/` / D089 |

### Session A follow-up (2026-11-04): S40b, S42b, S43, build flag, S46

Reproduced headlessly first, on the real probes and the real generated `out/`, with two
mock clients and a virtual clock (`examples/combat/studio/session.test.luau`, gated by
`scripts/check-session.sh`). Every root cause below was reproduced there before it was
fixed. **This is not a Studio run.** The owner's next Session A is the verification.

**Root causes**

- **S40b and S42b (`removed=0 dangling=0`).** Two causes, both real:
  1. *Probe window (LocalScript).* The window was opened at Collect, but the server
     destroys the replicas before Collect. `removed` was counted from *after* the
     events, so the probe reported 0 for destroys that had happened. The window now
     opens at Prepare, before the server acts.
  2. *Runtime, debug builds only (D090).* Per-replica `Destroyed` never fired in a debug
     build. The DESTROY handler looked listeners up with `rawget` on the write-guard
     proxy, which has no such raw field. The class-level `Removed` fired correctly,
     which is why the probe showed `removed` counts with `destroyed=none`.
- **S43 (`client_readonly=no-replica`).** No replica was on the client when S43 wrote,
  so the write never reached the guard and the check measured nothing. S43 now creates
  the replica on the server in a `prepare` hook; each client waits for it before
  arming, for up to 30 s, and FAILs with the reason if it never arrives.
- **BUILD MISMATCH.** The probes read `Replication.isDebug()` at script load, which
  is before the bootstrap calls `setDebug(true)` and `Mint.start`. The server's
  load-time read was `isDebug=false` with `Mint.started=false`, and the client's read
  raced the bootstrap. Both sides now read after `Mint.started`, and again before the
  first check (`BUILD FLAG CHANGED` if it moved). A mismatch names its side
  (`side=client`, or `BUILD MISMATCH (server)`).
- **S46 units.** `mean_ms` and `worst_ms` are **wall-clock milliseconds between
  Heartbeats** (a frame's interval, which includes everything that frame did), not CPU
  time per frame. The client now measures an **idle baseline before the load starts**
  (in its Prepare hook), so the RESULT shows idle and loaded side by side. No per-apply
  timer was added, so the per-apply figure requested is not reported.

**What changed**

- `Replication.idOf(object)` (runtime): the server reads a victim's id before destroying
  it, so each destroy check has an *expected* id set.
- `ProbeProtocol` `prepare` hook: runs on the server before `Prepare`, and on each
  client before `Armed`.
- S40b, S42b: each client reports the ids it saw through `Destroyed` and `Removed`, and
  whether `getById` still resolves them. The server compares those with the expected
  ids. S43 judges `server_ok` on the **desync delta** over the check. Audits are printed
  as a delta too, but not judged: the auditor runs on a 5 s wall clock and this write is
  client-side, so an audit count cannot show it either way.
- S43 raise: the message is prefixed with the probe line (the guard raises at level 2),
  and the RESULT prints the top frame and the first frame outside `Replication.luau`.
  **The top frame is always the guard's metamethod** (`Replication.luau:851 __newindex`),
  because a metamethod is the frame that raises; no traceback level avoids it. The
  first frame outside the runtime is the probe line, and that is what S43 asserts.

**Expected next Session A (what the owner should see)**

```
[server] PROBE build=debug debug=true mint=0.1.0 ...
[PlayerN] PROBE client ready: ... build=debug debug=true ...   (no BUILD MISMATCH line)
RESULT S40b: PASS ... expected=<a,b> live=3 PlayerN removed=<a,b> destroyed=<a,b> dangling=none
RESULT S42b: PASS ... expected=<c> live=0 PlayerN removed=<c> destroyed=<c> dangling=none
RESULT S43:  PASS ... readonly=refused ... first_user_frame=...StudioProbe.client.luau:<line>
RESULT S46:  PASS ... idle(before load) frames=... mean_ms=... | under load ... (ms between Heartbeats)
```

No `RED ERROR` lines. If S40b or S42b still reports `destroyed=none` in debug, the
runtime fix is not in the build: rebuild and resync before reading anything else.

**Historical note from this headless follow-up:** the Studio run was not yet verified here; real frame timings (Lune's virtual clock
gives every frame 33.33 ms, so the Lune S46 numbers prove the plumbing, not the
performance); and rejoin behaviour beyond what S47 covers.

### Updated Session A recipe

1. `mint build examples/combat --mode debug` — **do this in the same shell and do not
   reuse an `out/` from an earlier session.**
2. Confirm the stamp before pressing Play:
   `grep 'mode =' examples/combat/out/shared/MintBuildInfo.luau` must say `debug`.
3. Set the attributes in Studio: `ExpectedClients=2`, `DisableSpawner=true`, `Only=""`,
   `CheckLimit=60`, `WaitReport=10`.
4. Press Play with **two clients**. The server's first line must be
   `PROBE build=debug debug=true mint=0.1.0 expected_clients=2 only=all`. If it says
   `release`, or says `debug=…` disagreeing with `mode=`, stop: you are on a stale
   build and every later line will be about the wrong tree. A `BUILD MISMATCH:` warning
   is the same problem, stated.
5. Watch one client's Output while it settles. Every 5 s it prints
   `PROBE client settling: … blocked_on=<criterion>`; the criterion must advance
   `snapshot` → `settle Ns/15s` → `healthy Ns/10s` → none. A client stuck on the same
   criterion for a minute is the thing to report, and the line names it.
6. **If a client never becomes ready:** the server prints
   `PROBE: client <name> connected Ns ago and has not sent Ready; blocked_on=… t=…s
   loaded=… mint=… snapshot=… reported=Ns_ago issues=[…]` after 60 s, once a minute.
   Copy that line — it names the criterion **and** the last three problems the client
   logged, which is usually the whole diagnosis. Do not wait longer than one repeat
   before reporting; the server will keep waiting forever by design.
7. If the client's log shows `unknown replication class key`, copy the line: it now
   lists `Known classes: …`, so the missing class is named directly instead of
   requiring an FNV lookup.

## Studio round 1 summary

- **Date:** 2026-11-06 (rounds closed across sessions; this file records the final state).
- **Studio:** 0.745.0.7451137. **VS Code:** 1.144.1. **Hosts:** Windows 10 22H2 and WSL Ubuntu.
- **Passed: 23 of 25 sections** — S01–S24 (S10 is closed as covered by S21 + S22, S14 is S23). **Two items remain open and both are optional/owner-only:** S25 (`if local` runtime, needs a Lune 0.11.1 or Studio run) and the pinned-version check below.
- **Bugs found by Studio verification and fixed:** each was found by a check in this file, reproduced headlessly, fixed, and covered by a regression test.

  | # | Bug | Symptom | Fix |
  |---|---|---|---|
  | A | Startup bootstrap | `Combat is ready` never printed; the bootstrap never ran the ready phase | S07 / D046 |
  | B | Release scheduler batch isolation | In release only, a scheduled Heartbeat never reached an instance (`Elapsed > 0` was `false`) because one erroring instance aborted the class batch | S24 / D047 |
  | C | Timer clock source | Timers drifted because deadlines accumulated frame `dt` instead of one absolute monotonic deadline | S19 / D049 |
  | D | Input phantom releases | A release was emitted for presses the plugin never saw (focus loss, rebind, `Cancel` with a `None` input) | S21 / D050 |
  | E | VS Code field colours | Colours vanished for members after a `signal`: the embedded Luau grammar left a `type_annotation` region open | S23 / D053 |
  | F, F2 | VS Code completion | `Damaged:Con` was missing in some positions (analysis used the saved file, and an incomplete buffer made `mint schema` fail); accepting it on the last line spliced the handler into the callback | S23 / D052, D053 |

- **Known Studio caveat — early-Play timing.** The first ~3 s after Play are unreliable: Heartbeat gaps of 1–2 s occur, and this affects plain `task.delay` too, not just Mint. Benchmarks and timer measurements therefore discard that window and settle for 5 s before measuring. Do not read S04/S19-style numbers taken immediately after Play.
- **Known caveat — vendor typing.** Unchanged Trove and SignalPlus report upstream analyzer warnings in Studio and luau-lsp. Those vendor files are not modified to silence them; matching the original copy's diagnostic count is the acceptance criterion (S16/S17).

## Priority checks

### S01 — `read` modifier: accepted and enforced by Studio's analyzer? (decides `useReadModifier`)

- Goal: `read` modifier: accepted and enforced by Studio's analyzer? (decides `useReadModifier`)
- Steps: Make a disposable copy of `examples/combat`, change its `mint.config` to `useReadModifier = true`, run `mint build <copy>` and sync its `default.project.json`. In a server Script paste:
  ```luau
  --!strict
  local Combatant = require(game:GetService("ReplicatedStorage").SharedContent.shared.Combatant)
  local unit = Combatant.new()
  unit.Health = 2 -- expected Studio type error for a read-only exported field
  unit:Destroy()
  ```
  Inspect Script Analysis both for this external assignment and the generated `Combatant.ApplyDamage`, which writes Health internally. Expect the external write to be rejected and the internal one accepted. The old standalone solver rejects `read` entirely; report Studio's behavior separately.
- Report: Studio version, solver behavior, output/errors, and whether enforcement matched. luau-lsp 1.70.1 new solver passes/enforces it; old solver rejects `read`.
- **Result (Studio 0.745.0.7451137): FAILED in Studio — `read keyword is illegal here`.** Studio's solver rejects the modifier outright, so `useReadModifier = true` produces code Studio cannot analyze. Decision D048: the option is permanently **off by default** and documented as unsupported for Roblox; emitted code keeps plain properties for read-only-from-outside members. No further Studio run is needed for this item.
- Status: **Passed (question answered: do not use `read`).**

### S02 — Strict analysis of generated modules in Studio (private fields hidden in exported types)

- Goal: Strict analysis of generated modules in Studio (private fields hidden in exported types)
- Steps: Copy `examples/combat` to a disposable directory. Add `private var Secret: number = 1` to its shared `Combatant.mint`, run `mint build <copy>`, and sync its Rojo project. Inspect `ReplicatedStorage.SharedContent.shared.Combatant` in Script Analysis: it should be strict without generated user-module type errors. Paste in a server Script:
  ```luau
  --!strict
  local Combatant = require(game:GetService("ReplicatedStorage").SharedContent.shared.Combatant)
  local unit = Combatant.new()
  print(unit.Health)
  print(unit.Secret) -- expected type error: private field absent from exported type
  unit:Destroy()
  ```
  Compare Studio's diagnostics for the public and private accesses; remove the deliberate error after the test.
- Report: Studio version, role, output/errors, and whether behavior matched the stated expectation.
- Status: **Passed** (Studio 0.745.0.7451137). Strict analysis of generated modules is clean in Studio: private fields stay hidden in the exported type and internal writes are accepted.

### S03 — RunService event sides and parameter signatures (all 7 exposed events on server and client; also try `Misprediction`/`Rollback` to decide whether to expose)

- Goal: RunService event sides and parameter signatures (all 7 exposed events on server and client; also try `Misprediction`/`Rollback` to decide whether to expose)
- Steps: Paste this in a server Script and separately in a LocalScript under StarterPlayerScripts. Run Play for 10 seconds and compare observed parameter counts/types and event availability with `docs/roblox-runservice-events.md`:
  ```luau
  local rs = game:GetService("RunService")
  local events = {"Heartbeat", "PreRender", "PreAnimation", "PreSimulation", "PostSimulation", "RenderStepped", "Stepped", "Misprediction", "Rollback"}
  local connections = {}
  for _, name in events do
      local ok, result = pcall(function()
          return rs[name]:Connect(function(...)
              if connections[name] == false then return end
              connections[name] = false
              local args = table.pack(...)
              local kinds = {}
              for i = 1, args.n do kinds[i] = typeof(args[i]) end
              print(name, args.n, table.concat(kinds, ","))
          end)
      end)
      print("connect", name, ok, result)
      if ok then connections[name] = result end
  end
  task.wait(10)
  ```
  Some prediction events may not fire without specific server-authority conditions; silence does not prove unavailability. Stop Play to disconnect.
- Report: Studio version, role, output/errors, and whether behavior matched the stated expectation.
- **Result (Studio 0.745.0.7451137):**
  - `Misprediction` **cannot be connected at all**: the connect fails with capability `PluginOrOpenCloud`. It must never be exposed; a user calling `on Misprediction()` would get a runtime error. It stays out of `data/events.json` exposure and the docs.
  - `Rollback` connects on **both** server and client, but was never observed firing (including under ordinary Play with movement). Not exposed: an event that never fires is indistinguishable from a bug and would mislead users. Revisit only if a reproduction shows it firing.
  - `RenderStepped` and `PreRender` connect **only on the client**, as documented. Connecting them from a server script errors.
  - Heartbeat, PreAnimation, PreSimulation, PostSimulation and Stepped connect on both sides with the documented parameter arity.
  - `RobloxGuiFocusedChanged` was not attempted (Roblox-internal security), and remains unexposed.
  - Decision: keep the current seven exposed events, keep Misprediction/Rollback unexposed, and record the capability detail in `docs/roblox-runservice-events.md`.
- Status: **Passed** (sides and exposure confirmed; both gated events stay gated).

### S04 — Scheduler: ordering, per-frame cost for 1k/10k/50k instances; debug vs release pcall strategy numbers (Script Profiler `<native>` check)

- Goal: Scheduler: ordering, per-frame cost for 1k/10k/50k instances; debug vs release pcall strategy numbers (Script Profiler `<native>` check)
- Steps: In a separate Studio test place, build/sync `examples/combat/default.project.json`, then paste `bench/studio/scheduler.server.luau` into a **server** Script and run Play. It temporarily replaces Services' RunService override, so do not run this in a production place.
- **Correct paths** — the Scheduler is *shared* code, so neither module is under `ServerCode` (an earlier version of these steps said `ServerScriptService.ServerCode.Mint`, which does not exist and made the script hang on `WaitForChild`):
  - `ReplicatedStorage.SharedContent.Mint.Services`
  - `ReplicatedStorage.SharedContent.Mint.Scheduler`
  - `ServerScriptService.ServerCode` contains only `Classes.luau`, `MintSchedule.luau` and `MintBootstrap.server.luau`; there is no `Mint` folder there.
  The script resolves every hop through a bounded `WaitForChild` (10 s) that errors with the **exact missing path** instead of yielding forever, and it waits 5 s after Play starts before measuring — the first ~3 s of a Play session have 1–2 s Heartbeat gaps, so a measurement taken there is meaningless (see S19).
- Record all six CSV rows; each should show one connection and a finite median ns/call. Repeat in interpreter and with `--!native` at the start of the benchmark and generated Scheduler modules; inspect Script Profiler for `<native>`. Compare ordering and cleanup separately using `tests/fixtures/schedule`; check the D023 Lune numbers only as a baseline, not a target.
- Report: Studio version, role, output/errors, and whether behavior matched the stated expectation. Paste the six rows and say whether `<native>` appeared.
- Status: **Passed** (Studio 0.745.0.7451137), server, after the 5 s settle, one RunService connection on every row. Median ns/instance/call:

  | Instances | interpreter (rel/dbg) | native on bench only | native on bench + Scheduler |
  | ---: | ---: | ---: | ---: |
  | 1,000 | 87.0 / 172.2 | 96.5 / 161.3 | 64.0 / 148.2 |
  | 10,000 | 92.4 / 178.1 | 98.1 / 170.2 | 69.0 / 155.3 |
  | 50,000 | 88.8 / 184.0 | 101.5 / 177.8 | 73.9 / 160.1 |

  `<native>` confirmed in the Script Profiler. **Conclusions:** per-instance cost is flat from 1k to 50k (no size-dependent overhead, so 50k is viable); release is ~2× faster than debug in Studio (validating the two pcall strategies); `--!native` on the **generated Scheduler** gives ~17–26% in release and ~13% in debug, while native on the bench script alone gives nothing (release actually regresses) because the time is in the dispatch loop. Full table, Lune comparison and the caveat that Lune overstates debug cost by ~3× are in D023. Note `Scheduler.remove` is the public drain API used by the bench (D023 area).
- Diagnosis of the round-1 failure ("Infinite yield possible" at Script line 8): the script waited on `ServerScriptService.ServerCode:WaitForChild("Mint")`, and `ServerCode` has no `Mint` child — only the server classes, schedule table and bootstrap. Nothing was wrong with the Scheduler; the bench never got to run it. Fixed, and `scripts/check-bench-paths.sh` now fails if any Studio bench script names a path the built tree does not produce.

### S05 — Benchmarks: constructor styles, inheritance flatten vs chain, private local functions (re-run the Lune benchmark scripts in Studio, interpreter and `--!native`)

- Goal: Benchmarks: constructor styles, inheritance flatten vs chain, private local functions (re-run the Lune benchmark scripts in Studio, interpreter and `--!native`)
- Steps: In a separate Studio test place, paste `bench/studio/features.server.luau` into a server Script and run Play. Record the eight median ns/op values for constructor literal/assign, chained/flattened lookup, private local, plain/guarded writes and tag lookup. Repeat after adding `--!native` as the first line and check Script Profiler for `<native>`; compare with `tools/lune run bench/features.luau` on the same machine. The guarded write and tag cases are microbenchmarks, not full signal-dispatch or gameplay measurements.
- Report: Studio version, role, output/errors, and whether behavior matched the stated expectation.
- Status: **Passed** (Studio 0.745.0.7451137). Eight medians collected in both interpreter and `--!native`, with `<native>` confirmed present in the Script Profiler. ns/op, interpreter / native / Lune: constructor literal 110.7/85.0/102.4; constructor assign 161.6/126.4/174.0; inheritance chained 81.8/72.2/96.4; flattened 47.6/37.5/41.9; private local 13.2/6.6/25.5; reactive plain write 8.9/7.3/6.5; reactive guarded write 24.3/8.6/8.6; HasTag lookup 6.9/2.9/3.1. Full table and what it supports recorded in D023. `--!native` is faster than the interpreter in every case; flattened inheritance beats chained in all three environments; literal construction beats assign. Lune is **not** a substitute for either Studio mode (faster in 5 of 8 cases, slower in 3).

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
- **Result (Studio 0.745.0.7451137):** direct requires of the Rojo-mapped shared modules did not race in normal Play, so **`clientWaitForChild` stays `false`** (its default, and what every fixture and example uses). The generated client bootstrap still waits for the shared root itself (bounded, D046), which covers the startup ordering without changing module require paths. No further Studio run needed unless a real project shows a race.
- Status: **Passed** (`clientWaitForChild = false` confirmed).

### S07 — Bootstrap scripts: startup phases, game-load waiting, `ReplicatedFirst` implications

- Goal: confirm startup phases run to completion on a real server and client, that nothing blocks forever, and that the debug trace locates a stall.
- Build and sync `tests/fixtures/startup` in **debug** mode (`mint build tests/fixtures/startup`), Rojo-sync `default.project.json`, enter Play (server + one client), and read the server Output. Each handler now prints a `[startup]` marker and debug builds print a `[mint startup]` trace.
- **Expected server output, in exactly this order** (timestamps/`0.000s` vary):
  ```
  [mint startup] startup begin
  [mint startup] PreStartup begin (1 handler)
  [mint startup] PreStartup handler start Alpha
  [startup] alpha-pre
  [mint startup] PreStartup handler end Alpha
  [mint startup] PreStartup end (0.000s)
  [mint startup] Startup begin (2 handlers)
  [mint startup] Startup handler start Beta
  [startup] beta-start
  [mint startup] Startup handler start Alpha
  [startup] alpha-startup
  [mint startup] Startup handler end Alpha
  [startup] beta-end
  [mint startup] Startup handler end Beta
  [mint startup] Startup end (0.020s)
  [mint startup] PostStartup begin (1 handler)
  [mint startup] PostStartup handler start Alpha
  [startup] alpha-post
  [mint startup] PostStartup handler end Alpha
  [mint startup] PostStartup end (0.000s)
  [mint startup] startup complete
  WARN Mint startup phase Startup is still running after 0.02s (waiting on: Beta)
  ```
  Ordering facts to confirm: `PreStartup` fully completes before `Startup` begins; `Beta` starts before `Alpha` (the `after Beta` clause); `Alpha`'s Startup handler **finishes while `Beta` is still yielding**, and `PostStartup` still waits for `beta-end`; the warning fires once because `startupWarnSeconds = 0.001` and `Beta` yields 0.02 s, and it **names the handler still blocking the phase** (`waiting on: Beta`) — that line is the fastest way to identify a stalled startup.
- The **server must never print or wait on `game.Loaded`**: a server started before any client joins must reach `startup complete`. The generated server bootstrap has no `game:IsLoaded()`/`game.Loaded` reference at all now; if startup stalls, the last `[mint startup]` line names the phase and handler.
- Client: the bootstrap checks `ReplicatedStorage.SharedContent` immediately and, only if it is absent, waits at most **5 s** before warning `Mint bootstrap: ReplicatedStorage.SharedContent missing after 5s; client modules will fail to load` instead of hanging. In a normal Play session the check succeeds with no output at all. Compare against a ReplicatedFirst diagnostic LocalScript that prints `game:IsLoaded()` before and after `game.Loaded:Wait()`; the Mint bootstrap no longer participates in that wait.
- Then build the same fixture in **release** mode and repeat: the `[startup]` handler markers must appear in the same order and there must be **no** `[mint startup]` trace lines (the trace is debug-only).
- Also confirm repeated manual `Mint.runPhases` after completion never reruns handlers, and that with `bootstrap = false` a manual `Mint.runPhases(5)` from a Script produces the same markers.
- Report: Studio version, role (Play solo vs server+client), the full server and client Output, whether the order matched the block above, and any warning text that differs.
- Status: **Passed** (Studio 0.745.0.7451137). Startup phases run to completion on server and client with the documented order and the debug `[mint startup]` trace; nothing waits on `game.Loaded`. Sandbox verification: Lune asserts the same order, the trace lines and absence of any game-load wait (`tests/fixtures/startup/run.luau`), and the Rust CLI test `bootstrap_startup_contract` pins the generated bootstrap text. **Re-run after the S07/S19 round confirmed it again:** the phases still complete in order with the debug trace, and the server still never waits on `game.Loaded`.

### S08 — `task.spawn`-based ready phase behavior with yielding `_ready`

- Goal: `task.spawn`-based ready phase behavior with yielding `_ready`
- Steps: Build/sync `tests/fixtures/lifecycle/default.project.json`. Paste in a server Script:
  ```luau
  local Slow = require(game:GetService("ReplicatedStorage").SharedContent.Slow)
  local slow = Slow.new()
  print("immediate", slow.done)
  task.wait(0.2)
  print("later", slow.done)
  slow:Destroy()
  local cancelled = Slow.new()
  cancelled:Destroy()
  task.wait(0.2)
  print("destroyed while ready was yielding")
  ```
  Expect immediate `false`, later `true`, and no post-destroy ready completion/error. Also run pooled cancellation in S20; report actual scheduling if it differs.
- Report: Studio version, role, output/errors, and whether behavior matched the stated expectation.
- Status: **Passed** (Studio 0.745.0.7451137). A yielding `_ready` does not block `Class.new`; the ready phase completes later and the instance is usable immediately.

### S09 — `.luaurc` in `out/` and Rojo: no stray Instances

- Goal: `.luaurc` in `out/` and Rojo: no stray Instances
- Steps: Run `mint build examples/combat`, then `rojo build examples/combat/default.project.json -o combat.rbxlx`. Open the place in Studio and inspect Explorer under `ReplicatedStorage.SharedContent`, `ServerScriptService.ServerCode`, and `StarterPlayer.StarterPlayerScripts.ClientCode`. No `.luaurc` or other configuration file should become a Roblox Instance. Inspect Script Analysis for the intended Luau strict diagnostics. Report any unexpected Instance paths or missing modules.
- Report: Studio version, role, output/errors, and whether behavior matched the stated expectation.
- Status: **Passed** (Studio 0.745.0.7451137). `.luaurc` in `out/` does not appear as an Instance and does not break the Rojo build.

### S10 — `Input` plugin on desktop/mobile/gamepad; `Component` plugin with tagged Instances (add/remove at runtime, destroy)

- Goal: `Input` plugin on desktop/mobile/gamepad; `Component` plugin with tagged Instances (add/remove at runtime, destroy)
- Steps: Run the exact desktop/mobile/gamepad Input procedure in S21 and the CollectionService add/remove/destroy procedure in S22. Report each device and behavior separately.
- Report: Studio version, role, output/errors, and whether behavior matched the stated expectation.
- Status: **Passed (= S21 + S22).** Closed as covered rather than re-run as its own session: the Input half passed on desktop, gamepad and the mobile emulator under S21, and the Component-with-tagged-instances half passed all three cases under S22, including removal while `_init` yields. No behaviour was left unverified by merging the two.

### S11 — Trove/SignalPlus behavior in Studio once vendor files are in

- Goal: Trove/SignalPlus behavior in Studio once vendor files are in
- Steps: Build/sync `tests/fixtures/signals/default.project.json`, then paste in a server Script:
  ```luau
  local root = game:GetService("ReplicatedStorage").SharedContent.Mint
  local Signal = require(root.Signal)
  local Maid = require(root.Maid)
  local signal, maid = Signal.new(), Maid.new()
  local count = 0
  maid:Add(signal:Connect(function(n) count += n end))
  signal:Fire(2); task.wait(); print("before clean", count)
  maid:Clean(); signal:Fire(3); task.wait(); print("after clean", count)
  signal:Destroy()
  ```
  Expect `2` both times; check actual module API if Studio reports a typing mismatch and report errors. Originals and licenses must remain unchanged.
- Report: Studio version, role, output/errors, and whether behavior matched the stated expectation.
- Status: **Passed** (Studio 0.745.0.7451137). Trove/SignalPlus behave correctly in Studio with the bundled vendor files.

### S12 — Stack traces: confirm Studio error lines match `.mint` lines for a deliberately failing method in each side; test `mint map` on a real traceback

- Goal: Stack traces: confirm Studio error lines match `.mint` lines for a deliberately failing method in each side; test `mint map` on a real traceback
- Steps: In a disposable copy of `examples/combat`, add `func TraceProbe() error("Mint trace probe") end` on three separate lines to both `Combatant.mint` and `CombatInput.mint`, and add the same method to `CombatService.mint`. Build and sync the copy. In a server Script call `require(game.ReplicatedStorage.SharedContent.shared.Combatant).new():TraceProbe()` and, in a separate server Script, call `require(game.ServerScriptService.ServerCode.server.CombatService).new():TraceProbe()`. In a LocalScript call `require(game.Players.LocalPlayer.PlayerScripts.ClientCode.client.CombatInput).new():TraceProbe()`. For each uncaught traceback, compare the Studio source line to its original `.mint` line, then run `mint map <copy>/out/<side>/<path>.luau:<line>` on the reported generated file/line. Report the exact traces and mapping results. Use separate scripts so one error does not stop the others.
- Report: Studio version, role, output/errors, and whether behavior matched the stated expectation.
- Status: **Passed** (Studio 0.745.0.7451137). Studio tracebacks point at the right `.mint` line and `mint map` resolves a real Roblox traceback.

### S13 — Unverified side-table entries in `data/sides.json`

- Goal: Unverified side-table entries in `data/sides.json`
- Steps: Compare entries marked `"verified": false` in `data/sides.json` with Studio. In a server Script and a StarterPlayerScripts LocalScript run `for _, name in {"RunService", "Players", "UserInputService", "ContextActionService", "ServerStorage", "ReplicatedStorage"} do local ok, service = pcall(game.GetService, game, name); print(name, ok, service) end`. Record each result separately and compare service *use*, not just successful `GetService`, with Roblox documentation and `docs/roblox-runservice-events.md`. For other entries, select a safe representative API and test it in the intended role; avoid privileged operations. Report Studio version, event/member, security failures and observations; a successful lookup alone does not verify an API's side.
- Report: Studio version, role, output/errors, and whether behavior matched the stated expectation.
- Status: **Passed, with a scope caveat** (Studio 0.745.0.7451137). `game:GetService(name)` succeeded on **both** a server Script and a client LocalScript for `RunService`, `Players`, `UserInputService`, `ContextActionService`, `ServerStorage` and `ReplicatedStorage`. On the client, `ServerStorage` exists but **its children are not replicated**.
- **What this does and does not verify.** It verifies *lookup* on both sides and confirms the six asserted `sides` entries. It does **not** verify *usability* on a side: a client can fetch `ServerStorage` and still be unable to use it, which is exactly what the non-replicated children show. The record was therefore updated conservatively — `verified: true` is set **only** for those six, each carrying a note stating precisely what was shown, and `ServerStorage`'s note says lookup only. The remaining **338** service entries stay `verified: false`.
- All of this is generator-owned: the flags and notes live in `scripts/gen-data.py` and `data/sides.json` is regenerated, never hand-edited (deterministic; re-running produces no further diff). `verified` is documentation-only — the compiler reads only `sides` — so no behaviour changed.
- **Still unverified:** 338 of 344 service entries, i.e. everything except those six. Any of them that Mint later auto-imports or annotates would need its own evidence before being marked, and nothing here establishes script *security* (D007), only side availability for these six.

### S14 — VS Code extension manual checklist (install VSIX, highlighting, diagnostics, snippets, semantic tokens)

- Goal: VS Code extension manual checklist (install VSIX, highlighting, diagnostics, snippets, semantic tokens)
- Steps: Follow the complete VS Code owner-machine procedure in S23, including install, syntax, tasks, diagnostics, completion, semantic tokens, definitions and mapping.
- Report: Studio version, role, output/errors, and whether behavior matched the stated expectation.
- Status: **Passed (= S23).** Verified through the S23 owner procedure on VS Code 1.144.1: install, highlighting, snippets, tasks, diagnostics (including clearing), completion, semantic tokens, definitions and mapping all behaved as specified, and stayed correct with the Luau Language Server enabled (D053).

## OPEN (optional, owner-only): verify pinned versions locally

**This is the only other open item besides S25.** The owner accepted the sandbox fallback versions (Rust 1.97.0, Lune 0.10.5, Rojo 7.7.0); this does not block implementation or any shipped behaviour. On an unrestricted local machine, install Rust/cargo 1.99.1, luau-lsp 1.70.1, Lune 0.11.1 and Rojo 7.7.1. Run:

```sh
rustc --version
cargo --version
luau-lsp --version
lune --version
rojo --version
scripts/check-all.sh
```

Report any version that differs from the pinned set and any failure it causes. Pinned versions live in `README.md` (root) and in `docs/GETTING_STARTED.md`.

Report the versions and failures, if any. Do not copy the sandbox's generated `.cargo/config.toml` or Git-source vendor tree into the local checkout. If `.cargo/` exists locally (or `check-all.sh` warns that the sandbox vendor override is active), delete `.cargo/` — the committed `Cargo.lock` resolves from crates.io. Generating that override now requires explicit `MINT_SANDBOX_OFFLINE=1` (D045).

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
- Status: **Passed** (Studio 0.745.0.7451137). Lazy registry requires on first `__index` without errors in Studio.

### S16 — Trove typing and generated Maid cleanup

- Build the lifecycle/combat example with Maid usage and open the generated modules in Studio's current analyzer. Check whether unchanged Trove `Once` reports an error and whether the protected Maid API typechecks at use sites.
- Destroy a derived object whose parent registered cleanup; confirm child then parent hooks run before Trove cleanup and a second Destroy does nothing. Report Studio version, solver behavior and exact diagnostics/output.
- Status: **Passed** (Studio 0.745.0.7451137). Unchanged Trove shows **no errors** in Studio's analyzer, and the generated Maid cleanup works: child then parent hooks run before Trove cleanup and a second `Destroy` does nothing. No vendor changes; the bundled Trove source stays as shipped.
- Note: this closes the Studio half of D018's open question for Trove. The luau-lsp workaround for SignalPlus (D018/D021) is still needed for the sandbox analyzer, which reports the upstream generic errors that Studio's analyzer does not.

### S17 — SignalPlus typing and scheduling

- In Studio, analyze the unchanged bundled SignalPlus and a typed `Signal<number>` Connect/Fire use; compare diagnostics at vendor lines 69, 73, 97 and 107 with D018.
- Confirm Connect, Once, Fire and Destroy behavior and whether Deferred ModuleScript attribute changes callback timing as expected. Report Studio version, output and diagnostics.
- Status: **Passed** (Studio 0.745.0.7451137). Unchanged SignalPlus shows **no errors** in Studio and **16 warnings**, identical to the original Packages copy of the library. Connect, Once, Fire and Destroy behave correctly. The 16 warnings come from vendor code, not from Mint output.
- This matches D018's expectation: the upstream generic/return typing is the library's own, so the counts must equal what the untouched Packages copy reports — and they do. **Do not modify the vendor files** to silence them; the line-specific downgrade in `mint check` (D018/D021) exists precisely so unchanged vendor source can stay unmodified.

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
- Status: **Passed** (Studio 0.745.0.7451137). Static, dynamic and tracked tags behave as specified in Studio.
### S19 — Built-in timer, spring and tween helpers

**Status: PASSED** (Studio 0.745.0.7451137). Spring and TweenHelper passed immediately; the Timer's apparent failure turned out to be the measurement environment, not the timer (details below). The Timer rewrite (D049) stands and needs no further change.

> **Measurement note:** timing in the first ~3 s after Play starts is unreliable in Studio, including `task.delay`; wait before measuring. A short-delay measurement taken during startup says nothing about the timer: let Play settle ~3 s, *then* create the timer. This applies to S19 and to any future timing item.

What happened: round 1 measured `Timer.after(0.5, …)` at `0.417, 2.306, 2.244, 2.149 and 2.107 s` over five Play runs and the Timer was opened as a bug. A **control test** then settled it — a plain `task.delay(0.5, …)` fired at **1.95–2.34 s** in the same first seconds of Play, on the same machine. Studio's **Heartbeat gaps run 1–2 s while the session is starting**, so every frame-driven and callback-scheduled timing suffers, including Roblox's own `task.delay`. Once the engine settles, the Mint Timer fires at **`0.503`–`0.549 s`, never below `0.500`** — lateness of 3–49 ms, one to three 60 Hz frames, exactly the residual frame pacing and nothing more.

The rewrite was still worth making and is kept: the old timer subtracted frame `dt` from a running total and fired when that total reached zero, trusting a delta that can disagree with real elapsed time, and its original `0.417 s` run fired *early* — impossible for a timer that compares against a monotonic clock. It now stores an absolute due time on one clock (`os.clock`) and fires on the first frame at or after it.

**Re-run this exact check, five times, in a debug build:**

1. `mint build tests/fixtures/builtins` (debug is the fixture's config), Rojo-sync `tests/fixtures/builtins/default.project.json`.
2. Paste into a server Script and press Play:
   ```luau
   local root = game:GetService("ReplicatedStorage"):WaitForChild("SharedContent")
   local Helpers = require(root.Helpers)
   local instance = Helpers.new()
   local t0 = os.clock()
   local handle = instance:Schedule(function()
       print(string.format("timer fired %.3f", os.clock() - t0))
   end)
   task.wait(3)
   handle:Cancel(); instance:Destroy()
   ```
3. **Expected: `timer fired` exactly once per run, never below `0.500`, and within a frame or two above it (~`0.500`–`0.550` once Play has settled).** Repeat five times. Measured inside the first ~3 s of Play you may instead see 1–2 s delays from Heartbeat starvation — `task.delay` shows the same thing, so that is the environment, not the timer; let the engine settle and measure again. A value below `0.500` at any point is still a hard failure — report it with the trace below.
4. Debug builds print a `[mint timer]` trace the first time any debug class imports Timer (release prints none):
   ```
   [mint timer] create  requested=0.500s  due=12345.678  current=12345.178
   [mint timer] fire    requested=0.500s  elapsed=0.517s  late=0.017s
   [mint timer] cancel  requested=0.500s  current=12678.001
   ```
   `late = elapsed - requested` is how far past the deadline the first eligible frame was; once Play has settled it is a few frames at most (3–49 ms measured at 60 Hz; a dropped frame shows up directly). A large `late` means frames were not ticking (see S04/S07) rather than a timer bug.
5. Also confirm the rest of the helper behaviour is unchanged: `Timer.every(0.5, …)` fires once per 0.5 s (at most once per frame, no burst after a hitch), `handle:Cancel()` before it fires prints a `[mint timer] cancel` line and never runs the callback, a timer created *inside* a callback starts its own countdown, and a nested `Timer.after(0, …)` runs on the next frame.
6. Spring and TweenHelper: `spring.Position` near 1 after 120 steps of `1/120`, and `part.Transparency` 1 after `TweenInfo.new(0.2)`; both already passed and should be unchanged.
7. Inspect the generated module for analyzer errors; both solvers pass in CI.

- Status: **Passed** (Studio 0.745.0.7451137). Settled-state delays `0.503`–`0.549 s`, never below `0.500`; spring `Position` ≈ 1 and `TweenHelper` transparency 1 unchanged; both analyzer solvers clean. The first-seconds discrepancies were reproduced with plain `task.delay(0.5)` at 1.95–2.34 s, so they were Studio scheduling during startup, not the Mint Timer. Headless coverage stays `tests/runtime/timer_clock.test.luau` (9 fake-clock cases, the ninth modelling exactly this starved-Heartbeat startup: frames 1.95 s apart must still fire the callback once, never early, and the timer must behave normally once the scheduler settles) and `tests/runtime/timer_fidelity.test.luau` (engine-like jitter, a 0.4 s hitch, and a frame `dt` scaled independently of the clock); both fail on the previous `Timer`. No further action.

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
- Status: **Passed** (Studio 0.745.0.7451137). Pooled lifecycle: reuse, prewarm, cleanup and destroy warnings behave as specified in Studio.

### S21 — Input actions across desktop, touch and gamepad

**Round 1 (0.745.0.7451137) failed — phantom releases.** Binding worked (3 bindings, then 1 after rebind; touch button nil on desktop/gamepad and `ContextActionButton` on the mobile emulator; W worked after rebind), but immediately after `Configure`, before any input, `Jump` fired `false` many times with `input = Enum.UserInputType.None` (16 on desktop and gamepad, 8 on the mobile emulator), plus one on each rebind and unbind/clear. Presses/Releases ended at 14/29 desktop, 9/17 mobile, 8/24 gamepad. Cause and fix in D050.


**Fix (D050).** Each action tracks whether it is pressed and emits a release only for a press it actually observed; a `Cancel` with no press behind it (unbind, focus loss, a `None` input) emits nothing, `Cancel` while pressed emits exactly one release, rebind/unbind/clear while pressed emit at most one release, a second `Begin` while held closes the first press, and duplicate `End`/`Cancel` cannot emit twice. Debug builds print `[mint input] handler|release|ignore …`; release builds print nothing.


**Steps as re-run (kept for future regressions):**

1. `mint build tests/fixtures/input --mode debug` and Rojo-sync `tests/fixtures/input/default.project.json`.
2. Paste this **LocalScript** under StarterPlayerScripts:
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
   print("final", controller.Presses, controller.Releases)
   controller:Destroy(); Input.unbind("Jump"); Input.clear()
   ```
3. **Expect:** no `Jump false` line at all before the first real press. `bindings 3` and `touch button` nil on desktop/gamepad, `ContextActionButton` on the mobile emulator; `rebound 1`. **`counts` and `final` must have `Presses == Releases` on every device** (round 1 was 14/29, 9/17, 8/24). No line may print `input` as `None`. If a device reports an off-by-one, copy the `[mint input]` lines — each `release`/`ignore` names its reason (`rebind`, `unbind`, `clear`, `rebegin`, `not-pressed`).
4. Run desktop, gamepad and the mobile emulator. Report the Studio version, the three `counts`/`final` pairs, and any `[mint input]` line whose reason is not `not-pressed`.

**Headless verification:** `tests/runtime/input_actions.test.luau` mocks ContextActionService (including its habit of delivering `Cancel` with a `None` input on unbind) and asserts binding emits nothing, unpressed `Cancel` is silent, pressed `Cancel` emits one pair, rebind/unbind/clear while pressed emit at most one release, duplicate releases are ignored, two held keys stay paired, and the trace gate is off by default. It fails on the previous plugin at its first release-without-press assertion. `tests/fixtures/input/run.luau` drives the generated controller through 16 spurious cancels and asserts `Presses == Releases` throughout; `scripts/check-input.sh` runs it in both modes, both solvers, and against the golden file.
- Status: **Passed** (Studio 0.745.0.7451137) on **desktop, gamepad and the mobile emulator**. **Presses == Releases everywhere** — desktop `6/6` then `10/10`, mobile `5/5` then `8/8`, gamepad `3/3` — with the spurious `Cancel(UserInputType.None)` events suppressed, `bindings` `3` then `1` after the rebind, and the touch button nil on desktop/gamepad and `ContextActionButton` on the mobile emulator. Round 1 had ended at 14/29, 9/17 and 8/24.
- The fix (D050): an action emits a release only for a press it actually observed, so unbind, focus change and `None`-input engine cancels can no longer invent one. Headless regression coverage: `tests/runtime/input_actions.test.luau`, `tests/fixtures/input/run.luau` and the `s21_sim.luau` replay — all three fail on the previous plugin.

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
- Expect `attached true true`, `removed true true`, `readded true`, and `destroying true`. Report Studio version, output, diagnostics, and observed replication behavior on server/client.
- **Where MINT0420 actually comes from (answered after the owner's round-1 probe).** MINT0420 is a **build-time static warning about the `.mint` source**, not a runtime signal and not a tag-removal detector. It fires when the compiler's token scan of `_init` finds a literal `task.wait(...)` or `:<Something>Wait(...)` in its body, whether or not that line ever executes. In this fixture that line is `if instance:GetAttribute("DelayInit") then task.wait(0.03) end`, so **every** `mint build` and `mint check` of `tests/fixtures/component` prints it — the owner's build output already contained it. Nothing about `AddTag`/`RemoveTag` can add or suppress it.
  - The owner's probe (`AddTag`, `task.wait(0.015)`, `RemoveTag`, `task.wait(2)`) therefore could not have produced a warning in the Output window: the warning was emitted by the build, before Play, not by the running game. The result being correct is the expected outcome — the runtime already handles the race, and the fixture asserts it headlessly (`tests/fixtures/component/run.luau`, the `delayed` case: `RemoveTag` fires while `_init` is suspended, and the component must end up destroyed and cleaned).
  - **To see the runtime race in Studio**, the `DelayInit` attribute must be set on the instance *before* the tag is added, because the fixture's `_init` only yields when that attribute is present:
    ```luau
    local part = Instance.new("Part"); part.Name = "RaceProbe"; part.Parent = workspace
    part:SetAttribute("DelayInit", true)
    CollectionService:AddTag(part, "Enemy")
    task.wait(0.005) -- shorter than the 0.03 s _init yield
    CollectionService:RemoveTag(part, "Enemy")
    task.wait(0.2)
    print("raced", Components.get(Enemy, part) == nil, part:GetAttribute("Cleaned"))
    ```
    Expect `raced true true`: no live component, and the instance is marked cleaned. An `raced false …` means the yielding `_init` resumed and adopted an instance whose tag had already gone.
  - `scripts/check-component.sh` now pins the warning (`grep -q MINT0420` on the check log) so a silent regression cannot make this expectation unreproducible, and fails if the fixture's `task.wait` is removed.
- Status: **Passed** (Studio 0.745.0.7451137), all three cases: a tagged instance present before startup, one added afterwards, and removal while an `_init` is yielding. `attached true true`, `removed true true`, `readded true` and `destroying true` all matched, and the race case reported `raced true true` — no live component and the instance marked `Cleaned`. The MINT0420 question is settled above and was never a runtime signal: the warning is emitted by `mint build`/`mint check` at compile time.

### S23 — VS Code extension (owner machine)

- Goal: Verify the actual VS Code UI and VSIX installation, which are not available in this sandbox.
- From the repository root run `cd extension && npm ci && npm test && npm run package`; install `extension/mint-language-0.1.0.vsix` using **Extensions: Install from VSIX**. Ensure the pinned `mint` and `rojo` executables are on PATH or set `mint.executablePath` / `mint.rojoPath` in VS Code settings.
- Open `tests/fixtures/signals` as a workspace. Verify `.mint` file association, Luau/Mint highlighting, comment/bracket indentation and the class/func/signal/on/enum/struct/match snippets. Trigger **Mint: Build**, **Mint: Watch**, and **Mint: Check**; introduce a syntax error, save, and confirm the Problems entry points to the right Mint line/column and clears after fixing. Include a line containing an emoji before the error to verify UTF-16 positioning.
- In a class with `signal Damaged(amount: number)`, type `Damaged:Con` inside a function and accept **Connect → _onDamaged**. Confirm it inserts a callback and appends `private func _onDamaged(amount: number)` with a blank body line, then save/build it. Verify fields use semantic property colors while locals do not; ctrl/cmd-click a named class, enum and struct reference.
- Build `tests/fixtures/input`, then invoke **Mint: Map Roblox Error** with `StarterPlayer.StarterPlayerScripts.ClientCode.Controller:7` and confirm the editor opens the corresponding `.mint` source; also try a generated file path with a column and an ambiguous Roblox path. Save schema changes and verify suggestions/navigation refresh. Test Windows paths if available.
- Report VS Code and OS versions, installed VSIX size, each result, exact error messages and whether the external Luau grammar was installed.
- **Round 6 (owner-reported, VS Code 1.144.1 on WSL).** Verified on the owner's machine and now **Passed**: syntax highlighting, snippets, commands, diagnostics including clearing, go-to-definition, semantic colors for fields, **Mint: Map Roblox Error**, and schema refresh. Two defects remained and are **fixed in this round; re-verify with the steps below**:
  - **BUG E — field colors vanished after a `signal`.** Reported shape: `var State: …`, then `signal Hit(amount: number)`, then `var Elapsed: …` leaves `Elapsed` (and every later line) uncolored. The compiler was never at fault: `mint schema` reports every member for all 5040 orderings of the seven member kinds, and the strict parser has always accepted members in any order, contrary to the "signals must be last" assumption. The cause was in the extension's own token walker: while scanning a parameter list it only stopped at a closing `)` that never came while the file was being typed, so the scan ran to the end of the buffer and registered every following name as a shadowed local — which suppresses its color. Any half-typed `func` line, or an unterminated string, hid the rest of the file the same way. The scan now ends at the end of the declaration line, and unterminated strings stop at the newline. Member order is free and is covered by tests for every member kind (`var`, inferred `var`, `private var`, `reactive var`, `static var`, `signal`, `func`, `private func`, `static func`, `on`) in exhaustive and seeded-shuffled orders.
  - **BUG F — `Damaged:Con` completion was inconsistent.** Not a position problem either. The extension analyzed the **file on disk**, so a brand-new unsaved file had no schema at all, and every other case depended on whether the last save had compiled: the completion is typed into a line that is by definition incomplete, so `mint schema <file>` failed, the provider received no schema and returned an empty list. Completion is now driven by the live buffer: `mint schema <file> --stdin --tolerant` (new flags, see `extension/README.md`) reads the text over stdin and, when the strict parser rejects the half-written line, still returns the members it can index. The `provideCompletionItems` guard that refused to answer at the last line of the file was also removed, and the item's filter text now matches the typed `Con` prefix. Covered by tests for all reported positions: bottom of the class, after an `on ...()` handler, brand-new unsaved file, signal declared after the function that uses it, bare `:`, full `:Connect`, and `self.` form.
  - **External Luau grammar dependency:** it is a *recommendation*, not a requirement — `extensionRecommendations` lists `JohnnyMorganz.luau-lsp`, and `extensionDependencies`/`extensionPack` stay empty on purpose so a missing Luau extension can never block activation. Without it VS Code silently ignores `"include": "source.luau"` and highlighting falls back to the bundled `#luau-minimal` grammar (comments, strings, Mint keywords, numbers, core Luau types); diagnostics, completion, definitions and semantic colors are unaffected because they come from `mint schema`. Documented in `extension/README.md`.
- **Re-run in VS Code (exact steps):**
  1. `cd extension && npm ci && npm test && npm run package`, then **Extensions: Install from VSIX** for `extension/mint-language-0.1.0.vsix` and **Developer: Reload Window**.
  2. **BUG E:** in a class body, write a `var`, then a `signal`, then another `var`, e.g. `var State: number = 1`, `signal Hit(amount: number)`, `var Elapsed: number = 0`. All three members must be property-colored, including the ones after the signal. Repeat with the signal first and last, and with a `func`/`on` handler in between.
  3. **BUG F:** with `signal Damaged(amount: number)` declared, type `Damaged:Con` and accept **Connect → _onDamaged** in each of these places: the middle of a function, the very bottom of the class, directly after an `on Heartbeat(dt) … end` handler, and in a brand-new file you have never saved. Each must offer and insert the callback plus `private func _onDamaged(amount: number)`.
  4. Confirm nothing regressed for the items already passed above, then report VS Code version, which of steps 2–3 passed, and whether `JohnnyMorganz.luau-lsp` is installed.
  5. Optional but useful if completion ever goes quiet across a whole project: break `mint.config` on purpose (e.g. `defaultSide = nonsense`) and confirm `Damaged:Con` still completes and fields still colour. `mint check` must still report the config error — only the editor degrades.
- **Round 7 (owner-reported, VS Code 1.144.1 on WSL, new VSIX, `JohnnyMorganz.luau-lsp` installed).** BUG F's completion now appears in every position. Two further defects were reported and are fixed:
  - **BUG F2 — accepting the completion on the last line spliced the document.** With `Damaged:Con` typed on the final line of the file, the handler stub landed in the middle of the callback (`private func _onDamaged…` followed by `nect(function(amount)…`). Both edits were applied against the same document and, at end of file, the handler's append point and the replaced `Con` were the same offset — VS Code validates a position past the last line by clamping it onto the last line, so the two edits collided. `planConnect` now folds them into one replacement in exactly that case; everywhere else they stay separate edits. Covered for a trailing newline, no trailing newline, CRLF, a cursor inside the last member, and mid-file, each asserting the resulting document compiles (`mint schema`), the callback is formatted at the cursor, and the private func is the last member.
  - **BUG E root cause — the Luau Language Server was not the culprit; our embedded Luau grammar was.** luau-lsp's `documentSelector` is `{language: luau}`/`{language: lua}` only and it declares no file associations, so it never attaches to a `.mint` document; it still checks `out/*.luau`. What the owner saw was `source.luau` (embedded by Mint's own grammar, and supplied by the Luau extension) opening a `type_annotation` region on a bare `:` in `signal Damaged(amount: number)`, which never closed, so every following declaration tokenized as `variable.other.readwrite.luau`. Member declarations are now whole-line regions that close the pending annotation at the newline. **No setting is required and the Luau extension must not be disabled.** See D053.
- **Re-run in VS Code (round 7):**
  1. Rebuild and reinstall: `cd extension && npm ci && npm test && npm run package`, then **Extensions: Install from VSIX** and **Developer: Reload Window**.
  2. **BUG F2:** put the cursor on the very last line of the file (no newline after it) inside a `func`, type `Damaged:Con`, and accept the item. The result must be one `Damaged:Connect(function(amount) … end)` at the cursor and `private func _onDamaged(amount: number)` after the last member — nothing spliced in between. Repeat with a trailing newline and with CRLF line endings, and save + `mint check` the result.
  3. **BUG E:** leave `luau-lsp` **enabled**. In `CombatInput.mint`, confirm `var`, `func` and `on` are the Mint keyword colour and that the members *after* `signal Damaged(amount: number)` are coloured normally. Run **Developer: Inspect Editor Tokens and Scopes** on `var` and confirm the scope stack contains `keyword.control.mint` (and `meta.declaration.mint`) with no `variable.other.readwrite.luau`.
  4. If any token still looks wrong, send the Inspect panel contents using the format in `extension/README.md` under "Reporting a colouring problem".
- Status: **Passed** (VS Code 1.144.1, Windows 10 22H2 and WSL Ubuntu). Round 6 verified highlighting, snippets, commands, diagnostics including clearing, go-to-definition, semantic field colors, Map Roblox Error and schema refresh. Round 7 re-ran BUG E and BUG F2 on a rebuilt VSIX **with `JohnnyMorganz.luau-lsp` installed and enabled** and both passed: field colours no longer stop after a `signal`, and accepting `Damaged:Con` on the last line of the file produces a correctly nested callback with the private handler after the last member. The earlier failures were Mint's own embedded-grammar and completion-edit bugs, not the Luau server (D053).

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
- **Re-run after round 1 (D046/D047).** Round 1 found `Combat is ready` never printed (S07 fixed the bootstrap) and, in **release only**, `unit.Elapsed > 0` printing `false` while debug printed `true`. Repeat the whole script in **both** `mint build examples/combat --mode debug` and `--mode release`, and report both outputs:
  - Expect `Combat is ready` exactly once per server session in both modes. If it is missing, debug mode now prints which phase and handler stalled; copy those `[mint startup]` lines verbatim.
  - Expect `unit 75 fighting true 1` in both modes specifically the third value (`Elapsed > 0`). It must be `true` in release as well; a `false` there means a scheduled Heartbeat did not reach the instance, and the release scheduler now keeps healthy instances running even if one instance errors (it warns once per bad instance instead of aborting the class batch).
  - Then create and destroy a few units and repeat the tick check on a **reused** pooled instance (`local again = Combatant.new(); again:Enrage(); task.wait(0.2); print("reused", again.Elapsed > 0)`) in release; expect `true`.
  - Expect `cleaned 0` and `reset 100 waiting`, as before.
- The same two checks are automated headlessly: `examples/combat/run.luau` (run by `scripts/check-examples.sh` for both modes) now asserts `Elapsed` advances over simulated Heartbeat frames and after pooled reuse.
- Status: **Passed** (Studio 0.745.0.7451137), and **confirmed again in the S24 re-run**: both `--mode debug` and `--mode release` print `Combat is ready` once, `unit 75 fighting true 1` has `Elapsed > 0` true in **both** modes (the round-1 release-only failure is fixed), the reused pooled instance ticks (`reused true`), and `cleaned 0` / `reset 100 waiting` match. Combat example runs end to end: server/client startup, pooled lifecycle, signals, scheduler, tracked tags and Input plugin.

### S25 — `if local` runtime support (D045)

- Goal: the published full-moon 3.0.0 and luau-lsp 1.70.1 accept `if local`, and Mint resolves its bindings, but executing the generated code needs a Luau runtime with the feature. The sandbox's fallback Lune 0.10.5 rejects it ("Expected identifier when parsing expression, got 'local'"); pinned Lune 0.11.1 and Studio are unverified.
- Build a tiny class locally (class `Probe`, `var hp := 100`, a `func Describe(candidate: number?): string` using `if local value = candidate then hp += value ... elseif const fallback = hp then ... end`, and a `func Pick(candidate: number?): number` returning `if local value = candidate then value else hp`). Confirm the generated `.luau` rewrites `hp` to `self.hp` everywhere except through the bound locals, `mint check` is clean, and then:
  - Lune 0.11.1: run a script that requires the built class and prints `Describe(5)`, `Describe(nil)`, `Pick(nil)`, `Pick(7)`; expected values follow the bindings (`hp` becomes 105).
  - Studio: sync the output with Rojo, require it in a server Script, and print the same four results in Play mode.
- Report Lune/Studio versions and exact output. If Lune 0.11.1 still rejects the syntax, record the version that adds it and treat if-local bodies as Roblox-only until then (compile/analyzer behavior is unaffected).
- Status: **OPEN — optional, owner-only.** Compile and both-solver analysis are verified in the sandbox; the runtime half has not been run. It unblocks nothing shipped (compile and analyzer behaviour are unaffected) and is only needed before relying on `if local` bodies at runtime.

---

---

## Replication round (R7)

These cover `plugins = replication` and `@remote`. Everything except the steps
marked **Studio** is already automated: `scripts/check-replication.sh` builds
`examples/shop`, analyzes every generated file under both solvers and runs the
Lune harness, and `cargo test -p mint-core` covers the rules and goldens. What
is left is the parts only a real engine can answer: replication actually
reaching a second client, Studio's own analyzer on generated code, and the
editor experience.

Prepare once, from the repository root:

```fish
cargo build -p mint-cli
fish_add_path (pwd)/target/debug
mint doctor examples/shop
mint build examples/shop
mint check examples/shop
rojo build examples/shop/default.project.json -o shop.rbxlx
```

`examples/shop` has a `@server` `Shop` (`Buy` event, `GetPrice` request,
`Greet`) and a `@client` `Hud` (`ShowMessage` to one player, `Announce` to all,
`AnnounceExcept` to all but one), plus shared `Purchase`/`Receipt` structs and
an `ItemSlot` enum.

> **Never read runtime state from the Command Bar.** The Command Bar runs in its
> own Lua VM with its own `require` cache, so `require(...Mint.Net).isDebug()`
> there answers for a *different* `Net` than the one the bootstrap configured —
> it printed `false` in a confirmed debug build (round 3), and a Command Bar
> `require` of `Shop` printed revenue `0` in round 1 (BUG H). Every step that
> inspects state — `isDebug()`, `Net.dump()`, a class's statics, `Violation` —
> must run from a **`Script`** on the server or a **`LocalScript`** on the
> client. Listing instances is safe from the Command Bar; asking a module what it
> currently thinks is not.

### S26 — Studio loads the generated remotes

- **Status: PASSED** (Studio 0.745.0.7451137, debug build). All six remotes were
  present on both sides, including the three `Hud.*` declared on the server.

- Goal: `MintRemotes.load()` runs on both sides and every remote exists.
- Open `shop.rbxlx` and press Play. **Listing instances is the one thing that is
  safe from the Command Bar** — it reads the DataModel, not a module's state, so
  the Command Bar's separate VM does not matter here. (Asking a module a question
  from the Command Bar *is* unsafe; see the note above S26.) From the server
  Command Bar:

  ```lua
  local folder = game:GetService("ReplicatedStorage"):FindFirstChild("MintRemotes")
  print(folder, folder and #folder:GetChildren())
  for _, child in folder:GetChildren() do print(child.Name, child.ClassName) end
  ```

  For the client half, use a **LocalScript** under `StarterPlayerScripts` — the
  client Command Bar works for listing too, but a LocalScript also proves the
  tree is there for real client code:

  ```lua
  local folder = game:GetService("ReplicatedStorage"):WaitForChild("MintRemotes", 5)
  print("client sees", folder and #folder:GetChildren())
  for _, child in folder:GetChildren() do print(child.Name, child.ClassName) end
  ```
- Expect the folder on **both** the server and the client, with six children:
  `Shop.Buy`, `Shop.Greet` (RemoteEvents), `Shop.GetPrice` (RemoteFunction),
  `Hud.ShowMessage`, `Hud.Announce` and `Hud.AnnounceExcept` (RemoteEvents).
  The three `Shop.*` are client-to-server and are created by `Net.handle` on the
  server. The three `Hud.*` are server-to-client, so their handlers live on the
  client; they exist on the **server** only because the client facade declares
  them (`Net.declare`) and the server loader requires that facade.
- Report the printed list and whether the client sees the same names. A missing
  `Hud.*` on the server means `Net.declare` did not run; a client missing any of
  them means replication had not caught up when you looked (re-check after
  `task.wait(2)`).

### S27 — client to server event

- **Status: PASSED** (Studio 0.745.0.7451137). The handler ran exactly once with
  the engine-supplied player, and revenue read `25` from a server `Script`. The
  earlier `0` was the Command Bar's separate VM (BUG H), not the handler.
- Goal: `Shop.Buy` arrives with the player the engine supplied.
- In a **LocalScript** under `StarterPlayerScripts` (**not** the client Command
  Bar — a `require` there resolves in a different VM, and the shared fixture
  between the two cases is exactly what BUG H was):

  ```lua
  local rs = game:GetService("ReplicatedStorage")
  local Shop = require(rs.SharedContent.server.ShopRemotes)
  local Purchase = require(rs.SharedContent.shared.Purchase)
  local ItemSlot = require(rs.SharedContent.shared.ItemSlot)
  local order = Purchase.new()
  order.slot = ItemSlot.Weapon
  order.id = "sword"
  order.count = 2
  Shop.Buy(order)
  ```
- Expect the server output `[shop] <YourName> bought sword x2`, exactly once.
- **Read revenue from a server `Script`, not the Command Bar** (BUG H). The
  handler definitely adds to the class's static state: the Lune harness drives the
  same stub→handler path and asserts `Revenue() == 25` after a sword x2, and that
  a second `require` of the module observes the same table. A Command Bar `require`
  is the unreliable part — it runs in a different Lua VM from the one the
  bootstrap loaded `Shop` in, so it can hand back a fresh module whose `revenue`
  is still `0` even though the handler ran on the server. That looks exactly like
  "the handler did not update revenue" and is not.
  - Put this in a **server `Script`** under `ServerScriptService` and read the
    output:

    ```lua
    task.wait(5) -- let the client's Buy arrive
    local Shop = require(game:GetService("ServerScriptService").ServerCode.server.Shop)
    print("revenue", Shop.Revenue(), "lastBuyer", Shop.LastBuyer())
    ```

  - Expect `revenue 25 lastBuyer <YourName>`.
  - If the Command Bar disagrees with a `Script`, that is the VM difference and
    expected; report both so the doc can say which to trust.
- `PriceOf` prices any `Weapon` at a flat `25`, so a sword **x2** yields 25, not
  50. The count is carried and printed but does not multiply the price.
- A second call from the *same* client within the rate window is fine (the
  default is 30 per second); a loop of 100 calls should print at most 30
  handler lines and then report violations (S30).

### S28 — request and response

- **Status: PASSED** (Studio 0.745.0.7451137, **three runs**). `GetPrice`
  answered and the client logged no `task.spawn` error in any run (BUG G,
  fixed). Slow first calls are engine settling, not Mint: the first call after
  Play start took ~2.2 s, and one issued after 10 s took 19 ms — the same
  warm-up seen in S19, so nothing to chase.
- Goal: `GetPrice` returns a value, and the timeout path returns `nil`.
- Client:

  ```lua
  local rs = game:GetService("ReplicatedStorage")
  local Shop = require(rs.SharedContent.server.ShopRemotes)
  local receipt = Shop.GetPrice("shield")
  print("price", receipt and receipt.paid, receipt and receipt.id)
  ```
- Expect `price 40 shield`, and the server output `[shop] <YourName> asked the
  price of shield`.
- **Do not declare `Shop` in the same LocalScript twice.** `require` caches per
  path, so reusing the name is fine, but a second `local Shop = require(...)` in
  the same scope is a redeclaration; use distinct names when testing S27 and S28
  in one script.
- Timing: the remote has `timeout = 5`, which is the *client* wait. The handler
  returns immediately, so this should be prompt.
- **BUG G (re-verify).** A debug run used to log, about 3 s after the call and
  just before the return, `Cannot call task.spawn on a thread that is already
  'waiting' in the task library` at `Net:366`. The old `invokeServer` polled in
  `task.wait` and then resumed the caller from a watcher thread, which is exactly
  what that message forbids; the timeout was also built from `os.clock`, which is
  CPU time on Roblox and need not advance while a thread yields. It now waits in
  slices, never resumes the caller, and settles through a single flag.
  - Re-run this step and watch the **client** output for the whole 5 s after the
    call. Expect `price 40 shield` and **no** error, warning or stack trace.
  - Worth repeating three times: the failure was a race, so one clean run is
    weak evidence.
- To see the timeout path, make a test handler yield longer than its timeout
  (e.g. `task.wait(7)` in `GetPrice`) and confirm the client gets `nil` rather
  than an error or a hang. The Lune suite covers both directions and now fails on
  the old code (it asserts the mock recorded no illegal `task.spawn`).

### S29 — server to client, all three targets

- **Status: PASSED** (Studio 0.745.0.7451137, two players). `player`, `all` and
  `except` each reached exactly the clients named, and `Hud.Announce` remained
  reliable.
- Goal: `to = player`, `to = all` and `to = except` reach the right clients.
- Start a 2-player local server (**Test → Clients and Servers → 2 players**).
  From a **server** Script:

  ```lua
  local rs = game:GetService("ReplicatedStorage")
  local Hud = require(rs.SharedContent.client.HudRemotes)
  local players = game:GetService("Players"):GetPlayers()
  Hud.ShowMessage(players[1], "only player one")
  Hud.Announce("everyone")
  Hud.AnnounceExcept(players[1], "everyone but player one")
  ```
- Expect player one's output to contain `[hud] only player one`,
  `[hud] (all) everyone` and **not** the except line; player two's output to
  contain `[hud] (all) everyone` and `[hud] (all except the caller) everyone but
  player one`, and not the one-player line. This is the check Lune cannot do.
- Report each client's full output. A message reaching the wrong client is a
  blocking defect; a missing message is S26 (the instance was not created).
- **Status: PASSED** (Studio 0.745.0.7451137, two players). `player`, `all` and
  `except` each reached exactly the intended clients and no others.

### S30 — validation, rate limit and the violation signal

- **Status: PASSED** (Studio 0.745.0.7451137, round 3). Debug: the bad payload
  raised at the call site — `invalid arguments for Shop.Buy`, stack naming the
  LocalScript line — and the server logged **no** violation, because nothing was
  sent. Release: three `invalid arguments` reports, at most 30 handler lines,
  then `rate limit`, and no kick. BUG I is fixed and confirmed.
- Goal: a malformed or flooding client is rejected without reaching user code,
  and `Net.Violation` reports it.

#### Setup

1. **Add the listener on the server.** Insert a **`Script`** directly under
   `ServerScriptService` (not a LocalScript, not the Command Bar) with:

   ```lua
   local rs = game:GetService("ReplicatedStorage")
   local Net = require(rs.SharedContent.Mint.Net)
   Net.Violation:Connect(function(player, remote, reason)
       print("violation", player.Name, remote, reason)
   end)
   ```

2. **Add the driver on the client.** Insert a **`LocalScript`** under
   `StarterPlayerScripts` with the driver below. Each call is spaced so the
   throttle cannot merge the reports.

   ```lua
   local rs = game:GetService("ReplicatedStorage")
   local Shop = require(rs.SharedContent.server.ShopRemotes)
   local ItemSlot = require(rs.SharedContent.shared.ItemSlot)

   -- A "valid order" for the flood below: three declared fields, correct types.
   local function validOrder()
       return { slot = ItemSlot.Weapon, id = "sword", count = 1 }
   end

   task.wait(2) -- let the server's remotes load

   -- 1. A wrong enum value.
   Shop.Buy({ slot = "NotASlot", id = "sword", count = 1 })
   task.wait(1.1)
   -- 2. An extra field: the validator checks the exact field set.
   Shop.Buy({ slot = ItemSlot.Weapon, id = "sword", count = 1, bonus = 99 })
   task.wait(1.1)
   -- 3. An id longer than `maxLen = 200`.
   Shop.Buy({ slot = ItemSlot.Weapon, id = string.rep("x", 300), count = 1 })
   task.wait(1.1)
   -- 4. Flood with valid orders, to hit the rate limit.
   for _ = 1, 100 do Shop.Buy(validOrder()) end
   ```

#### Release build (the part that passed)

3. `mint build examples/shop --mode release`, sync, press Play.
4. **Expected server output**, in order:

   ```
   violation <You> Shop.Buy invalid arguments
   violation <You> Shop.Buy invalid arguments
   violation <You> Shop.Buy invalid arguments
   [shop] <You> bought sword x1     <- up to 30 of these, then:
   violation <You> Shop.Buy rate limit
   ```

   - Exactly three `invalid arguments` reports, one per bad payload — the
     `task.wait(1.1)` spacing is what makes all three appear; unsliced they
     collapse to one, because the signal is throttled per player+remote to one
     per second.
   - **No** `[shop]` line for calls 1–3. That is the security property.
   - At most **30** handler lines from the flood in the first second, then a
     `rate limit` report.
   - **Nothing kicks or bans.** Mint never does; the game decides.

#### Debug build (this is what BUG I broke)

5. `mint build examples/shop --mode debug`, sync, press Play, run only call 1.
6. **Expected:** the LocalScript raises at its own call site with
   `invalid arguments for Shop.Buy`, and the server logs **no** violation,
   because nothing was sent. The traceback names your LocalScript line, not
   `Net`.

#### Two things that will mislead you

- **Do not include a metatable payload in the server-side list.** Roblox drops
  metatables when it serializes a remote argument ("if a table has a metatable,
  all of the metatable information is lost in the transfer"), so a metatable
  table arrives at the server **plain** and passes every check. That is not a
  hole — the metatable never arrives — but it means the metatable rejection is a
  *sending-side* check only: it fires in a debug client before serialization,
  and can never fire on the server. Test it in the debug build as call 1b, not
  here.
- **A debug build that behaves exactly like release** is BUG I's symptom, not a
  passing test. If step 6 produces a violation report instead of a call-site
  error, the debug flag is off. Check it with `isDebug()` in a **server
  `Script`** and a **client `LocalScript`** — both should print `true`. Do not
  check it from the Command Bar: that answers for a different module instance
  and will print `false` even when the build is fine (round 3).

#### What to report

The full server output for the release run, whether step 6 raised at the call
site, and the value of `require(rs.SharedContent.Mint.Net).isDebug()` from a
**server `Script`** and a **client `LocalScript`** in the debug build (expect
`true` twice). A `false` from either of those is a real failure; a `false` from
the Command Bar means nothing at all, because it reads a different module
instance.

### S31 — handler errors stay on the server

- **Status: PASSED** (Studio 0.745.0.7451137, round 3). The throw was contained:
  the client call returned normally, a `GetPrice` after the failed `Buy` still
  answered `40`, and a throwing `GetPrice` returned `nil` at the call site. The
  server printed the `[mint net]` warning with the traceback. BUG J is fixed and
  confirmed; the only change since is that the message is no longer duplicated
  (see step 5).
- Goal: a remote handler that throws is contained, reported on the server in
  debug, and silent in release.

> Studio's analyzer will underline the code after `error(...)` as
> `UnreachableCode`. That is correct and expected — `error` never returns, so
> nothing after it can run. Do not "fix" it.

#### Setup

1. **Open** `examples/shop/src/server/Shop.mint` and find the `Buy` handler.
   Its first body line is `revenue += PriceOf(order)`.
2. **Insert the throw** as the new first line of the body:

   ```mint
   static func Buy(player: Player, order: Purchase)
       error("boom")
       revenue += PriceOf(order)
   ```

3. **Rebuild in debug:** `mint build examples/shop --mode debug`, sync, Play.
4. **Call it from a client** — a **LocalScript** under `StarterPlayerScripts`:

   ```lua
   local rs = game:GetService("ReplicatedStorage")
   local Shop = require(rs.SharedContent.server.ShopRemotes)
   task.wait(2)
   Shop.Buy({ slot = "Weapon", id = "sword", count = 1 })
   print("the client call returned normally")
   ```

#### What you should see

5. **Server output** in a debug build — one warning, with the handler's own
   message and a traceback naming the `.mint` line:

   ```
   [mint net] Shop.Buy handler error: ServerScriptService.ServerCode.server.Shop:15: boom
   ServerScriptService.ServerCode.server.Shop:15 function Buy
   ReplicatedStorage.SharedContent.Mint.Net:242
   ```

   The first line is the summary the runtime builds: `[mint net]`, the remote's
   qualified name, `handler error:`, then the error object — which on Roblox
   already carries the script path and line. Everything after it is the
   traceback, frames only: the throw site first, then the `Net` wrapper.

   - The error text appears **once**. It used to appear twice, because the
     traceback was built with `debug.traceback(message)`, which puts the message
     in front of the first frame; the frames are now built with
     `debug.traceback(nil, 2)`. A doubled line here is a regression.
   - There is **no `Stack Begin` / `Stack End`** wrapper — that is `debug.info`
     formatting, not `debug.traceback`. The frames are plain `path:line` lines,
     the same form the debugger prints.
   - `15` is the generated line for your inserted `error("boom")`; check it with
     `grep -n 'error("boom")' examples/shop/out/server/server/Shop.luau`.

   Feed `ServerScriptService.ServerCode.server.Shop:15` to **Mint: Map Roblox
   Error** and it must open `Shop.mint` at the `Buy` handler — that is the S33
   part B check. (The dotted path is a DataModel path; the command resolves it
   through the Rojo sourcemap before calling `mint map`, so paste it with the
   line and without the error text.)
6. **Client output:** `the client call returned normally`. An event has no
   return value to receive; the error never reaches the caller.
7. **The session survives.** Call a *different* remote afterwards
   (`Shop.GetPrice("shield")`) and confirm it still answers `price 40 shield`.
8. **Repeat for a request.** Move the `error("boom")` into `GetPrice` instead,
   rebuild, and call `Shop.GetPrice("shield")` from the client. Expect **`nil`**
   at the call site plus the same `[mint net]` warning on the server.
9. **Release build.** `mint build examples/shop --mode release`, rebuild, repeat
   step 4 with the `Buy` throw restored. Expect **no** warning at all — release
   contains the error silently, and `Net.dump()`'s `errors` count is the signal
   that is left. This is a deliberate split, not an oversight (D067).
10. **Revert:** `git checkout examples/shop/src/server/Shop.mint`, then
    `mint build examples/shop` to put `out/` back in step.

#### What to report

The server output block for step 5 verbatim (it is what S33 part B needs), what
the client printed in steps 6 and 8, and whether step 9 was silent.

### S32 — `mint check` blames your line, not the generated file

- **Status: PASSED** (Studio 0.745.0.7451137). Both breakages were blamed on
  `src/server/Shop.mint` lines 29:5 and 28:5 — the owner's own observed lines,
  each with the breaks applied separately — never on anything under `out/`.
- Goal: an error in a facade points at the `.mint` line that caused it, not at
  the generated file.
- Do this from a clean tree, so the revert at the end is unambiguous.

1. **Confirm you are clean.** `git status --short examples/shop` prints nothing.
   If it does, stop — a revert below would throw away real work.
2. **Break 1 — the declared type contradicts the value.** In
   `examples/shop/src/server/Shop.mint`, find the `GetPrice` signature and
   change its return type from `Receipt` to `ItemSlot`:

   ```mint
   -- before
   static func GetPrice(player: Player, id: string): Receipt
   -- after
   static func GetPrice(player: Player, id: string): ItemSlot
   ```

   The body still returns a `Receipt`, so the type is now a lie.
3. **Break 2 — assign a field that does not exist.** In the same function body,
   after `receipt.paid = PriceFor(id)`, add one line:

   ```mint
   receipt.quantity = 2
   ```

   `Receipt` has no `quantity` field.
4. **Run** `mint check examples/shop` (from the repo root) and capture the whole
   output. Expected shape — path, line, column, severity, code, then the
   analyzer's own sentence:

   ```
   /…/examples/shop/src/server/Shop.mint:29:5: error: Luau.TypeError: Cannot add property 'quantity' to table 'Receipt'
         receipt.quantity = 2
         ^
   fix: 'Receipt' has no field 'quantity': add it to the struct definition if it belongs there, or remove the assignment (a struct's type has a fixed field set)
   /…/examples/shop/src/server/Shop.mint:30:5: error: Luau.TypeError: Expected this to be '"Armour" | "Consumable" | "Weapon"', but got 'Receipt'; none of the union options are compatible
         return receipt
         ^
   fix: the value is 'Receipt' but the position expects '"Armour" | "Consumable" | "Weapon"': change the declared type if 'Receipt' is right, or the value if '"Armour" | "Consumable" | "Weapon"' is
   ```

   Note that with **both** breaks applied the type error sits one line lower
   than with break 1 alone, because the added assignment shifts `return receipt`
   down; the numbers above assume both are in place. Run them one at a time and
   expect `29:5` for each.

5. **Check what matters, in this order.**
   - Every `error:` line names `examples/shop/src/server/Shop.mint`. **No line
     names a path under `examples/shop/out/`.**
   - The line numbers are the `.mint` file's own, not the generated file's.
   - Each error appears **exactly once**. luau-lsp reports a diagnostic several
     times over (the repeat count tracks how many other files it analyzed, so a
     full build gave three identical lines for one error); `mint check` collapses
     byte-identical file:line:column:code:message entries, so a repeat here is a
     regression worth reporting.
   - The `out/shared/Mint/vendor/SignalPlus.luau` warnings are expected and are
     not your breaks — they are marked as unchanged vendor source with a D018 /
     D021 reference.
6. **Revert.** `git checkout examples/shop/src/server/Shop.mint`, then
   `mint check examples/shop` again and confirm your two errors are gone. Re-run
   `mint build examples/shop` if you want `out/` back in step with `src/`.
7. Report the exact code, file and line for both breaks.

### S33 — `mint map` on a generated facade

- **Status: PASSED** (Studio 0.745.0.7451137, round 3). Part A: `mint map`
  resolved a generated facade line to `Shop.mint:14:1`. Part B:
  **Mint: Map Roblox Error** opened `Shop.mint` at the `error("boom")` line.
- Goal: error mapping works for replication output, both from the CLI and from a
  real Studio traceback.

#### Part A — the CLI, no Studio needed

1. **Find a stub** in the generated facade:

   ```sh
   grep -n "function Remotes.Buy" examples/shop/out/shared/server/ShopRemotes.luau
   ```

   Note the line number it prints; the body starts two lines below.
2. **Map a line inside the body** (substitute the number you saw + 2):

   ```sh
   mint map examples/shop/out/shared/server/ShopRemotes.luau:<line + 2>:5
   ```

3. **Expect** `examples/shop/src/server/Shop.mint:14:1` — the handler's first
   body line. Verified in the sandbox. Do **not** hardcode the generated line:
   it moves whenever a remote is added, which is the kind of stale instruction
   that makes a passing step look broken.

#### Part B — a real Studio traceback

4. **Produce a real error** from a remote handler in a debug build. S31 steps 1–5
   are the cheapest way; any handler that throws works.
5. **Copy the summary line** from the server's `[mint net]` warning. With
   S31's `error("boom")` as `Buy`'s first statement it looks like this:

   ```
   [mint net] Shop.Buy handler error: ServerScriptService.ServerCode.server.Shop:15: boom
   ServerScriptService.ServerCode.server.Shop:15 function Buy
   ReplicatedStorage.SharedContent.Mint.Net:242
   ```

   What matters for this step is the first line's
   `ServerScriptService.ServerCode.server.Shop:15` — a dotted DataModel path,
   a line, then the error text after `: `. The following lines are the traceback
   frames, also in `path:line` form.
6. **Run `Mint: Map Roblox Error`** from the command palette (VS Code) and paste
   `ServerScriptService.ServerCode.server.Shop:15`. Drop everything after the
   line number: the command parses `path:line[:column]`, and text after a third
   colon is ignored but confusing. A `Script '…', Line N` paste also works.
7. **Expect** the editor to open `examples/shop/src/server/Shop.mint` at the
   `Buy` handler — not the generated `Shop.luau`. The command resolves the dotted
   path through the Rojo sourcemap first, so a path that is not in the sourcemap
   fails with "Roblox path was not found uniquely"; paste a generated `.luau`
   path instead in that case.

#### What to report

The exact `mint map` output for part A, and for part B the full server warning
block plus whether the editor opened the `.mint` file at the right handler.

### S34 — editor support for `@remote`

- **Status: PASSED** (VS Code 1.144.1 on Windows, native Windows tools,
  round 5). All eight checks hold: `@remote` highlights, the argument names and
  `to` values complete as listed, and — after BUG K was fixed — typing `Shop.`
  inside `Hud.mint` lists `Buy`, `GetPrice`, `Greet`, **with or without
  `Shop.mint` open in another tab**. Error mapping still opens the `.mint` file
  at the failing handler (S33 part B). Checks 1–3 were already green (S23).
- **History:** round 4 recorded this as partial — check 7 returned the current
  file's remotes instead of the typed class's. See BUG K below for the cause and
  the fix.
- Goal: the VSIX handles the `@remote` annotation as well as the language does.
- **BUG K (fixed and re-verified in round 5): `Shop.` inside `Hud.mint` offered
  `Announce`, `AnnounceExcept`, `ShowMessage` first** — the remotes of the
  *current* file's class, `Hud`,
  instead of `Shop`'s. It stayed that way with `Shop.mint` open in another tab,
  and `mint schema` was correct for both files, so the CLI data was right and
  the extension was resolving the wrong class. The provider passed the current
  document's schema to the completion and never looked up the identifier before
  the dot (`extension/src/extension.ts`), so the typed name was parsed and then
  discarded. It only *looked* right in the case the tests covered, where the
  schema handed in happened to be the class being called.
  - **Fixed:** the name before the dot is now resolved against the project index
    (`extension/src/core/remoteClass.ts`), which is built from `.mint` files on
    disk — so an unopened `Shop.mint` resolves, and so does one open in another
    tab. Paths are normalised without `node:path` — drive letters, UNC prefixes
    and both separators are handled directly, then case is folded — because the
    compiler reports the file the way it saw it (`.\` prefixed on Windows,
    unprefixed on POSIX) while the editor holds `C:/…/Shop.mint`, and
    `path.resolve` on a non-Windows host reads a drive letter as a relative name.
    A test pins all five spellings seen so far to one string.
  - **Also fixed by the same change:** facade visibility and direction were
    never filtered for the caller. `visible()` from `schema.ts` answers "may I
    inherit from it", where a client never sees a server class — the opposite of
    what a facade allows, so reusing it would have hidden every remote. The
    filter now follows the *calling* file's side: a client file is offered
    client-to-server remotes, a server file server-to-client ones.
  - **Diagnosis:** the `Mint` output channel now logs one `[completion]` line per
    keystroke-after-dot — the parsed identifier, the file's own side and class,
    how many files were indexed, which class was resolved and how, and the names
    the project does know when it resolves to none.
  - **Tests:** thirteen Node tests in `extension/src/test/core.test.ts` cover
    the Hud/Shop flow with Windows path spellings, an unopened opposite-side
    file, real `mint schema` JSON captured from the compiler, an unknown class,
    an underscore-prefixed local, same-side rejection, a stale duplicate class
    in a second project, every path spelling seen so far, and the direction
    filter for all three caller sides.
  - **To re-check it:** `cd extension && npm run compile`, then
    **Developer: Reload Window**, open `examples/shop/src/client/Hud.mint`, and
    type `Shop.` inside the class body. Expect `Buy`, `GetPrice`, `Greet`. The
    `Mint` output channel states what was resolved and from how many files;
    `extension/README.md` has a table for reading that line when it is still
    wrong.
- **Already verified here** (the completion engine called directly against the
  compiled bundle): `@remote(` offers `to, timeout, reliable`; `@remote(ti`
  narrows to `timeout`; `@remote(to = ` offers `player, all, except`;
  `@remote(to = al` narrows to `all`. If a check below comes up empty in VS Code,
  check the `Mint` output channel before suspecting the logic — it states which
  class was resolved and from how many files.

#### Setup

1. **Build and install the extension.** From the repo root:

   ```sh
   cd extension
   npm ci          # first time only
   npm test        # expect: # fail 0
   npm run package # writes mint-language-<version>.vsix
   ```

2. **Install the VSIX:** in VS Code, *Extensions → ⋯ → Install from VSIX…*,
   choose the file, then **reload the window** (Command Palette →
   *Developer: Reload Window*). Reloading matters: the grammar and providers are
   registered at activation.
3. **Open a `.mint` file that declares a remote**, e.g.
   `examples/shop/src/server/Shop.mint`. Make sure the status bar says the
   language is **Mint**, not Luau or Plain Text — a wrong language mode makes
   every check below fail for the wrong reason.

#### Checks

4. **Highlighting.** `@remote` should be painted as an annotation, the same as
   `@shared` / `@server`. The grammar matches any `@name(` generically
   (`meta.annotation.mint`), so if `@shared` highlights but `@remote` does not,
   the bug is in rendering, not in the grammar.
5. **Argument names.** Place the cursor inside the parentheses of `@remote(`
   and trigger completion (Ctrl+Space). Expect exactly `to`, `timeout`,
   `reliable`. Type `ti` first and expect it narrowed to `timeout` alone.
6. **Target values.** In `@remote(to = `, expect exactly `player`, `all`,
   `except`. Type `al` and expect only `all`.
7. **Remote names on the opposite side.** Open
   `examples/shop/src/client/Hud.mint` and type `Shop.` on a new line inside the
   class body. Expect only Shop's client-to-server remotes — `Buy`, `GetPrice`,
   `Greet` — and **not** `Announce`, `AnnounceExcept` or `ShowMessage`, which
   belong to Hud, the file you are in, and not class members like `new` or
   `Revenue`. `Shop.mint` does not need to be open. Then open the **Mint** output
   channel and read the `[completion]` line: it should name the identifier
   `Shop`, the file you are in (`Hud`, `client`), the number of files indexed,
   and `resolved Shop (server) via index`, followed by a second line listing the
   three remote names.
8. **Error mapping.** Command Palette → **Mint: Map Roblox Error**, paste a
   script path and line from S33 part B. Expect the editor to open the `.mint`
   file at the handler.

#### What to report

VS Code version, the exact completion lists you saw for steps 5–7, the two
`[completion]` lines from the Mint output channel for step 7, whether step 4
held, and anything that looked wrong. If a completion is missing, say whether
`npm test` passed — the Node tests pin the offered items exactly, so a green
suite plus an empty popup points at the editor, not at the provider.

### S35 — Lune end-to-end, both modes

- **Status: PASSED** (debug and release, both `e2e ok: 1 violation(s), revenue
  55`, exit 0).
- Goal: the harness every change is gated on also runs on your machine.
- From `examples/shop`: `lune run run.luau`. Expect the final line
  `e2e ok: 1 violation(s), revenue 55` and exit code 0. It prints one handler
  line per delivered call along the way (two `[shop] ... bought` lines, one
  `asked the price of`, one `[hud]`). Revenue is 55, not a round number: the
  calls add 25 (sword), 5 (plate) and 25 again (the S27 sword-x2 step).
- Run it once after `mint build examples/shop --mode release` and once after
  `--mode debug`; the assertions differ only in client-side validation. The
  harness reads the built `out/`, so rebuild before each run or you are testing
  the previous mode.
- The whole run takes under a second and must exit on its own. A run that hangs
  is a leaked timer in the runtime and worth reporting — `invokeServer` was
  rewritten partly because a cancelled `task.delay` kept Lune alive (D064).
- Report the tail of the output and the exit code for both modes.

### S36 — debug bootstrap and `bootstrap = false`

- **Status: PASSED** (Studio 0.745.0.7451137, debug build). With no generated
  bootstrap the game raised until each side called the loader itself; with the
  two calls in place the remotes came up on both sides, `load()` twice was
  harmless, and the client saw the three `Hud.*` remotes declared by the server.
- Goal: the documented manual loading path works, and replaces the bootstrap
  completely.

#### Setup

1. **Turn the bootstrap off.** In `examples/shop/mint.config` change the existing
   line (there is only one; adding a second `bootstrap` key is `MINT0001`
   duplicate-key):

   ```
   bootstrap = false
   ```

2. **Rebuild in debug:** `mint build examples/shop --mode debug`. Confirm the
   bootstrap files are gone:

   ```sh
   ls examples/shop/out/server/ examples/shop/out/client/ | grep -i bootstrap
   ```

   Expect **no output**. The build still writes 15 files (21 minus the two
   bootstraps and their four maps).

3. **Add the server loader.** A **`Script`** under `ServerScriptService`:

   ```lua
   local MintRemotes = require(game:GetService("ServerScriptService").ServerCode.MintRemotes)
   MintRemotes.load()
   print("server remotes", require(game:GetService("ReplicatedStorage").SharedContent.Mint.Net).isDebug())
   ```

4. **Add the client loader.** A **`LocalScript`** under `StarterPlayerScripts`:

   ```lua
   local MintRemotes = require(game:GetService("StarterPlayerScripts").ClientCode.MintRemotes)
   MintRemotes.load()
   MintRemotes.load() -- deliberately twice: idempotent
   print("client remotes loaded")
   ```

5. **Without step 3 or 4**, Play should raise on the first remote call with a
   missing-instance error. That is the expected "no bootstrap" state and worth
   seeing once; add the loaders back afterwards.

#### What you should see

6. **Server:** eight remotes under `ReplicatedStorage.MintRemotes` — three
   `Shop.*`, three `Hud.*`, and the two the loader creates itself. The client
   sees the same set once replication catches up (`task.wait(2)` before
   counting).
7. **The `Hud.*` remotes on the server prove the manual path.** Their handlers
   live on the client, so the *facade* declares them; if they are missing on the
   server, `Net.declare` did not run and every `Hud.Announce` will be silently
   dropped.
8. **`isDebug()` must print `true`** in a debug build. This is the one thing the
   manual path must not lose: `Net.setDebug(true)` is emitted by the bootstrap,
   so without a bootstrap **nothing sets the flag**. (Print it from the
   `Script`/`LocalScript` you added in steps 3–4, **not** the Command Bar, which
   would answer `false` regardless — see the note above S26.) Add the line
   yourself:

   ```lua
   local rs = game:GetService("ReplicatedStorage")
   require(rs.SharedContent.Mint.Net).setDebug(true)
   ```

   `MintRemotes.load()` does not do it (it is the loader, not the bootstrap).
   If S30 or S31 fail after this step while passing normally, a missing
   `setDebug` is the first thing to check.
9. **Re-run S26** (the remote listing) to confirm both sides are still complete.

#### Revert

10. `bootstrap = true` in `mint.config`, `mint build examples/shop`, and delete
    the two loader scripts.

#### What to report

The remote listing from step 6 on both sides, whether step 5 raised as expected,
and the `isDebug()` value from step 8.

### S37 — `reliable = false`

- **Status: PASSED** (Studio 0.745.0.7451137). `Hud.Announce` appeared as an
  `UnreliableRemoteEvent` and every other remote stayed `RemoteEvent`/
  `RemoteFunction`, and the client printed `[hud] (all) x` from the class's own
  handler. The sandbox half had already covered both creation paths: `Net.handle`
  and `Net.declare` each produce an `UnreliableRemoteEvent`, with a reliable
  neighbour staying a `RemoteEvent`.
- **Fixed after the round:** step 4 used to tell you to connect
  `Hud.Announce:Connect(...)` from a client `LocalScript`. That is a facade stub,
  not a signal, so it raised `attempt to index function with 'Connect'` — the
  check that matters (the handler printing) was already happening without it.
  The step now expects the handler's own output.
- Goal: an unreliable remote still works end to end, and the class is right.

#### Setup

1. **Mark the remote.** In `examples/shop/src/client/Hud.mint`, find the
   `Announce` declaration and add `reliable = false`:

   ```mint
   @remote(to = all, text = { maxLen = 200 }, reliable = false)
   static func Announce(text: string)
   ```

2. **Rebuild in debug:** `mint build examples/shop --mode debug`, sync, Play.

#### Checks

3. **The class.** From a **server** `Script`, list the folder:

   ```lua
   local rs = game:GetService("ReplicatedStorage")
   local folder = rs:WaitForChild("MintRemotes")
   for _, remote in folder:GetChildren() do
       print(remote.Name, remote.ClassName)
   end
   ```

   Expect `Hud.Announce  UnreliableRemoteEvent` and every other remote
   `RemoteEvent` (or `RemoteFunction` for `Shop.GetPrice`).
4. **Delivery.** From the same server Script:

   ```lua
   local Hud = require(rs.SharedContent.client.HudRemotes)
   task.wait(2) -- let clients connect
   Hud.Announce("x")
   ```

   Expect `[hud] (all) x` in the client's Output — the `@client` class's own
   `Announce` handler prints it (`examples/shop/src/client/Hud.mint`), so there
   is nothing to write on the client:

   ```mint
   @remote(to = all, text = { maxLen = 200 })
   static func Announce(text: string)
       print(string.format("[hud] (all) %s", text))
   end
   ```

   **Do not** try to listen from a client `LocalScript`. On the client
   `Hud.Announce` is the facade *stub* — a plain function that calls
   `Net.fireAllClients` — so `Hud.Announce:Connect(...)` raises
   `attempt to index function with 'Connect'`. Receiving is the class's job, and
   the class is already doing it. (If you want proof it arrived on a specific
   client, watch that client's Output rather than adding a listener.)

   Through the local loopback nothing is dropped, so this proves the class and
   the delivery, not loss behaviour — loss is Roblox's, not ours.
5. **Revert** `reliable = false` and rebuild if you want the example back to its
   shipping shape.

#### What to report

The full `Name ClassName` listing from step 3 (that answers S26's class question
for the unreliable case too), and whether every client printed `[hud] (all) x`.

---

### S38 — `Net.dump()`

- **Status: PASSED** (Studio 0.745.0.7451137). The shape and the counts were
  right: `Shop.Buy` `calls 5` with `rejected 0`, `Shop.GetPrice` `calls 1` and
  `timeout 5s`, everything else `timeout 10s`. The one correction is that the
  bad payload is rejected on the *client* in a debug build, so the server's
  `rejected` stays 0 — see step 1 and the expected output below.
- Goal: the report is useful on a real server.

#### Setup

1. **Generate some traffic first.** With the example running (debug build), use
   a client LocalScript to make a handful of good calls:

   ```lua
   local rs = game:GetService("ReplicatedStorage")
   local Shop = require(rs.SharedContent.server.ShopRemotes)
   task.wait(2)
   for _ = 1, 5 do
       Shop.Buy({ slot = "Weapon", id = "sword", count = 1 })
   end
   Shop.Buy({ slot = "NotASlot", id = "sword", count = 1 }) -- rejected: see below
   print("price", Shop.GetPrice("shield") and Shop.GetPrice("shield").paid)
   ```

   Join with **two players** if you can, so `Hud.AnnounceExcept` has a real
   exclusion to report.

   **A bad payload does not reach the server in a debug build.** The client
   validates before sending, so that last `Buy` raises at the call site in your
   LocalScript and the server never sees it — the server's `rejected` therefore
   stays **0**, and `Buy` counts only the five good calls. The client shows an
   `invalid arguments` error with a stack pointing at your line; that is the
   intended debug behaviour (release trusts the server, which validates anyway),
   not a fault. To see `rejected 1` on the *server* you need a **release**
   build, where the client sends and the server turns it away. Either is a
   valid run; just match the counts to the mode you built.

#### Checks

2. **Print from the server** — a **`Script`** under `ServerScriptService`, not
   the Command Bar. `dump()` reads the counters held by *the* `Net` the
   bootstrap configured; a Command Bar `require` gets a different module
   instance with its own empty counters, so it reports `calls 0` for everything
   no matter what happened (the same separate-VM problem as BUG H, and the reason
   `isDebug()` reads `false` there in a confirmed debug build):

   ```lua
   local rs = game:GetService("ReplicatedStorage")
   print(require(rs.SharedContent.Mint.Net).dump())
   ```

3. **Print from a client** — a `LocalScript`:

   ```lua
   local rs = game:GetService("ReplicatedStorage")
   print(require(rs.SharedContent.Mint.Net).dump())
   ```

4. **Expect** one header line, then one line per remote sorted by name:

   ```
   [mint net] server
     Hud.Announce  event  rate 30/1s  timeout 10s  calls 0 rejected 0 errors 0
     Hud.AnnounceExcept  event  rate 30/1s  timeout 10s  calls 0 rejected 0 errors 0
     Hud.ShowMessage  event  rate 30/1s  timeout 10s  calls 0 rejected 0 errors 0
     Shop.Buy  event  rate 30/1s  timeout 10s  calls 5 rejected 0 errors 0
     Shop.GetPrice  request  rate 30/1s  timeout 5s  calls 1 rejected 0 errors 0
     Shop.Greet  event  rate 30/1s  timeout 10s  calls 0 rejected 0 errors 0
   ```

   (Shapes from the harness and the round-4 run; your counts will differ but
   the shape will not. In **debug** `Shop.Buy` reads `calls 5 rejected 0`: the
   sixth call was rejected by the client before sending. In **release** it reads
   `calls 6 rejected 1`.)

   - The **server** lists all six, because the loader declares the `Hud.*` ones
     too — a `Hud.*` line with `calls 0` is correct, since its handler lives on
     the client. All six show `event` except `Shop.GetPrice`, which is a
     `request`. What the server *records* is the client-to-server traffic.
   - The **client** lists **only the three it handles**, not all six — a module
     only knows about remotes it has a spec for, and the client never handles
     `Shop.*`. Real client output from the harness:

     ```
     [mint net] client
       Hud.Announce  event  rate 30/1s  timeout 10s  calls 0 rejected 0 errors 0
       Hud.AnnounceExcept  event  rate 30/1s  timeout 10s  calls 0 rejected 0 errors 0
       Hud.ShowMessage  event  rate 30/1s  timeout 10s  calls 1 rejected 0 errors 0
     ```

     A client list containing `Shop.*` would mean the client is registering
     handlers for remotes it should only be calling — worth reporting.
   - `calls` counts every arrival including ones later rejected; `rejected`
     counts those turned away before the handler. In debug the bad `Buy` never
     arrives, so `5 calls, 0 rejected` is five good and nothing else; in release
     it is `6 calls, 1 rejected` — five good plus the one the server refused.
   - `Shop.GetPrice` shows `timeout 5s`; everything else shows the default
     `10s`, because only `GetPrice` sets `timeout`.
   - With S31's temporary `error("boom")` in place, `errors` becomes non-zero —
     that count is the release-safe signal for a contained handler error.
5. **A remote missing from the server's list** means `Net.declare` did not run
   (S26's failure mode). Counts that disagree with what the session actually did
   are worth reporting as a bug.

#### What to report

Both outputs verbatim — the whole block, not a summary — plus what you actually
did in step 1 so the counts can be checked against it.

**Status of this file: both rounds are closed.**

- **Studio round 1** — 23 of 25 sections passed. The only open entries are the two optional, owner-only items: S25 and the pinned-version check at the end of this file.
- **Replication round 1** — **S26–S38 all passed.** The summary at the top of this file lists the versions, the eight bugs the round found, and how each was fixed.

**Nothing is waiting on the owner.** The steps are kept as written because they are the reproduction instructions that found the bugs above; re-running them is how a future change gets checked, not a pending task.

The round took five passes. Four of them found code bugs and one found a doc bug that would have hidden a code bug: S37 told the owner to `Hud.Announce:Connect(...)` from a client `LocalScript`, where that name is a facade stub, so the step raised instead of demonstrating delivery. The check that mattered was already happening — the class's own handler printing `[hud] (all) x`.

Two other findings were about the docs rather than the code, and both would have cost a round: S30 and S31 described behaviour that could not happen, and several steps invited a Command Bar read of module state, which always answers for a different instance. The steps are now explicit about `Script` vs `LocalScript` vs Command Bar, and the rule is stated once, above S26, instead of being rediscovered per step.

---



# Replication round 2 — `@replicated` (S39–S48)

Three sessions. Each ends with a **PROBE SUMMARY** block that repeats every result in
one place — **that block is what you paste back**, not the whole log, plus any red
error text. Session A is a debug build; B and C are release.

Nothing here uses the Command Bar and nothing is pasted into Studio: the probe is a
real Rojo-synced project. Reading state from a `Script` and a `LocalScript` is the
whole point — the Command Bar loads its own copy of `Replication`, so `stats()` there
reports an empty registry and every count reads 0, which looks exactly like a broken
snapshot.

## How the probe synchronises — and why it waits instead of sleeping

Earlier versions used fixed waits to guess when clients were ready. That cannot work:
a client that loads in 2 s and one that loads in 25 s need different numbers, and a
sleep long enough for the slow one wastes 20 s of every fast run while still being a
guess. The probe now holds a conversation over its own `RemoteEvent`
(`ReplicatedStorage.MintStudioProbe.ProbeBus`, separate from Mint's remotes and from
the Ready handshake under test).

1. **The server waits for `ExpectedClients` clients.** Not a timeout — it waits
   forever, printing every 10 s:
   `WAITING: 1/2 clients ready, missing: Player2`. A pass reached by timing out is
   not a pass, so there is no limit here.
2. **"Client ready" means all of:** the game loaded, Mint started, the first snapshot
   arrived, and **15 s** have passed with **10 consecutive healthy seconds** (a frame
   longer than 100 ms restarts the count). While settling it prints
   `PROBE client settling: t=8.2s loaded=true snapshot=true healthy=5.1s/10s`.
3. **Each check is lockstep.** `Prepare S39` → every participating client replies
   `Armed S39` → the server acts → it polls its **own** state until it is right
   (bounded at 60 s) → `Collect S39` → clients reply `Result S39` with measured
   values → the server aggregates and prints **one** `RESULT` line naming each
   client's numbers. Every message carries a step number, so a straggler from the
   previous check is dropped rather than attributed to this one.
4. **A client that leaves mid-check** is removed from the participant set and the
   check is reported `PARTIAL ...; 1 client(s) left mid-check`. It never hangs.
5. Waits that watch for an *expected state* (a count reached) poll with the 60 s
   limit and then report `FAIL` carrying what they saw. Only the wait for clients,
   Armed and Result is unbounded, because those are paced by a human and a client's
   frame budget.

### The six messages

One `RemoteEvent`, `(kind, check, step, payload)`. `step` is the per-check sequence:
a straggler from the previous check carries an older number and is dropped.

| message | direction | meaning |
|---|---|---|
| `Ready` | client → server | settled: loaded, Mint started, snapshot applied, 15 s with 10 healthy seconds |
| `Prepare` | server → client | connect this check's listeners; payload carries `expected=N` |
| `Armed` | client → server | listeners connected, ready for the server's action |
| `Collect` | server → client | the server has acted and its own state settled; measure now |
| `Result` | client → server | measured values plus a `verdict` of `PASS`/`FAIL`/`PARTIAL` |
| `Abort` | server → client | the settle limit was hit; stop waiting (a `Collect` still follows) |

There is no hello and no goodbye. `Ready` carries everything the server needs, and
`Players.PlayerRemoving` is the authoritative departure signal — a client that crashes
cannot send a courtesy message, so the protocol must not depend on one.

### The two attributes you set in Studio

Rojo 7.7 cannot express Script **Attributes** in a project file (it rejects
`$properties.Attributes`), so these are set by hand on the `StudioProbe` Script in
`ServerScriptService`. The probe prints them at startup so a wrong one is visible
immediately.

| attribute | session A | B | C | meaning |
|---|---|---|---|---|
| `ExpectedClients` | **2** | **1** | **1** | how many clients must settle before anything starts |
| `DisableSpawner` | `true` | `true` | `true` | stops the combat spawner so counts are deterministic |

Defaults are `ExpectedClients=2` and `DisableSpawner=true`, so session A needs no
edits. For B and C set `ExpectedClients=1` in the Properties panel — if you forget,
the server will wait forever for a second client and print `WAITING: 1/2` every ten
seconds, which is the intended failure mode (visible, not silent).

Optional: `Only` = `S39,S41` to run a subset, `CheckLimit`, `WaitReport`.

### The paths, as emitted

Every path below is copied from a real `mint build`. A `@server` class does not exist
for a client to require, so the client reaches it through a generated **facade**, and
the folder in that path is the `.mint` file's folder under `src/` — not the word
`ReplicatedStorage` and not `Shared`.

| what | exact require |
|---|---|
| client reads `Enemy` | `require(game:GetService("ReplicatedStorage").SharedContent.server.EnemyReplica)` |
| client reads `StudioProbe` | `require(game:GetService("ReplicatedStorage").SharedContent.server.StudioProbeReplica)` |
| client reads the runtime | `require(game:GetService("ReplicatedStorage").SharedContent.Mint.Replication)` |
| server requires the class | `require(game:GetService("ServerScriptService").ServerCode.server.Enemy)` |
| server requires the probe | `require(game:GetService("ServerScriptService").ServerCode.server.StudioProbe)` |

The probe Script uses exactly the last line (`ServerCode.server.StudioProbe`); the
generated `StudioProbe` class reaches `Enemy` as `script.Parent.Enemy`, which is the
same folder from the other side.

The class id the probe uses for `Replication.removed` — **1004962635** for `Enemy` —
is copied from the generated `describe(...)` call. Do not guess it:

```powershell
Select-String -Path examples/combat/out/server/server/Enemy.luau -Pattern 'describe\(' |
    Select-Object -First 1
```

Fish/Linux equivalent for the class-id lookup: `rg -m 1 'describe\(' examples/combat/out/server/server/Enemy.luau`.

**One rule about writes.** The compiler instruments `self.<field>`, and nothing else. A
write through a loop local (`enemy.hp = 100`) is *aliased*: the collector cannot see
it, so the auditor reports a desync — correctly, but not what a load test wants to
measure. Every write in the probe that must replicate, or must stay silent, goes
through `StudioProbe.mint` and `Enemy.mint`. Plain Luau is left with exactly one
write, the deliberate alias in S41.

**The `:` that matters.** Instance methods are typed
`Publish: (self: StudioProbe, phaseName: string) -> ()`, so they must be called with
`:` — `StudioProbe.instance():Publish("S39")`. A `.` passes the string as `self` and
crashes inside on `self.phase`. The type checker reports it as *"Argument count
mismatch. Function expects 2 arguments, but only 1 is specified"*, and
`scripts/check-examples.sh` now fails on any non-vendor diagnostic in
`examples/combat/studio`, so that mistake cannot ship again.

---

## Before any session

```powershell
# from the repository root
cargo build -p mint-cli
./target/debug/mint build examples/combat --mode debug      # Session A
# Session B and C: ./target/debug/mint build examples/combat --mode release
cd examples/combat
rojo serve studio.project.json             # leave this running
```

In Studio: **Rojo > Connect**. The Explorer must show
`ServerScriptService.ServerCode`, `ServerScriptService.StudioProbe` and
`ReplicatedStorage.StudioProbeShared`. If `StudioProbe` is missing you served
`default.project.json` instead of `studio.project.json`.

```powershell
# optional, and the fastest way to know the probe is not broken before Play:
cd examples/combat
lune run studio/protocol.test.luau
# expect: protocol harness: 0 failed
```

That harness drives the real synchronisation engine with mock clients under a fake
clock: simultaneous, slow, early-idle, leaving-mid-check, stale-message, and a
settle-limit scenario. It is not a substitute for Studio — one Lune state is not two
machines, so it says nothing about latency — but it is the thing that fails if the
protocol regresses. It exits non-zero, so it is safe in CI.

---

# Session A — debug, two players

**Build:** `mint build examples/combat --mode debug`. `--mode` wins over `mint.config`, so the
file's `mode` line is not what decides this session.
**Attribute:** `ExpectedClients = 2` (the default).
**Studio:** `Test > Clients and Servers`, **2 players**, **Start**.

Covers S39, S40, S41, S42, S43 (debug half), S45, S47. The owner reported Session A passing S41, including the alias warning: this also covers the original R2 plan’s S44 auditor intent. The original plan’s S41 late-join check corresponds instead to probe S47, a snapshot stand-in, not an actual rejoin.

### What you will see while it waits

Server lines, from a real two-client run (`CLIENTS=2`, debug). The client lines between
them (`PROBE client settling: ...`) show `healthy=` restarting on a hitch.

```
PROBE build=debug debug=true mint=0.1.0 expected_clients=2 only=all
PROBE attributes: ExpectedClients=2 DisableSpawner=true Only=(unset) CheckLimit=60s WaitReport=10s
WAITING: 0/2 clients ready, missing: Player1, Player2
READY: Player1 settled (build=debug debug=true mint=0.1.0 settle=15.2)
READY: Player2 settled (build=debug debug=true mint=0.1.0 settle=15.2)
READY: 2/2 clients ready (0 left as expected)
```

Nothing else starts until that last line. If you see `WAITING: 1/2` for more than a
minute, the second client is genuinely not settling — check its Output pane for
`PROBE client settling` and look at `healthy=`, which is the number that restarts on
a hitch.

### Then, per check

```
CHECK S39 step=1: waiting for 2 client(s) to arm
ARMED: Player1 armed S39
ARMED: Player2 armed S39
CHECK S39: server action done, settling
REPORT: Player1 -> S39: client_count=3 distinct_seen=4 expected= hp_after=60 hp_before=60 observed= readonly=refused reason= seen=4 verdict=PASS
RESULT S39: PASS server_ok=true clients_pass=2 server_live=3 server_objects=4 build=debug client_count=Player1:3,Player2:3
```

### Expected inside PROBE SUMMARY

Copied from the real debug run with `CLIENTS=2` (`lune run studio/session.test.luau`,
`HARNESS GATE PASS`, 0 red errors). The values are per-run; the lines and their order
are what to compare.

```
build=debug expected_clients=2 checks=12
RESULT S41: PASS desyncs_before=0 after_instrumented=0 after_alias=1 instrumented_silent=true alias_warned=true build=debug
RESULT S39: PASS server_ok=true clients_pass=2 server_live=3 server_objects=4 build=debug client_count=Player1:3,Player2:3
RESULT S40: PASS server_ok=true clients_pass=2 live=5 seen=Player1:9,Player2:9
RESULT S40b: PASS server_ok=true clients_pass=2 expected=6,7 live=3 Player1 removed=6,7 destroyed=6,7 dangling=none | Player2 removed=6,7 destroyed=6,7 dangling=none
RESULT S42: PASS server_ok=true clients_pass=2 ids_seen=Player1:10,Player2:10
RESULT S42b: PASS server_ok=true clients_pass=2 expected=11 live=0 Player1 removed=11 destroyed=11 dangling=none | Player2 removed=11 destroyed=11 dangling=none
RESULT S42c: PASS server_ok=true clients_pass=2 distinct_ids=Player1:11,Player2:11 live=1 (a pooled recycle is two ids on the wire)
RESULT S43: PASS server_ok=true clients_pass=2 build=debug server_ok_basis=desync_delta server_hp_before=100 server_hp_after=100 server_unchanged=true server_audits_delta=0 server_desyncs_delta=0 server_errors_delta=0 reason=ok client_readonly=Player1:refused,Player2:refused client_local_after_write=Player1:nil,Player2:nil client_first_user_frame=Player1:studio/StarterPlayerScripts/StudioProbe.client.luau:606,Player2:studio/StarterPlayerScripts/StudioProbe.client.luau:606
RESULT S45: PASS server_ok=true clients_pass=2 spawned=20 duplicates=Player1:0,Player2:0
RESULT S47: PASS server_ok=true clients_pass=2 spawned=520 chunks_at_50=11 droppedForSyncing=0 client_count=Player1:520,Player2:520
RESULT S46: PASS server_ok=true clients_pass=2 objects=1000 idle_vs_loaded: idle_frames=120 idle_mean_ms=33.33 idle_worst_ms=33.33 loaded_mean_ms=33.33 loaded_ratio=1.00 limit=3.0 | window_s=4.10 passes=61 writes=61000 frames=123 mean_ms=33.33 worst_ms=33.33 | flush_idle: flushes=1 mean_us=0.0 max_us=0.0 dirty=1003 values=9007 | flush_loaded: flushes=61 mean_us=0.0 max_us=0.0 dirty=1001 values=5005 | flush_cost_clock=virtual_zero_see_bench server_units=ms_between_server_heartbeats client_units=ms_between_client_heartbeats client_mean_ms=Player1:33.33,Player2:33.33 build=debug
RESULT S48: MANUAL prepared live=10 churn=10/s
MANUAL S39: expand any raised error: its top frame must be the client script line, never Replication.luau
MANUAL S40b: a client joining now must get only the 3 live enemies; the two destroyed ids must never appear in its first snapshot
MANUAL S43: the raise's top frame must be the client script line, and the server must log no audit for it
MANUAL S47: Ready spam: the client fires the Ready remote in a loop for 5 s during the snapshot; the server must stay responsive and create no duplicate replica
MANUAL S47: S47 is not a leave test: a client that leaves mid-snapshot is S47b (opt-in, two clients); the 520-object chunked snapshot here is the stand-in for a late join -- do not record it as a rejoin test
MANUAL S47: wait until the server prints READY (or WAITING) before closing or rejoining a client, or the run you are testing never started
MANUAL S48: leave this session running for 10 minutes and watch the Developer Console memory; the probe churns 10 objects/second. Expect a plateau, not a climb.
TOTALS: PASS=11 MANUAL=1
```

and one warning on the server, exactly once:
`WARN desync: Enemy.hp changed without instrumentation (write via alias or another class?)`

### Optional: S47b, a client leaves mid-snapshot (two players, opt-in)

Not part of the default Session A run: a full run needs both clients to stay. To run it,
set the `Only` attribute on `StudioProbe` to `S47b` and keep `ExpectedClients = 2`. The
server prepares 520 objects before any client is ready, so each join snapshot spans 11
chunks. The second client to join is the leaver: it watches its own replica count and,
once 1 to 519 of 520 have arrived, kicks itself with `LocalPlayer:Kick()`. Roblox allows
that from a LocalScript; only the local client is removed. The server cannot kick it.

```
EXPECTED LEAVE: Player2 will leave on purpose; the wait does not count on it
```

Expected (copied from the real run, `ONLY=S47b CLIENTS=2`, `HARNESS GATE PASS`):

```
PROBE S47b: prepared 520 objects before any client is ready (11 chunks at 50)
READY: 1/2 clients ready (1 left as expected)
CHECK S47b step=1: waiting for 1 client(s) to arm
ARMED: Player1 armed S47b
CHECK S47b: server action done, settling
REPORT: Player1 -> S47b: client_count=3 duplicates=0 expected=count=3 duplicates=0 observed=count=3 duplicates=0 reason=none verdict=PASS
RESULT S47b: PASS server_ok=true clients_pass=1 left=true tracked=1 syncing=1 dropped_while_syncing=1
RESULT S47b: PASS server_ok=true clients_pass=1 left=true tracked=1 syncing=1 dropped_while_syncing=1
MANUAL S47b: S47b leaves the leaver by its own LocalPlayer:Kick after its replica count is between 1 and 519; the server cannot kick it, by design
```

The leaver's own Output shows `S47b: leaving mid-snapshot at replicas=49 of 520`.
A failure reads as `PARTIAL` or `FAIL` with `reason=` naming the sub-criterion:
`leaver-did-not-leave` (the kick did not happen), `leave-not-mid-snapshot`
(`droppedWhileSyncing` is 0, so the leave came after the snapshot), or `state-not-dropped`
(`tracked` is not 1).

**What S47b cannot cover.** It is one client leaving on its own during the snapshot. It
does not cover: a server-initiated kick or a network timeout or disconnect; a rejoin
of the same player (S47 is a late-join stand-in, not a rejoin test); timing in a real
Studio join, where the leave can land before the snapshot starts (that run reports
`leave-not-mid-snapshot` rather than passing); or Ready spam during a leave (S47 covers
spam, not a leave).

### What each check is really asking

| Check | Question | Fails as |
|---|---|---|
| S39 | Do 3 enemies reach **both** clients with the server's values? | `client_count=Player2:0` = that client's snapshot never arrived |
| S39 (readonly) | Is a client write refused in debug? | `readonly=NOT-REFUSED` |
| S40 / S40b | Does a destroy remove the replica *and* clear `getById`? | `dangling>0` = a stale entry survived |
| S41 | Do instrumented writes stay silent while one alias warns? | `after_instrumented>before` = an instrumented write warned, which is a compiler bug |
| S42c | Does a recycled pool table arrive as two ids? | `distinct_ids=1` = the second Create was coalesced away |
| S43 | Is a client write caught at the caller's line? | `readonly=NOT-REFUSED` in debug |
| S45 | Is every object seen exactly once? | `duplicates>0` = the snapshot arrived twice |
| S47 | Does a 520-object world span many chunks under Ready spam? | `client_count<520` |

### MANUAL in this session

- **S39** — expand the raised error. The top frame must be **your client script's
  line**, not `Replication.luau`.
- **S47** — Ready spam runs automatically (the client fires the Ready remote in a loop
  for 5 s). Watch for a duplicate replica: none may appear.
- **S47 (rejoin)** — wait until the server has printed `READY: 2/2 clients ready` (or
  a `WAITING` line you understand) **before** closing or rejoining a client. Closing
  a client before the run started tests nothing.
- **S47-style real join/rejoin, optional and unrun:** Studio can add clients at any
  time. Start the server, add a client during a 520-object snapshot, and separately
  attempt a same-player leave and rejoin; capture identity, snapshot/Ready and
  disconnect timings. S47's existing Ready-spam snapshot is not itself proof of
  rejoin or mid-snapshot disconnect. S47b exercises a self-initiated leave only;
  server-initiated kick and same-player rejoin remain unverified.

---

# Session B — release, and the grep

**Build:** `mode = release` in `examples/combat/mint.config`, then `mint build`.
**Attribute:** `ExpectedClients = 1` — set it in the Properties panel.
**Studio:** `Test > Start` (one player is enough; this session is about what the
compiled code contains).

```powershell
# examples/combat/mint.config
mode = release
./target/debug/mint build examples/combat --mode release
```

### Expected

```
PROBE build=release debug=false expected_clients=1 only=all
READY: 1/1 clients ready
RESULT S41: SKIP the auditor and the shadow table exist only in a debug build
RESULT S39: PASS ... client_readonly=Player1:local-write
RESULT S43: PASS ... server_unchanged=true server_audits_delta=0 server_errors_delta=0 client_readonly=Player1:local-write client_local_after_write=Player1:999
RESULT S43b: PASS ... server_hp=93 client_shown_hp=Player1:93 overwrite=shown
```

In release a client write is **local only** (D094): the client's value reads 999 after
the write, the server's value is unchanged, and the next server update overwrites it.
`local-write` is the verdict input for "the write did not raise", not "the value is
right". Never trust client memory for server state.

`SKIP` is the point: those checks are *inapplicable* in release, not skipped because
broken. A `FAIL` for S41 here would mean the auditor still costs time in release.

### The grep — what a release build must not contain

Scoped to the **compiled class files**, not the runtime. The runtime
(`out/shared/Mint/Replication.luau`) contains the auditor's code on every build — it
is behind `if debug`, not stripped — so grepping the whole tree reports `desync: ` in
a release build and looks like a leak. The question is whether the *classes* carry the
guarded blocks.

```powershell
$classes = @("examples/combat/out/server/server", "examples/combat/out/client/client")
$hits = Get-ChildItem -Path $classes -Recurse -Filter *.luau |
    Select-String -Pattern 'mint:debug','__creationTrace','shadow','dirty = '
$hits | Format-Table Path, LineNumber, Line -AutoSize
if ($hits) { "LEAK: debug-only code shipped in release" } else { "clean: no shadow, no auditor state, no creation trace" }
```

Fish/Linux equivalent (requires `rg`; inspect `$status`):

```fish
rg -n -- 'mint:debug|__creationTrace|shadow|dirty = ' examples/combat/out/server/server examples/combat/out/client/client
if test $status -eq 1
    echo 'clean: no debug-only class blocks'
end
```

**Release** must print `clean:`. **Debug** must print six or more hits. Run it in both
before trusting it — if it says `clean` in both, the patterns are wrong and the check
proves nothing.

And the instrumentation that must **survive** release:

```powershell
Select-String -Path examples/combat/out/server/server/StudioProbe.luau -Pattern '__rmark\(self' |
    Measure-Object | Select-Object -ExpandProperty Count
# expect 3: one per replicated write in Publish (phase, live, ticks)
```

Fish/Linux equivalent: `rg -c '__rmark\(self' examples/combat/out/server/server/StudioProbe.luau` (expect 3).

Note the `\(self` — the file also declares the `local __rmark = ...` helper, so a bare
`__rmark` count is 4. Three in both modes; zero in release would mean the probe's own
state does not replicate.

### MANUAL in this session

- **S39 (release)** — the client sets `hp = 999`: no error. The local value then reads
  999 (a plain-table write; release has no guard, D094). It is never sent to the server.
- **S43 (release)** — the write does not raise; the RESULT line prints the local value
  after the write (999) and the server's `server_hp_after` is unchanged (100). The client
  value diverges from the server until the server next changes that field.
- **S43b (release)** — after the server's update (`Damage(1, 7)`), the client shows the
  server's value (93). That is the overwrite: the local 999 is gone.

---

# Session C — release performance

**Build:** release, twice — as shipped, then with `--!native` on the runtime.
**Attribute:** `ExpectedClients = 1`.

```powershell
# pass 1, as shipped
./target/debug/mint build examples/combat --mode release
cd examples/combat && rojo serve studio.project.json

# pass 2 -- native. Add `--!native` to runtime/Replication.luau and rebuild, which is
# the honest version: editing out/ proves the engine's behaviour but not that the
# build keeps it.
```

Covers S46 (1,000 objects at 20 Hz) and S48 (10 minutes of churn).

**S46's load runs while its clients measure** — the server starts the 20 Hz loop, then
sends `Collect`, and only stops the loop after every client has reported. A version
that finished the load first would have the clients measuring an idle server and
reporting a healthy frame time that proves nothing.

### Expected

```
RESULT S46: PASS server_ok=true clients_pass=1 objects=1000 passes=80 writes=80000
            frames=241 mean_ms=16.68 worst_ms=38.10 client_mean_ms=Player1:16.66 build=release
```

Record both numbers for both passes:

| pass | server mean | server worst | client mean | client worst |
|---|---|---|---|---|
| as shipped | | | | |
| `--!native` | | | | |

A mean near 16.7 ms is 60 fps and means the load is not the bottleneck. A mean that
climbs with player count means batches are rebuilt per player rather than once per
flush. A `worst_ms` above ~50 ms at 1,000 objects is a frame spent building ops; if
`--!native` does not move it, the cost is allocation, not interpretation.

### S48 — the 10-minute memory check

The probe prepares a 10-object world and records `RESULT S48: MANUAL prepared live=10
churn=10/s`. Then leave it running for ten minutes and watch
**View > Developer Console > Memory**. Note the number at t=1 min and t=10 min.

**Registry counts (use these, not only Developer Console).** The probe also prints, at start,
every minute, and at the window end, `REGISTRY S48 … server roster=N live_objects=M
tracked_players=… syncing_players=… pooled_available=… churned=…`. Each client prints
`REGISTRY S48 … client replicas=N` once a minute. `live_objects` = `roster + 1` (the
`StudioProbe` singleton is a replicated object). Over the run, roster, live_objects,
tracked_players and pooled_available must stay flat while `churned` climbs by 10 a second.
A rising live_objects or pooled_available is a leak. Paste the first and last REGISTRY lines.
**Owner-reported registry run:** 6000 churned in 10 minutes; roster=10, live_objects=11
(including the replicated probe singleton), tracked_players=1, pooled_available=990 flat,
and client replicas=10 flat. Process memory rose 8–10 MB, noise at this scale; no leak
was shown. Registry counts are stronger evidence than process memory, not proof of no leaks.

`Churn` creates and destroys through the pool, so a steady climb means a destroyed
record or replica is still referenced — the registries are arrays plus weak tables, so
this would be a real leak rather than GC pressure. Do not run this in debug: the shadow
table doubles the per-object cost and the auditor walks every object every few seconds,
so the profile is not the one users get.

### S49 — replication measurement (after Round 3)

Rojo-sync `examples/replication-measure/studio.project.json` after building the
project with `mint build examples/replication-measure` (select debug or release
as instructed for the session). Use a local server and **two silent clients**.
The standalone `Measurement` Script waits for both clients' Ready snapshots, then
prints `S49 ready`, an `S49 idle` row and an `S49 loaded` row. Defaults are 1000
objects, 3 changing fields, 20 Hz, 20-second windows; set Script attributes
`Objects`, `Fields` (1–3), `ExpectedClients`, `WindowSeconds` before Play to
change them. The load begins only after idle and initial creates settle. It cleans
up afterwards. No paste-in scripts; clients should not print per object.

Record the server and client S49 rows, Studio version, build mode, N/M/client count, server and
client frame time, and Roblox Developer Console Network send/receive rates for
idle and loaded windows. Copy the actual values; the estimate excludes engine
framing/compression and is not a measured byte count. Also record the target
frame-time and traffic budgets chosen by the owner. This probe is prepared and
headlessly built/analyzed; **not yet run in Studio**.

---

# What to paste back

**The PROBE SUMMARY block** from the server pane, and any red error text. That block
already repeats every `RESULT` and `MANUAL` line plus a `TOTALS:` count, so the rest of
the log is only needed when something is red.

- Session B: also the output of the PowerShell grep, and the `__rmark` count.
- Session C: the two frame-time rows and the two memory readings.

If a check prints `FAIL`, the numbers on the same line are the report — paste the line
rather than summarising it. `RESULT` lines are designed to be diffable between runs.

## Known gaps, stated so they are not mistaken for passes

- **Historical (superseded in Round 3): per-class replication rate was not implemented.** `@replicated(rate=N)` is parsed and
  recorded, but every class flushes at the server's Heartbeat (D084). S46 therefore
  measures the un-throttled path; do not read it as a rate-limit test.
- **`stats().batches` counts messages, not ticks.** A "batches per second" figure derived
  from it is a message count.
- **Ready is limited client-side, not server-side** (`READY_INTERVAL = 3`). S47's spam
  shows the server stays responsive; it does not show a per-player quota, because there
  is none.
- **S47-style real join/rejoin is possible locally** by adding clients while the server runs; the optional recipe remains unrun. S47 itself is not a same-player rejoin test.
- **Not covered by R2 (stated, not passed):** server-initiated kick, network timeouts,
  same-player rejoin, and a recorded `--!native` comparison for S46. S48's memory check is
  process-wide; the owner-reported registry counts above remained flat.


## Round 3 additional System lifecycle probe — partially unverified

In a disposable place, build a server System and a shared System with yielding
`_ready`, `on Startup`, `on Heartbeat`, `on Shutdown`, and an `on <signal>` handler.
Log each callback and its side; include a dependent System and a separate peer.
Start a server and two clients: verify dependency-ready completion precedes the
dependent, peers can overlap, and shared Systems initialize independently on both
sides. Close the server and record reverse-order Shutdown, warnings, elapsed wall
time and maid disconnection; test a handler that yields longer than a deliberately
short `shutdownTimeout`. On a client, destroy the generated LocalScript and check
its managed connection disconnects; separately disconnect the player and observe
whether `Destroying` is delivered before the client VM exits. Repeat in debug and
release and paste the output, Studio version and timing. This is a recipe, **not a
pass**; platform timing and client-disconnect delivery remain unverified.


## Round 3 additional replicated System probe — partially unverified

Build a disposable project containing a server `ScoreSystem` with a replicated
`score` and a client Startup handler that connects `ScoreChanged` and `onReady`
before reading the value. Start the server and client A, change the score on the
server, then join client B after the change; change it again. Record Studio version,
debug/release mode and timestamped server/client output. Each client should print
one readiness event after the snapshot with its current score, then Changed events
with the new and old values in order; B's first value should be the late-join score.
Check an early debug read warns once per field, a debug client write errors at the
caller, and a release write remains local and is overwritten by the next server
update. A client must never change the server or the other client. This is an
unrun recipe, not evidence of engine behavior.

### S50 — Windows native build, paths and watch (deferred; owner no longer on Windows)

This is not a Studio check and is deferred until a Windows owner is available.
Keep the existing D082/D083 automated regressions green. On a Windows machine, record OS version and versions of Rust, Mint, Rojo, Lune
and luau-lsp. Follow `docs/WINDOWS.md`: build and check combat, build the Rojo
place, and inspect generated output paths and LF line endings. Start `mint build
examples/combat --watch`; edit a source, save via the normal editor (including an
atomic save), rename it, delete it, and restore it. Record each rebuild/diagnostic,
whether watch recovers, and any `\\?\` paths. Stop with Ctrl+C, do a clean build,
and paste the output. Do not claim Windows verification from Linux/WSL alone.

### S51 — Arena singleton and bound-view lockstep (Round 3; owner-verified 2026-11-16)

Build `examples/arena` in the requested mode and Rojo-sync
`examples/arena/studio.project.json`. On the server `ArenaProbe` Script, set
`ExpectedClients = 2` for A or `1` for B, and `Only = "S51"` if filtering.
The probe waits for both Mint startup and clients whose ScoreSystem snapshot and
frame settle policy are ready; it then uses the existing ProbeProtocol/ProbeBus
Prepare/Armed/Collect/Result exchange. The server calls the compiled
`ScoreSystem.AddScore(1)` and the compiled Enemy damage method. Each client reports its new score,
enemy health, bound view health, readiness, replica count and bound view count. Expected: `RESULT S51: PASS clients=2
score=<server prior score + 1>` (A), or `clients=1` (B), with each client
reporting matching score, health decreased by 10, `view_hp=hp` and `replicas=views`; `build=debug runtime_debug=true`
in A and `build=release runtime_debug=false` in B. Any FAIL includes observed
and expected values; paste the server `PROBE SUMMARY` and client lines. This
checks one update and current binding counts, **not** a late join or removal.
Rojo build, both analyzers and the real-script Lune harness (normal, slow and
leaving clients; missing-Once and missing-score mutations) pass in debug and
release. Owner-verified in debug and release on Studio/Vinegar, 2026-11-16.

### S52 — Bound-view cleanup (Round 3; owner-verified 2026-11-16)

Use the same `examples/arena/studio.project.json` as S51. With `Only` empty,
S52 follows S51; set `Only = "S52"` to run it alone. The server ensures a
compiled Enemy exists, then calls `WaveSystem.RemoveFirst()` after clients arm.
Expected: `RESULT S52: PASS clients=2 removal and view cleanup observed` for A,
or `clients=1` for B. Each client must report the same enemy id with
`replica_removed=true view_removed=true`; a leaving client yields PARTIAL, not
PASS. `scripts/check-r9-arena-probe.sh` runs the real scripts in both modes,
including slow/leaving clients and a mutation that suppresses Destroy. Studio
results were owner-verified in Studio/Vinegar on 2026-11-16.

### S53 — Singleton late join and Changed order (Round 3; owner-verified 2026-11-16)

Build debug or release, sync `examples/arena/studio.project.json`, set the server
`ArenaProbe` attributes `ExpectedClients = 2` and `Only = "S53"`. Start a local
server with client 1 only. Once server Output prints `S53 late-join-ready
score=<N>: add client 2 now`, add client 2 via Studio's local server controls.
The server waits for the late client's snapshot and the normal frame-settle
policy, then arms both clients and increments the singleton through compiled Mint.
Expected server result: `RESULT S53: PASS clients=2 snapshot=<N> changed=<N+1>`.
Each client should report `before=<N> after=<N+1> ready=1 events=1 old=<N>
new=<N+1>` and equal replica/view counts. The explicit `ExpectedClients=1`
configuration prints SKIP, not PASS. A virtual-clock Lune harness stages an
actual second client after the update, in both modes; a no-score mutation fails.
Owner-verified late join on 2026-11-16; see the Round 3 owner results above.

### S54 — Yielding System readiness and shutdown order (Round 3; owner-verified 2026-11-16)

Sync `examples/arena/studio.project.json`; `Only = "S54"` runs this server-only
check. `ProbeLifecycleBase._ready` yields, then sets `ready`; dependent System
reads it in its own `_ready`. Expected summary: `RESULT S54: PASS yielding base
ready before dependent`. Then press **Stop** on the Studio server and capture the
separate `RESULT S54-SHUTDOWN: PASS dependent,base` line emitted during
BindToClose, after the summary. A missing line or FAIL is not a pass; record the
elapsed stop time and any Studio timeout/warnings. The debug/release Lune harness
runs the generated bootstrap and simulated BindToClose; mutations that suppress
base readiness or corrupt shutdown order fail. Owner-verified shutdown order on 2026-11-16 using normal Play and Stop. Total
shutdown time, timeout and client disconnect/cleanup remain unverified.

### S55 — Composition, ownership, interface and component traceback (owner-verified 2026-11-16)

Sync the arena Studio project with `Only = "S55"` or leave `Only` empty. This
server-only probe instantiates a compiled `ProbeHost`, waits for its ready hooks,
checks the delegated `Add(4) = 5` and `ProbeContract.is/cast`, deliberately calls
`ProbeMixin.Explode`, then destroys the host. Expected `RESULT S55: PASS hooks,
delegate, interface is/cast and component traceback`. The recorded order must be
`component.init,host.init,component.ready,host.ready,host.destroy,component.destroy,owned.destroy`.
An intentional `S55 component traceback:` line names the generated ProbeMixin
module and is not an unexpected error; map its location with `mint map` and expect
`examples/arena/src/ProbeMixin.mint:14:5`. The debug/release headless harness
checks the same generated modules, code mapping and negative controls for the
owned cleanup and component traceback. Owner observed top frame `ProbeMixin:14` on 2026-11-16.

### S56 — Two replication class rates (owner-verified 2026-11-16)

Sync the arena Studio project with `Only = "S56"`, one client minimum (two for
session A). The server creates one compiled `ProbeFast` at 20 Hz and one
`ProbeSlow` at 5 Hz; it mutates both every Heartbeat while clients measure for
four seconds. Expected `RESULT S56: PASS clients=<N> rates=20Hz,5Hz`. Each client
prints `fast=<F> slow=<S> window_s=4` with F >= 10, S >= 3, and F >= 2*S; these
are conservative relative checks, not an exact real-network throughput promise.
The objects are destroyed afterward. The debug/release simulated multi-client
harness passes, and disabling due-rate filtering fails this specific check.
The owner observed fast=81/slow=20 in debug and fast=78/slow=20 in release; broader network performance remains unverified.

### S57 — `is` narrowing in generated Studio modules (owner-verified 2026-11-16)

Run the arena probe with `Only` empty: expected `RESULT S57: PASS narrowed host=7
nil=0`. `ProbeNarrow.Read` contains a strict interface-or-nil test against
`ProbeHost`; it is compiled into the shadow cast on the same line. Inspect that
generated module in Studio and map its lines back with `mint map`. Headlessly,
`check-r9-arena-probe.sh` analyzes the generated module with both solvers,
whitelisting only the known generated `LocalShadow`; removing the cast produces
an analyzer TypeError, and a runtime mutation produces S57 FAIL. S57 itself passed in Studio on 2026-11-16; the separate editor/analyzer interaction is not claimed.

### S58/S58I — Arena idle/load measurement (owner-verified 2026-11-16)

Set `Only = "S58"`, `ExpectedClients = 2` and use the release build. The probe
pauses automatic waves, resets the roster and creates 40 compiled Enemy objects;
after clients arm it damages all of them every quarter second for the four-second
measurement window. `RESULT S58: PASS clients=2 population=40` only certifies
replica/view counts, not a performance budget. Each client must print
`start=40 replicas=40 views=40`. The server prints `S58 server frames=... avg_ms=...
max_ms=... objects=40 ops_s=... values_s=... est_bytes_s=... flush_us_s=...`;
clients print their frame, objects, ops, estimated bytes and apply timing. Record
numbers alongside Studio Network stats on the same machine, with windows focused
and output quiet. These are estimates and short-window measurements. The harness
passes both modes and detects a 39-enemy mutation. Studio/Vinegar measurements
were owner-reported above, but the 60 Hz cap prevents a true margin measurement.
S58 is a load probe for the nonvisual D115 skeleton, not a playable wave. The
separate ten-minute churn is S59/S60; a real playable wave remains deferred.

### S59 — Ten-minute churn (owner-verified data; corrected verdict headless-only)

**S59 owner data verified; corrected verdict headless-only (2026-11-16).**
The owner observed flat ten-minute registries and S60 PASS, but the old S59
server criterion falsely failed at 5980 churns and nine samples. See the dated
results above. The corrected script has not been rerun in Studio.

Set `Only = "S59"`, `ExpectedClients` to the actual client count, and use a
release build. The server starts after all clients arm, uses `os.clock()` for
a 600-second window, and accumulates elapsed time at ten churns per second.
It samples registry counts at the start, each elapsed minute, and at the end;
it sends those sample requests to clients and only sends Collect after the final
server sample. Clients report their received samples, then the server cleans up;
S60 checks baseline counts. Require flat roster, live objects, pool, tracked and
syncing counts; client replicas=views=10 at every sample; and at least **5700**
churns (95% of 10/s × 600s). Five percent allows scheduling jitter and a small
per-operation cost, not an absolute performance budget. Expect `RESULT S59:
PASS clients=<N> window_s=600 churned=<at least 5700> samples=11`, then S60 PASS
with server objects/pool restored to baseline and client replicas=views=0.
Process memory is context, not leak proof. The Lune real-script harness
reproduced the old failure with 101 ms churn operations, and verifies the fixed
logic, exact-rate negative control, missing final sample, no-churn and missing
cleanup in both modes; its virtual clocks are not Studio timing evidence.

### S60 — Post-cleanup registry (owner-verified 2026-11-16)

The owner observed roster=0, live_objects=1, pooled_available=32 and client
replicas=views=0 after the ten-minute run; S60 PASS. The corrected probe also
checks that the server returns to its measured pre-run object and pool baseline.

### Round 3 sessions A/B/C — Linux with Vinegar (owner-verified 2026-11-16; corrected S59 verdict headless-only)

From the repo root with the pinned tools on `PATH`, `cargo build -p mint-cli`.
Build the arena using `target/debug/mint build examples/arena --mode debug` or
`--mode release` as specified below (replace `target` with `$CARGO_TARGET_DIR` if
set). Run `rojo serve examples/arena/studio.project.json`, connect the Studio
Rojo plugin, and sync. In Studio set the server `ArenaProbe` attributes manually;
Rojo does not set them; re-set them after every Rojo reconnect. Under limited
RAM, add clients one at a time; lockstep waits indefinitely for the expected
number. Use Output for server and each client, and preserve the
whole `PROBE SUMMARY` plus the intentional S55 traceback. Studio runs under
Vinegar/Wine, so compare idle and loaded on the *same* system; do not compare
absolute milliseconds with Windows results.

**A — debug, two clients.** Set `Only = ""`, `ExpectedClients = 2`; start a
local server and two clients. Wait for `build=debug runtime_debug=true`, and for
`PROBE SUMMARY`. Expect S51, S52, S54–S58 and S58I PASS (S53 and S59/S60 are
separate runs); client S51/S52/S56/S58 numbers must match their documented
criteria. S55 intentionally catches and prints a traceback. Stop the server and
expect `RESULT S54-SHUTDOWN: PASS dependent,base`. Run `Only = "S53"` separately:
start only client 1, wait for `late-join-ready`, then add client 2 and expect S53
PASS on both. Missing client, FAIL, PARTIAL or red error is not a pass.

**B — release, one client.** Rebuild release and resync. Set `Only = ""`,
`ExpectedClients = 1`; expect `build=release runtime_debug=false`, the same
S51/S52/S54–S58/S58I PASS and S54-SHUTDOWN PASS, all with one client. Scoped
release grep: `rg -n -g '!**/Mint/**' -- 'mint:debug|__debug = true' examples/arena/out/server examples/arena/out/client examples/arena/out/shared` should have no matches in generated project modules; runtime vendor or shared runtime diagnostics are not evidence of generated debug code. Run S53 only with two clients as in A; it is SKIP with one.

**C — release performance.** Set `Only = "S58"`, `ExpectedClients = 2`. Both
clients report S58I idle and S58 loaded averages and `loaded_idle_ratio` on the
same machine, plus counts and replication report. Capture those and Studio
Network stats; set a budget from measured idle/load data, not an absolute threshold.
Then set `Only = "S59"`, run the chosen client count for ten minutes and check S59/S60 and
registry lines as above; compare process memory only as coarse context. The
current D115 arena is a nonvisual, non-spatial gameplay skeleton: S58/S59 are
load/churn tests, **not** a playable-wave or anti-cheat test. Full wave play,
frame/memory comparison and geometry remain deferred until D115 is implemented.
