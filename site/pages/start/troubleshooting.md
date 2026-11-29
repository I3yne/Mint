# Troubleshooting

Problems that actually happened while Mint was built and used, and what fixed them.

## The build

**`error[MINT0602]: cannot read Rojo project`.** Mint needs the Rojo project file named by `project` in `mint.config` to write `require` paths. Create the project with `mint init`, or point `project` at your own file.

**A build prints errors and `out/` did not change.** That is by design: a build with any error writes nothing. Fix the errors; they are all listed, in file and line order.

**`unknown name` for a class that exists.** Either it is on the other side (a client file cannot use a server class, and the reverse), or the class name differs from the file name because of a `className` line. `mint explain MINT0320` lists the causes.

**A class name is refused as colliding with a global** (`MINT0111`). Names of Roblox and Luau globals cannot be class names. Choose another name.

## Tools

**`mint doctor` exits with 2.** It prints what is wrong: a missing source directory, project file or definitions file, a tool it cannot run, or a tool with another version than the pinned one. A different version is a warning in spirit: Mint is tested with Rojo 7.7.1 and luau-lsp 1.70.1, and nothing is known about others.

**`mint check` cannot run luau-lsp or Rojo.** Put both on your `PATH`, or name the analyzer in `analyzer` in `mint.config`. `mint build` needs neither.

**`mint check` prints a `note:` line about SignalPlus.** The line counts the type errors luau-lsp finds in `out/shared/Mint/vendor/SignalPlus.luau`, the signal library Mint ships unchanged, at lines the project has on record (15 in a new project). They are not about your code, they are not counted as warnings or errors, and `--deny-warnings` passes. A type error at any other line of that file is reported as an error.

**`out/.luaurc` is gone and a build does not bring it back.** A build writes it only for a project whose `mint.config` says `typeStrict = true`. A project created by an earlier version of `mint init` has `typeStrict = false`: change the line, and the next build writes the file.

**The fish shell.** The repository's `tools/env.sh` is a Bash file; do not `source` it in fish. Use `fish_add_path` for the directory that holds `mint`. Scripts of the repository are run as `bash scripts/<name>.sh`, and the exit status in fish is `$status`.

## After updating Mint

**The game behaves like the old version.** The runtime modules are built into the `mint` program. After `git pull`, install again and rebuild the project:

```sh
cargo install --path crates/mint-cli --locked
mint build
```

**Studio runs the wrong mode or old code.** `out/` is stale. Build again; `out/shared/MintBuildInfo.luau` says whether the files are a debug or a release build.

## The editor

**One line says "type checking is paused".** While the project has a Mint error anywhere, Mint generates nothing, so luau-lsp has nothing new to check. Files whose text changed since the last good build show this note on line 1 instead of type errors. Fix the Mint errors and it goes away. The same note appears when the project has not been built yet: run `mint build` once.

**No type errors, hover or completion inside functions.** Those come from luau-lsp. It needs to be found, it needs the definitions file named in `mint.config`, and it needs Rojo for the sourcemap. The server says once, in a message, which one is missing.

**Zed: the extension does not install.** The reason is in Zed's log (`zed: open log`). See [Editor setup](../guide/editor).

## Roblox Studio

**The Command Bar shows zeros or `false` for Mint state.** The Command Bar has its own copy of every module. Read state from a Script in the running game.

**Timers fire late right after Play.** Studio delays frames for the first seconds of a session. Wait a few seconds before judging timing.

**A client never receives replicated objects.** In a debug build, the client's Output names the reason. A class that the client does not know, or start-up code that reads replicas before replication has started, were the two causes met in practice. Connect to `Added` or use `onEach` in `on Startup`, and do not read replicas before that.

## Windows

- Use forward slashes for paths in `mint.config`.
- Avoid two files whose names differ only in upper and lower case.
- Mint reads files with CRLF or LF line endings and with or without a byte order mark; it writes LF.
- The compiler and its tests run on Windows in the project's CI. The full set of checks does not, and `mint build --watch` has not been verified there.

## Still stuck

`mint explain <code>` prints what a diagnostic means. The [error catalog](../reference/errors) has every code. This is a personal project without support; see [Contributing](../project/contributing).
