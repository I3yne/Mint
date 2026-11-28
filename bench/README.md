# Benchmarks

From the repository root, run `tools/lune run bench/features.luau` and `tools/lune run bench/scheduler.luau`. Features compares simplified construction, lookup, private call, guarded reactive-write and tag lookup patterns, and compares System-shaped module-table field read/write and method calls to static access. Scheduler exercises the actual runtime with a mocked RunService and prints median per-call times for 1k/10k/50k objects, comparing debug per-instance pcall and release per-batch pcall. These are microbenchmarks, not gameplay or Studio predictions.

Studio companions are `studio/features.server.luau` and `studio/scheduler.server.luau`. Follow S04/S05 in `docs/STUDIO_TODO.md`, in an isolated place. Repeat interpreter and native tests and report Studio, hardware and profiler details. Do not infer Roblox performance from the sandbox Lune measurements.

`scripts/bench-explain.sh` (add `--arena` for the sizes of `examples/arena`) builds `tests/fixtures/r9-errors` and runs `bench/explain.luau`: the size the runtime explain engine adds to a debug build, the cost of a method call with and without the recorded facts, the load-time cost per class, and the cost of one report (Round 9). Lune numbers; not a Studio prediction.
