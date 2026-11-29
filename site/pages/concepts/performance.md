# Performance notes

Only numbers that were measured and recorded in the repository are on this page, each with where, how and in which mode. Nothing was measured again for this site. They describe one machine each; treat them as orders of magnitude, not as promises.

## Frame handlers

The cost of `on Heartbeat` per object per frame, with a trivial handler, the scheduler calling every object of one class.

**In Roblox Studio 0.745.0.7451137** (Windows, a server Script, measured after a five second settle, median; record: decision D023 in `docs/DECISIONS.md`, Studio item S04):

| Objects | Release | Debug | Release, Scheduler with `--!native` | Debug, Scheduler with `--!native` |
|---:|---:|---:|---:|---:|
| 1,000 | 87.0 ns | 172.2 ns | 64.0 ns | 148.2 ns |
| 10,000 | 92.4 ns | 178.1 ns | 69.0 ns | 155.3 ns |
| 50,000 | 88.8 ns | 184.0 ns | 73.9 ns | 160.1 ns |

What the record concludes from these:

- The cost per object does not grow with the number of objects, from 1,000 to 50,000.
- A release build is about twice as fast as a debug build. The difference is the per-object error isolation of debug builds.
- `nativeScheduler = true` (which puts `--!native` on the generated Scheduler module) gave 17 to 26 percent in release and about 13 percent in debug.

**In Roblox Studio 0.748.0.7481526** (through Vinegar on Linux, server only, 2026-11-28, one run each; record: "R9 M7 note" in `docs/PROGRESS.md`, Studio item S70), with 2000 objects, after debug builds gained error reports: 209 ns per object per frame in debug, 79 ns in release.

## Lune is not Studio

The same benchmarks run in Lune, the headless Luau runtime the project's tests use. The record says plainly that Lune must not be used to predict Roblox: in one comparison it was about three times slower than Studio for the debug path, and across the micro-benchmarks it was faster than Studio's interpreter in some cases and slower in others. Lune numbers in the repository are evidence of ordering (release is cheaper than debug, the cost per object is flat), not of magnitude.

## Generated code

Micro-benchmarks **in Roblox Studio 0.745.0.7451137**, median nanoseconds per operation (record: D023, Studio item S05):

| Case | Interpreter | `--!native` |
|---|---:|---:|
| Constructor, fields in one table literal | 110.7 | 85.0 |
| Constructor, fields assigned one by one | 161.6 | 126.4 |
| Method call through a parent chain | 81.8 | 72.2 |
| Method call, methods copied to the subclass | 47.6 | 37.5 |
| Reactive field, plain write | 8.9 | 7.3 |
| Reactive field, guarded write | 24.3 | 8.6 |
| `HasTag` | 6.9 | 2.9 |

These are why the compiler writes constructors as one table literal and copies inherited methods into the subclass.

## Debug builds

Measured in Lune on the build machine (record: "R9 M2 note" and "R9 M3 note" in `docs/PROGRESS.md`; the record says these are not a Studio prediction):

- A debug build of `examples/arena` is 277,536 bytes of generated Luau, a release build 249,701. The module that formats error reports is 15,668 bytes, once per project.
- A method call costs nothing extra in a debug build. A frame handler is called under `xpcall` instead of `pcall`.
- A report is built only when an error is caught: about 13 microseconds with three possible causes.

## What was never measured

Replication traffic in a real game with real players; memory use; anything on a phone or a console; anything on a client. `examples/replication-measure` exists to measure replication traffic in Studio; see [its page](../examples/replication-measure) for what was recorded.
