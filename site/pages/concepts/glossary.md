# Glossary

The words this site uses, with the meaning they have here.

| Term | Meaning |
|---|---|
| **bootstrap** | The generated script of each side (`MintBootstrap`) that loads the classes and runs the start-up sequence. |
| **class** | What a `.mint` file declares: fields, methods, signals and handlers. Compiled to a Luau module with a metatable. |
| **client view** | A client object created for each replica of a server class, declared with `@bind`. |
| **component** | A file with `extends Component`: a reusable part that `use` compiles into a class. Not to be confused with `@component`, which binds objects to tagged Roblox instances. |
| **debug build, release build** | The two outputs of the same source. Debug adds checks and reports; release has none of them. |
| **facade** | The generated module through which one side sees a class of the other side: its remotes, or its replicas. |
| **gate** | The repository's full check, `scripts/check-all.sh`. Everything this site calls "checked" is checked there. |
| **generated Luau** | The Luau a build writes into `out/`. |
| **handler** | A member declared with `on`: code that runs when a signal or an event fires. |
| **header** | A line at the top of a `.mint` file that describes the class as a whole (`className`, `extends`, `tags`). |
| **lint** | A check whose level the project chooses: `allow`, `warn`, `deny` or `forbid`. |
| **Lune** | A headless Luau runtime. The project's tests run generated code in it, with stand-ins for Roblox services. |
| **luau-lsp** | The Luau language server and analyzer. Mint uses it to check types. |
| **maid** | A cleanup container available inside a class; what it holds is cleaned when the object is destroyed. |
| **plugin** | A compiler extension switched on in `mint.config`: `input`, `component`, `replication`. |
| **pool** | A store of destroyed objects of a `pooled` class, for reuse. |
| **ready phase** | The asynchronous step after construction in which `@ready` fields are set, handlers are connected and `_ready` runs. |
| **remote** | A `static func` marked `@remote`, callable from the other side. |
| **replica** | A client's read-only copy of a replicated server object. |
| **replicated field** | A field marked `@replicated`: its value is sent to every client. |
| **Rojo** | The tool that syncs files on disk into Roblox Studio. |
| **runtime** | The Luau modules Mint copies into `out/shared/Mint`: scheduler, signals, object base class and so on. |
| **side** | Where code runs: `server`, `client`, or `shared` (both). |
| **signal** | A named event of an object or a System, declared with `signal`. |
| **sitting** | One session in which the project's owner ran checks in Roblox Studio and recorded the results. |
| **source map** | The stored relation between positions in generated Luau and positions in `.mint` files. |
| **System** | A file with `extends System`: a singleton with start-up and shutdown. |
| **tag** | A label on a Mint object, declared with `tags` or added at run time. |
