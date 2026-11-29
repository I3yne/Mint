# explain

A server-only place made for one Studio session: what does Mint print when a handler fails, in a debug build and in a release build, and what does the debug build cost?

## The handler that fails on request

```mint file=examples/explain/src/ProbeTicker.mint
@server
className ProbeTicker
var target: ProbeTicker?
var ticks: number = 0
var fault: number = 0

on Heartbeat(dt: number)
    ticks += 1
    if fault == 1 then
        fault = 0
        ticks = target.ticks + 1
    elseif fault == 2 then
        fault = 0
        error("probe failure 4711, raised on purpose")
    end
end
```

Setting `fault` to 1 makes line 11 read a field of `target`, which is nil. Setting it to 2 raises an error on purpose on line 14. The mistake on line 11 is in the project deliberately: `mint check examples/explain` reports it (`Value of type 'ProbeTicker?' could be nil`), and `mint build` builds anyway, because Mint does not check types.

The other files: `ProbeLoadA`, `ProbeLoadB`, `ProbeLoadC` time 2000 objects with a frame handler; `ProbeBullet` (pooled) and `ProbeEnemy` trigger the two runtime lints that `mint.config` sets:

```text
lint.use-after-destroy = warn
lint.double-destroy-pooled = deny
```

## Run it

```sh
mint build examples/explain --mode debug
rojo build examples/explain/studio.project.json -o explain-debug.rbxlx
mint build examples/explain --mode release
rojo build examples/explain/studio.project.json -o explain-release.rbxlx
```

Open a file in Studio and press Run. The probe script prints `RESULT` lines and a summary.

## Verified

The owner ran both files in Roblox Studio (server only, one session). All eight items passed in debug and in release: the `MINT2001` report for the nil index and for the `error` call, the two runtime lints at their levels, the release build's short messages, and the timing (209 ns per handler call in debug, 79 ns in release, 2000 objects, one run). See [Debugging](../guide/debugging) and the [verification status](../project/verification#debugging).
