# Guides

One guide per task. Each has the same shape: the problem, the smallest Mint solution, what it compiles to, what to watch for, and what has been verified.

**The language**

- [Roblox services](../reference/services): the Roblox services a class may declare, and the side rules.
- [Classes](./classes): fields, methods, construction, inheritance.
- [Systems](./systems): singletons with start-up and shutdown.
- [Components and composition](./components): reuse without inheritance.
- [Signals and events](./signals): your own events, and the engine's.
- [Tags](./tags): label objects and find them again.
- [Pooling](./pooling): reuse objects instead of creating them.
- [Timers, tweens, springs](./timers): the three built-in helpers.

**Plugins**

- [Input](./input): named actions on the client.
- [Remotes](./remotes): typed calls between server and client.
- [Replicated fields](./replicated-fields): server state that clients can read.
- [Client views](./views): a client object for every replicated server object.

**Working with Mint**

- [Debugging](./debugging): diagnostics, error reports, source maps.
- [Strictness and lints](./lints): how much is checked, and how to choose.
- [Editor setup](./editor): Zed, any LSP client, VS Code.

**Coming from elsewhere**

- [Coming from Luau](./from-luau)
- [Coming from GDScript](./from-gdscript)

Every `mint` code block in these guides is compiled by the project's gate. The blocks of generated Luau are the compiler's real output. "Verified" at the end of each guide says how far the evidence goes: tests, a headless run in Lune, or a recorded session in Roblox Studio. The [verification status](../project/verification) has the details.
