# Design decisions

The project keeps a log of its decisions, each with the question, the choice and the reason: `docs/DECISIONS.md` in the repository, numbered D001 onwards. This page retells a selection in plain words. The log is the authority; where this page and the log differ, the log is right.

## The compiler

**Mint does not check types (D123).** Luau's own analyzer is run on the generated code and its findings are mapped back to `.mint` lines. A second type checker would be large, would disagree with the first, and would be wrong in new ways. Mint checks only the rules of its own constructs.

**Generated methods stay on their lines.** A method body in the output is on the same lines as in the source, and everything Mint adds goes on the header line or below a marker at the end. A traceback in Studio then needs no tool to be read. The cost is long generated lines. See [Compilation model](../concepts/compilation).

**A build with an error writes nothing.** `out/` always holds the last build that compiled, never a half-written one.

**A build stamp says which mode `out/` is (D089).** A Studio session once tested a release build while everyone believed it was a debug build: the files were stale. Since then every build writes `MintBuildInfo.luau`.

**Source files are normalised when read (D083).** A byte order mark and CRLF line endings are removed and nothing else, so the same project compiles the same way on Windows and Linux.

## Diagnostics

**A diagnostic says how sure it is (D124).** Every code has a certainty: definite, probable or possible. A concrete fix is offered only for a definite one. The others list possible causes and say that Mint cannot tell which applies. An over-confident wrong fix is worse than no fix.

**Lints have a floor (D125).** The levels are `allow`, `warn`, `deny` and `forbid`, and `forbid` cannot be lowered by anything more specific. An inline `allow` needs a written reason.

**Run-time causes come from what the compiler saw (D162).** In a debug build each class carries a small table of facts: which places in which method can produce nil or an unchecked value. When an error is caught, the report lists the facts of that method as possible causes. They are things Mint knows, labelled as possible, and never a guess about what happened.

**Runtime lints get their level at build time, in debug builds only (D164).** A release build does not read levels and behaves as it did before the lints had them.

## The runtime

**Start-up never waits for the game to load on the server (D046).** The first Studio session showed a server that started nothing: it was waiting for `game.Loaded`. The server bootstrap has no such wait now, and the client's wait is bounded and prints a warning when it expires. A silent stall is the worst failure for someone debugging.

**One failing object must not freeze its class (D047).** A release build calls all objects of a class in one protected call per frame. When that call fails, the scheduler switches that class to one call per object until a whole pass succeeds, reports the failing object once, and keeps the others running.

**Timers use one clock (D049).** A timer has an absolute deadline on a monotonic clock. It does not add up frame times, so it cannot drift, and it never fires early.

**Input sends a release only for a press it saw (D050).** The engine reports cancellations that no press preceded, for example when a binding is removed. Passing them on produced releases without presses.

**`--!native` on the scheduler is a switch, not the default (D051).** One Studio measurement showed the scheduler 17 to 26 percent faster with it in a release build, less at larger sizes. That is one machine, one Studio version and a trivial handler, and native code has costs outside the measured window. So it is `nativeScheduler = true` for those who measure their own game.

**Luau's `read` modifier stays off (D048).** Studio's analyzer rejects it in the place Mint would emit it.

## Replication

**The server is the only writer.** Clients receive replicas and cannot change server state through them. In a debug build a replica is a guarded proxy that raises on a write (D090); in a release build it is a plain table and a write changes that client's copy only (D094). Clients ask through remotes.

**A struct argument must have exactly the declared fields (D065).** The documentation once said so while the code checked only that the declared fields were there, so a client could add a field of its own. It was found while writing a Studio test step, and fixed.

**The metatable check is on the sender (D068).** The engine drops metatables in transfer, so the server can never see one. The check helps the author of a debug client find a confused payload; it is not a defence, and a headless test that had claimed otherwise was corrected.

**Tagged instances and components are separate things (D098).** `@component("Tag")` binds objects to Roblox instances at run time and keeps its name from before; `Component` as a base is composition at compile time, and the annotation is refused on it.

**System cycles stay errors (D100).** Two Systems that need each other have no start-up order. Mint does not pick one.

**Per-class snapshot chunks are not built (D114).** The annotation is accepted so that old code compiles, a lint says that it does nothing, and the documentation does not present it as working.

## The editor

**The grammar for Zed is written for Mint (D141).** A Mint file is not a Luau file: to a Luau grammar most of it would be one error. The Tree-sitter grammar is Mint's own and borrows the statement and expression rules of two Luau and Lua grammars, with credit.

**Type errors pause while the project does not compile (D150).** Nothing new can be generated then, so luau-lsp would be checking old code against new text. Files that changed show one note instead of wrong errors.

**No LSP library (D135).** The language server has its own small message layer on top of a JSON library.

## Honesty

**The README is written against the code (D054).** Every command, configuration key and setting it names was checked against the program's own argument parsing and configuration reader, because the usage texts were incomplete.

**The Lune benchmarks must not predict Studio (D023).** They measure another virtual machine build on another host. Numbers that matter are measured in Studio and reported with their conditions.

**Headless checks do not stand in for Studio (D106).** Lune runs, the analyzer and mutation checks gate the work; they do not establish real network timing or what happens when a client disconnects. Those are recorded as open until a Studio session is run and written down.

## This site

**The site is separate from the project's working documents (D165).** `docs/` holds plans, logs and checklists written for the people building Mint. The site is written for people using it.

**Whatever has a machine-readable source is generated (D166).** The error catalog, lints, configuration keys, command line, plugin list and runtime API on this site come from the same data the compiler uses, and the gate fails when a page is stale.

**Generated Luau is never typed by hand (D168).** A block that shows compiler output is written by the compiler and refreshed by the gate.

**English is the source; Thai is a translation marked as unreviewed (D167).** A Thai page records the hash of the English page it was translated from, and shows a notice when the English page has changed since.

**No tracking (D169).** Search runs in the browser. The site loads no external font or script and has no analytics.
