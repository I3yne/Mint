# Limits and non-goals

What Mint does not do. Some of it is a decision; some of it is simply not built. Both lists come from the project's recorded decisions.

## Not goals

These will not be built, by decision.

- **A type checker.** Luau's analyzer checks the generated code, and Mint maps its findings back. Mint adds only rules about Mint's own constructs.
- **New expression syntax.** No lambda shorthand, no `const`, no `??` or `?.`, no getters and setters, no destructuring. Inside a function, Mint is Luau.
- **Macros, or plugins that change the syntax.**
- **Promises or `async`/`await`.** Luau functions yield.
- **Data-oriented storage** (struct-of-arrays). Objects are tables.
- **Releases, version guarantees, a package.** There are no binaries to download and no semantic versioning. You build `mint` from a clone.
- **A place in Zed's extension registry.** The extension is installed from the clone.
- **Anti-cheat.** Mint validates the shape of what a client sends. Whether the request is legitimate is the game's business. See [Replication and security](../concepts/security).
- **A game framework.** No UI library, no data store layer, no asset pipeline.

## Limits of the language

- **One class per file**, one parent per class, and no multiple inheritance.
- **A System cannot** be created, destroyed, pooled, tagged or subclassed.
- **A component cannot** have static members, `@ready` fields, dynamic or tracked tags, or replicated fields, and cannot be subclassed. A component that needs a replicated field of its host may read it only as a plain value: table values and bare uses of `self` are refused, because Mint cannot prove that nothing writes through them.
- **An owned object with `delegates`** needs an initializer of the form `Class.new(...)`, so that Mint knows the class.
- **A bound view** (`@bind`) must be a root class: no parent, no components, not pooled, and its `_init` takes no parameters. A computed write `self[key] = ...` in a view is refused.
- **`match`** matches one value against enum members. No patterns, no literals.
- **Narrowing with `is`** works for a local or a parameter in an `if` or `elseif` condition, and not when the branch assigns to that variable.
- **Methods are not values**, and a local must not have the name of a member.
- **Class names are global** to the project and must not be names of Roblox or Luau globals.
- **Nesting and expression length are limited** ([`MINT0004`](../reference/errors#MINT0004)); source files must be UTF-8.
- **Some Luau syntax is not understood by Mint's own parser.** Such a construct is reported as [`MINT0301`](../reference/errors#MINT0301) instead of being compiled wrongly.

## Limits of replication

- **Everything replicated goes to every client.** No per-player filtering, no areas of interest.
- **Clients never write.** There is no client prediction and no client-owned state.
- **At most 32 replicated fields per class**, of the sendable types only; no Instances.
- **Writes are seen where the compiler can see them:** in the class itself, through the object. A table changed somewhere the compiler cannot see needs `replicate(field)`.
- **`@replicated(chunk = n)` on a class is accepted and has no effect**; the lint [`class-snapshot-chunk-ignored`](../reference/lints#class-snapshot-chunk-ignored) says so. Use `replicationSnapshotChunk` for the project.
- **One transport.** `remoteBackend = buffer` is reserved and not implemented.
- **The server does not rate-limit a client's "ready" message.** A repeated one is ignored, because a player gets one snapshot; the three-second interval between repeats is kept by the client's code, not enforced by the server.
- **Remotes are per class.** A remote cannot be declared once and shared by several classes.
- **Two classes cannot call each other's remotes**; that is a dependency cycle.

## Limits of the tools

- **Every command has help.** `mint --help` prints the grouped list and `mint help <command>` (or `mint <command> --help`) prints one command's arguments, options, examples and exit codes; the [CLI reference](../reference/cli) mirrors it. A wrong command line prints the usage of that command and points at its help.
- **The known type errors of the vendored libraries are a list of lines.** `mint check` leaves out what luau-lsp 1.70.1 reports in the shipped Trove and SignalPlus at those lines, and says how many in a `note:` line. Another version of luau-lsp may report other lines, and those are errors.
- **`mint build --watch` is not verified on Windows.**
- **The language server** has no rename, no references, no formatting, no code actions and no completion of types. Type errors pause while the project has a Mint error.
- **`TableUtil` cannot be named in a `.mint` file**, although the module ships.
- **Debug reports cover code that Mint starts.** Callbacks you start yourself (`task.spawn`, `:Connect`) are outside them.

## Limits of what is known

- Mint has been run in Roblox Studio by one person, on a small number of machines, in recorded sessions. The [verification status](./verification) lists what those sessions covered.
- Performance figures are single runs. See [Performance notes](../concepts/performance).
- No game built with Mint has been published or played by a group of people.
