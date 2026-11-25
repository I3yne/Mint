# The Mint language server (`mint lsp`)

`mint lsp` is a Language Server Protocol server for `.mint` files. It speaks LSP over standard input and output, so any editor with an LSP client can use it. It is part of the `mint` program; there is nothing else to install for Mint's own diagnostics.

It works at compile time only. It does not run your game and does not need Roblox Studio.

## What it does

| Feature | Who answers | Notes |
|---|---|---|
| Mint diagnostics (syntax, names, sides, replication, lints) | Mint | For unsaved text, as you type. |
| Type errors and Luau lints | luau-lsp, through Mint | Needs luau-lsp and Rojo. See "Type checking". |
| Hover | luau-lsp, through Mint | Inside function bodies only. |
| Go to definition: class names, `Class.member`, `self.member`, members of the class and its parents | Mint | Across files. Works without luau-lsp and while a file has errors. |
| Go to definition: locals and parameters | luau-lsp, through Mint | Inside function bodies only. |
| Document symbols (outline) | Mint | The class, its fields, funcs and signals. Works while a file has errors. |
| Completion, rename, references, formatting, code actions | nobody | Not implemented. |

Mint does not check types. Type checking is luau-lsp's job, on the Luau that Mint generates; Mint maps the results back to your `.mint` text.

## How to run it

```
mint lsp
```

`mint lsp --stdio` is the same thing; some editors add `--stdio` by themselves. There are no other arguments.

The server finds a project by walking up from each opened file to the nearest folder that holds a `mint.config`. Files from several projects can be open in one session. A file with no `mint.config` above it gets no diagnostics.

The server writes protocol messages to standard output and nothing else. Its log goes to standard error; most editors show it in an "LSP log" or "output" view.

It exits with status 0 after `shutdown` followed by `exit`, and with status 1 if `exit` arrives without `shutdown` or the editor closes the connection.

### A generic editor configuration

Every LSP client needs the same four facts, whatever its configuration format:

| Setting | Value |
|---|---|
| Command | `mint` with the argument `lsp` (give the full path to `mint` if it is not on `PATH`) |
| Transport | stdio |
| Files | `*.mint` (language id `mint`) |
| Workspace root | the folder that holds `mint.config` |

Written out as JSON, in the shape most clients use:

```json
{
  "command": ["mint", "lsp"],
  "filetypes": ["mint"],
  "rootPatterns": ["mint.config"],
  "initializationOptions": {
    "debounceMs": 150,
    "onChange": "save-stage",
    "buildOnSave": false,
    "luauLsp": true,
    "rojo": "rojo"
  }
}
```

The names `command`, `filetypes` and `rootPatterns` differ from client to client; look up what your editor calls them. `initializationOptions` is passed to the server as it is, and every key in it is optional.

### Options (`initializationOptions`)

| Key | Default | Meaning |
|---|---|---|
| `debounceMs` | `150` | How long the server waits after the last keystroke before it checks. `0` checks at once. Values above 10000 are read as 10000. |
| `onChange` | `"save-stage"` | Which lints are shown for unsaved text. By default a lint appears at the stage its entry in `docs/LINTS.md` names; today every lint has stage `compile`, so lints appear when the file is opened or saved, and are withdrawn from a file while it has unsaved edits. `"all"` shows every lint as you type. Errors are always shown as you type. |
| `buildOnSave` | `false` | Run the equivalent of `mint build` when a `.mint` file is saved. Off by default: the server then never writes into your project, except for one cache file (see "What it writes"). |
| `luauLsp` | `true` | Start luau-lsp for type checking, hover and definitions of locals. `false` turns all three off. |
| `rojo` | `"rojo"` | The Rojo program, used for `rojo sourcemap`. |

## Type checking (luau-lsp)

Type checking needs three things:

1. **luau-lsp.** The server runs the program named by `analyzer` in `mint.config`, or `luau-lsp` from `PATH` if there is none. It is started as `luau-lsp lsp`.
2. **Roblox type definitions.** `definitions` in `mint.config` names the definitions file. It is passed as `--definitions=@roblox=<file>`.
3. **Rojo, and a built project.** luau-lsp finds the module behind each `require` through a Rojo sourcemap, and Rojo builds that from files on disk. So the generated files must exist in the output folder: run `mint build` once, and again after adding a class (or set `buildOnSave`).

```
# mint.config
analyzer = tools/luau-lsp
definitions = types/globalTypes.d.luau
analyzerFlags = LuauSolverV2=true
```

Each `analyzerFlags` entry `NAME=VALUE` is passed to luau-lsp as `--flag:NAME=VALUE`, the same as for `mint check`. Changing `analyzer`, `definitions` or `analyzerFlags` restarts luau-lsp at the next check.

Unsaved text is type checked too: after each check, the server gives luau-lsp the newly generated Luau in memory. It does not write the output folder to do this.

### What you see

A diagnostic from luau-lsp has `source` `luau-lsp` and a code such as `Luau.TypeError`. Mint's own have `source` `mint` and a code such as `MINT0410`. When both report the same place, both are shown.

