# Mint explain probes (Round 9)

A small server-only place for one Studio sitting. It shows what Mint prints in
Studio's Output when a handler raises an error, in a debug build and in a
release build, and it measures the cost of a debug frame handler.

- `src/ProbeTicker.mint` has an `on Heartbeat` handler that raises on request:
  once by reading a field of a nil `target` (line 11), once with an `error` of
  its own (line 14).
  `mint check examples/explain` reports the first of the two
  (`Value of type 'ProbeTicker?' could be nil`, line 11): the mistake is in
  the project on purpose. `mint build` does not run the analyzer and builds.
- `src/ProbeLoadA.mint`, `ProbeLoadB.mint`, `ProbeLoadC.mint` are the load for
  the timing: A notes the clock, 2000 objects of B run their handler, C adds up
  the time. The three handlers have the same rank and run in name order.
- `src/ProbeBullet.mint` (pooled) and `src/ProbeEnemy.mint` are for the two
  runtime lints that `mint.config` sets: `use-after-destroy = warn` and
  `double-destroy-pooled = deny`.
- `studio/ExplainProbe.server.luau` is the probe. It prints `RESULT S65` to
  `RESULT S72` and one `PROBE SUMMARY` block. It reads no attribute and needs
  no player.

Build the two place files (fish, repository root, `mint` and `rojo` on `PATH`):

```fish
mint build examples/explain --mode debug
rojo build examples/explain/studio.project.json -o explain-debug.rbxlx
mint build examples/explain --mode release
rojo build examples/explain/studio.project.json -o explain-release.rbxlx
```

Open a file in Studio, show the Output window, press **Run** (F8), wait for
`PROBE done`. The steps and what to paste back are in
[docs/STUDIO_TODO.md](../../docs/STUDIO_TODO.md), "Round 9 Studio sitting".

`bash scripts/check-r9-studio.sh` builds both modes, builds the place files,
analyzes the probe with both solvers and runs it in Lune against a stand-in
DataModel (`tests/runtime/explain_studio_harness.luau`), with three controls
(the Output cannot be read; the Output loses the report; every module has its
own `_G`). That run is not a Studio run. The owner ran both files in Studio
afterwards and all eight probes passed in each; the results and the Output are
in `docs/STUDIO_TODO.md`, "Round 9 Studio sitting".
