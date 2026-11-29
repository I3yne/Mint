# Debugging

Mint tries to tell you three things about a problem: **where** it is in your `.mint` file, **what** was observed, and **how sure** Mint is about the cause. It does not guess a cause and present it as fact.

## At build time

```mint error=MINT0320 id=typo
--!strict
className Wallet

var Balance: number = 0

func Deposit(amount: number)
    Balanse += amount
end
```

```text diagnostic=typo
error[MINT0320]: unknown name 'Balanse'; did you mean 'Balance'?
 --> src/Wallet.mint:7:5
  |
7 |     Balanse += amount
  |     ^^^^^^^
  |
  = possible causes (Mint cannot tell which applies; check each):
    - the name is misspelled
    - the local, member or class has not been declared
    - the class exists but is not visible from this side
    - it is a Roblox global or service that Mint's data does not list

error: 1 error reported
```

An error has a code, the place, and either a fix (when the rule and the cause are certain) or a list of possible causes (when Mint cannot know which applies). `mint explain MINT0320` prints the long form, and the [error catalog](../reference/errors) has every code with its certainty.

A build with errors writes nothing. All errors are listed in one run, in file and line order.

## Type errors

Mint does not check types. `mint check` builds and then runs luau-lsp on the generated Luau, and reports what it finds at your `.mint` lines, as `Luau.TypeError` and similar. In the [editor](./editor) the same happens while you type.

## When the game runs: debug builds

In a debug build, code that Mint starts is wrapped, so an error becomes a report in the Output:

```text
[MINT2001] Mint scheduler: a Heartbeat handler of Ticker raised an error
  where: src/Ticker.mint:7, in Ticker.Heartbeat
  error: out/shared/Ticker:7: attempt to index nil with 'ticks'
  possible causes (Mint cannot tell which applies; check each):
    - field `target` is declared `Ticker?` and is read on line 7; `ticks` is a member of that class
  traceback:
    out/shared/Ticker:7 function __on_Heartbeat_0
    out/shared/Mint/Scheduler:83 function dispatch
```

(The example of the error catalog for `MINT2001`.)

- `where` is the `.mint` file and line.
- `error` is the message of the Luau VM, unchanged.
- `possible causes` lists what Mint can see in that method that could be nil or unchecked. It may be none of them. If the error was raised with `error(...)` or `assert`, the report says that Mint has no hints.

What is covered:

| Code | Raised in |
|---|---|
| [`MINT2001`](../reference/errors#MINT2001) | a frame handler (`on Heartbeat` and the others) |
| [`MINT2002`](../reference/errors#MINT2002) | a start-up phase handler |
| [`MINT2003`](../reference/errors#MINT2003), [`MINT2004`](../reference/errors#MINT2004) | the start-up or shutdown of a System |
| [`MINT2005`](../reference/errors#MINT2005) | a remote handler |
| [`MINT2006`](../reference/errors#MINT2006) | a bound view's constructor or `Destroy` |

In all of these the error is contained: the other objects, handlers and Systems still run.

**Not covered:** an error in code that Mint does not start. A callback you gave to `task.spawn` or `task.delay`, a function connected to a signal with `:Connect`, a method called from a plain Luau script. Those errors are printed by the engine, with the line of the generated file; the next section turns that into a `.mint` line.

## From a Studio traceback to your line

Methods keep their line numbers, so `out/shared/Ticker:7` in a traceback is line 7 of `Ticker.mint` when it is inside a method. For anything else:

```sh
mint map out/shared/Ticker.luau:7
```

prints the `.mint` file, line and column. It needs the project to be built.

## Runtime lints

A debug build also watches for a few conditions that are not errors by themselves, such as a field read after `Destroy` or a second `Destroy` of a pooled object. Each has a level you choose; see [Strictness and lints](./lints).

## Release builds

A release build has none of the reports and none of the checks; that is the point of it. Errors in frame handlers are still contained and print one line that starts with `Mint scheduler:`. Reproduce a problem in a debug build before you study it.

## What a debug build costs

Reports are prepared at build time and looked up only when an error happens, but the wrapping itself costs time in every frame handler. In the one Studio measurement of this (2000 objects, one run), a handler call took 209 ns in the debug build and 79 ns in the release build. See [Performance notes](../concepts/performance) for what that number does and does not mean.

## Verified

The reports are covered by headless tests in Lune. In Roblox Studio (one server-only session, debug and release) the owner saw `MINT2001` for an indexed nil and for an `error(...)` call, the two runtime lints `use-after-destroy` and `double-destroy-pooled`, and the release build's one-line messages. **Never seen in Studio:** `MINT2002` to `MINT2006`, every other runtime lint, anything on a client, and an uncaught error. See the [verification status](../project/verification#debugging).