- **On text you wrote** (inside a function body): the diagnostic is on the exact words. Certainty `definite`.
- **In code Mint generated** (the constructor, type declarations, replication plumbing): there is no text of yours to point at. The diagnostic goes on the declaration the code was generated for, or on the `className` line. It is marked certainty `possible`, lists the possible causes, names the generated file, line and column, and offers no fix. It can mean a bug in Mint, or a declaration whose types do not fit together.

Certainty and the list of causes are also in the diagnostic's `data` field, for clients that can show them.

### When something is missing

Each of these is reported once per session with a `window/showMessage`, and Mint's own diagnostics keep working in every case:

| Situation | What happens |
|---|---|
| luau-lsp cannot be started | One informational message. No type checking, no hover, no definitions of locals. Not retried until the server is restarted. |
| The output folder lacks a generated file | One informational message: type checking waits for a build. It starts by itself at the first check after the files exist. |
| Rojo cannot be run, or `rojo sourcemap` fails | One informational message with Rojo's error. Retried at the next check. |
| luau-lsp exits unexpectedly | Restarted after 0.2 s, then 0.4 s; logged, not shown. The third exit within a minute stops the restarts, with one warning. |
| luau-lsp does not answer a hover or definition request within 10 s | The request is answered with nothing. |

## Limits

- **Positions that do not map are answered with nothing.** Hover and luau-lsp definitions work where the text of a function body went into the generated Luau unchanged. On declaration lines (`var`, `func` signatures, `signal`, annotations, the class header) hover answers nothing, because those lines are rewritten.
- **Hover shows Luau, not Mint.** It is luau-lsp's text for the generated code: a field appears as a member of the generated type, and so on.
- **Hover and luau-lsp definitions need text that compiles.** While a file has a Mint error, or in the moment between a keystroke and the next check, they answer nothing. Definitions from Mint's own index still work.
- **`Class.new`, `is` and `cast` have no definition.** Mint generates them; no line declares them.
- **Type errors are shown for open files only.** `mint check` reports them for the whole project.
- **A project is loaded while one of its files is open.** Closing the last one drops its diagnostics and stops its luau-lsp.
- **Cost grows with the project.** Each check runs Mint's cross-file passes over the whole project. Measured figures are in `docs/PROGRESS.md` (Round 6, M6).

## What it writes

With `buildOnSave` off, the server writes one file: `<cache>/lsp/sourcemap.json` (by default `.mint/lsp/sourcemap.json`), the Rojo sourcemap for luau-lsp, and only when type checking is on. It never writes `.mint` sources or the output folder.

## Protocol details

For people writing a client configuration or debugging a session.

**Requests answered:** `initialize`, `shutdown`, `textDocument/hover`, `textDocument/definition`, `textDocument/documentSymbol`. Any other request gets `MethodNotFound` (-32601). A request before `initialize` gets `ServerNotInitialized` (-32002); after `shutdown`, `InvalidRequest` (-32600).

**Notifications handled:** `initialized`, `exit`, `textDocument/didOpen`, `textDocument/didChange` (incremental or whole-document), `textDocument/didSave`, `textDocument/didClose`, `workspace/didChangeWatchedFiles`, `$/cancelRequest`. Others are ignored.

**Sent by the server:** `textDocument/publishDiagnostics` (with `version` for open documents), `window/showMessage`, `window/logMessage`, and, if the client supports dynamic registration, one `client/registerCapability` asking it to watch `**/*.mint`, `**/mint.config` and `**/plugin.config`.

**Position encoding:** `utf-8`, `utf-16` or `utf-32`, the first of those the client lists in `general.positionEncodings`; `utf-16` if it lists none.

**Diagnostics:** `severity` 1 (error) or 2 (warning); `code`; `source`; `message` (the text, then `help:` with a fix when Mint is sure of one, or the list of possible causes when it is not); `relatedInformation` when the client supports it; `data` with `certainty` (`definite`, `probable`, `possible`), `applicability`, `causes`, and `fix` or `lint` when present.

**Malformed input:** a message that is not valid JSON gets `ParseError` (-32700); valid JSON that is not a request, notification or response gets `InvalidRequest`. The server then continues with the next message. A message body larger than 64 MB is skipped.

**Internal errors:** if a request handler fails, that request gets `InternalError` (-32603) and the server keeps running. If a check fails inside the compiler, one `window/showMessage` says so, the diagnostics on screen stay, and the next edit is checked as usual. Both are bugs in Mint; please report them with the log.

## What has been tested, and how

- Scripted sessions against the real `mint lsp` process over pipes: `crates/mint-cli/tests/lsp_*.rs`. They run in `cargo test`, in `scripts/check-all.sh` and in CI.
- The luau-lsp parts are tested against a stand-in program (`crates/fake-luau-lsp`), because CI has no luau-lsp and its output changes between versions. What that proves is the proxy: mapping, restart, timeouts, degraded modes. It does not prove that a given luau-lsp version behaves like the stand-in.
- With the real luau-lsp (1.70.1) the server was run by hand on `examples/arena`; the results and timings are in `docs/PROGRESS.md`. That run is not repeated automatically.
