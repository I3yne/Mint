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

For Zed there is an extension that does this configuration: see [ZED.md](ZED.md).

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
| `onChange` | not set | Which lints are shown for unsaved text. When not set, a lint appears at its stage, which `mint lints` prints in brackets: a `compile` or `post-compile` lint (today that is every lint) appears when the file is opened or saved and is withdrawn from a file while it has unsaved edits. `"all"` shows every lint as you type. Errors are always shown as you type. |
| `buildOnSave` | `false` | Run the equivalent of `mint build` when a `.mint` file is saved. Off by default: the server then never writes into your project, except for one cache file (see "What it writes"). |
| `luauLsp` | `true` | Start luau-lsp for type checking, hover and definitions of locals. `false` turns all three off. |
| `rojo` | `"rojo"` | The Rojo program, used for `rojo sourcemap`. |
| `trace` | not set | Write a trace to this file (a path), or to the server's stderr (`"stderr"`). See [Trace](#trace). |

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

### While the project does not compile

Mint generates nothing while it reports an error anywhere in the project, so luau-lsp has no new code to check. The rule for each open file:

| The file | What is shown |
|---|---|
| Its text is the text of the last check that compiled | Its type errors, as luau-lsp reported them for that check. This also holds for a file opened only after the project broke. |
| Its text has changed since then, or the project has not compiled once in this session | No type errors, and one information diagnostic on line 1 (`source` `mint`, code `type-checking-paused`): "type checking is paused: Mint reports N errors in this project (the first is at FILE:LINE) ...". |

So a type error never goes missing without a word: a file shows either its type errors or the note. The note goes away at the first check that compiles. The same note, with the reason, is shown on a file that waits for `mint build` or for a Rojo sourcemap (see the next table).

A session "has not compiled once" when the server was started, or restarted, while the project was already broken. An editor that is quit and started again starts a new server, so this is what you see after reopening the editor on a broken project.

Closing files does not lose the last check that compiled. A project stays loaded after its last file is closed, so when you close a tab, break another file and open the tab again, the tab shows its type errors and not the note. The server keeps two projects this way; see [Limits](#limits).

The note is not shown when type checking is switched off (`luauLsp: false`) or when luau-lsp could not be started; that is said once, as described below.

### When something is missing

Each of these is reported once per session with a `window/showMessage`, and Mint's own diagnostics keep working in every case:

| Situation | What happens |
|---|---|
| luau-lsp cannot be started | One informational message. No type checking, no hover, no definitions of locals. Not retried until the server is restarted. |
| The output folder lacks a generated file | One informational message: type checking waits for a build. It starts by itself at the first check after the files exist. Until then, files luau-lsp already has keep their type errors; every other open file shows the `type-checking-paused` note with this reason. |
| Rojo cannot be run, or `rojo sourcemap` fails | One informational message with Rojo's error, and the `type-checking-paused` note as above. Retried at the next check. |
| luau-lsp exits unexpectedly | Restarted after 0.2 s, then 0.4 s; logged, not shown. The third exit within a minute stops the restarts, with one warning. |
| luau-lsp does not answer a hover or definition request within 10 s | The request is answered with nothing. |

## Limits

- **Positions that do not map are answered with nothing.** Hover and luau-lsp definitions work where the text of a function body went into the generated Luau unchanged. On declaration lines (`var`, `func` signatures, `signal`, annotations, the class header) hover answers nothing, because those lines are rewritten. One exception: the name of a parameter on a `func` line is found in the generated signature by its name, and hover answers for it. A parameter with a default value is not (the generated signature gives it another name), nor is the function's name or a type on that line.
- **Hover on a keyword answers nothing.** `if`, `then`, `end`, `return`, `local` and the other words that are never a name have no type; luau-lsp would answer with the type of the code around them. `true`, `false` and `nil` are values and keep their hover.
- **Errors in declarations stop at the first one in a file.** Every function reports its own errors (two unknown names in two functions are two diagnostics). An error in the declarations themselves (a misspelled keyword, a duplicate member, a malformed parameter) is reported alone: the member list is not complete, and without it no function body can be checked. An unknown name in a field's default value is found by luau-lsp, not by Mint, so it shows only when the project compiles.
- **Hover shows Luau, not Mint.** It is luau-lsp's text for the generated code: a field appears as a member of the generated type, and so on.
- **Hover and luau-lsp definitions need text that compiles.** While a file has a Mint error, or in the moment between a keystroke and the next check, they answer nothing. Definitions from Mint's own index still work.
- **`Class.new`, `is` and `cast` have no definition.** Mint generates them; no line declares them.
- **Type errors are shown for open files only.** `mint check` reports them for the whole project. Closing a file's tab removes its type errors from the editor's list; an editor that shows one file per tab until you edit it (Zed's preview tab) closes a file when you click the next one. Opening the file again brings them back.
- **A project stays loaded after its last file is closed.** Its diagnostics are withdrawn; its compiler state and its luau-lsp process stay, with the memory given below, until the server exits. At most two projects are kept without an open file: closing the last file of a third one lets go of the one closed longest ago, and that project starts from nothing when one of its files is opened again (if it is broken at that moment, its files show the `type-checking-paused` note).
- **Large projects are not live.** Each check runs Mint's cross-file passes over the whole project. Measured on a 2-CPU machine: about 45 ms from an edit to diagnostics on a 30-class project, type errors included; 1.7 s on 1,000 classes, 2.4 s with luau-lsp, and about twice that when the machine is busy. Add the debounce (150 ms) to each.
- **A class with thousands of members is slow.** Compile time grows with the square of the member count: one file with 3,000 funcs takes 17 s. A 6,600-line file with 200 funcs is fine.
- **Memory.** `mint lsp` held 10 MB on a 30-class project and 165 MB on 1,000 classes; luau-lsp held 140 MB and 327 MB.
- **Windows.** The server passes its test suite on Windows in CI. It has not been run there with an editor or with a real luau-lsp.

All figures are in `docs/PROGRESS.md` (Round 6, "M6 numbers"), with how to repeat them.

## Trace

The trace is for the question "what did the editor send, and what did the server do with it?". It is off by default. Either switch turns it on:

| Switch | Value | Read |
|---|---|---|
| `trace` in `initializationOptions` | the path of a file, or `stderr` | at `initialize` |
| the environment variable `MINT_LSP_TRACE` | the same | when the server starts |

The file is appended to, never emptied; with `stderr` each line starts with `mint lsp trace:`. A file that cannot be opened is said once on stderr and the server runs without a trace. Each line starts with the seconds since the trace began. What is written:

- `initialize`: the editor's name and version, whether it can register file watchers, and the options it sent.
- Every `didOpen`, `didChange`, `didSave` and `didClose`, with the number of documents of the project that are open, and whether the project was loaded by this `didOpen`.
- Every `workspace/didChangeWatchedFiles` (created, changed, deleted), and which loaded projects are checked again because of it.
- When the last document of a project closes: that the project stays loaded and keeps its compiled text; and when a project is let go because two others were closed after it.
- `check start` and `check end`: whether the project compiled, the number of errors and the first one, the number of `.mint` files.
- After every check, one `state` line: whether the last check compiled; **which files the server has compiled text for**, and from which check; what luau-lsp holds; and, for each open document, whether it shows luau-lsp's findings or the paused entry.
- What luau-lsp is given and what it lets go of (one line per generated module), its start, its findings per module, and an unexpected exit.
- Every `publish`: the file, and each diagnostic's code and line.

An example (from the test's project, with the folder renamed): a broken file appears, the check fails, and the type error of the open file is still shown from the check before it.

```
    0.412 didChangeWatchedFiles: created src/BrokenOne.mint
    0.412   loaded projects checked again: [/home/me/game]
    0.413 check start: /home/me/game generation 2, saved text
    0.431 check end: /home/me/game generation 2: does not compile, 1 error(s) (first: MINT0320 src/BrokenOne.mint:4), 2 .mint file(s)
    0.431 state /home/me/game: last check does not compile; compiled text: from generation 1, 1 file(s) [src/TypeMismatch.mint]; luau-lsp Ready, holds [out/shared/TypeMismatch.luau]; open documents: [src/TypeMismatch.mint: 1 finding(s) of luau-lsp]
    0.432 publish src/BrokenOne.mint (not open): MINT0320 line 4
```

Lists of files show the first twelve names and then how many more there are. The trace does not contain file contents. It is tested in `crates/mint-cli/tests/lsp_trace.rs`.

## What it writes

With `buildOnSave` off, the server writes one file: `<cache>/lsp/sourcemap.json` (by default `.mint/lsp/sourcemap.json`), the Rojo sourcemap for luau-lsp, and only when type checking is on. It never writes `.mint` sources or the output folder.

With the [trace](#trace) switched on it also appends to the trace file you named.

## Protocol details

For people writing a client configuration or debugging a session.

**Requests answered:** `initialize`, `shutdown`, `textDocument/hover`, `textDocument/definition`, `textDocument/documentSymbol`. Any other request gets `MethodNotFound` (-32601). A request before `initialize` gets `ServerNotInitialized` (-32002); after `shutdown`, `InvalidRequest` (-32600).

**Notifications handled:** `initialized`, `exit`, `textDocument/didOpen`, `textDocument/didChange` (incremental or whole-document), `textDocument/didSave`, `textDocument/didClose`, `workspace/didChangeWatchedFiles`, `$/cancelRequest`. Others are ignored.

**Sent by the server:** `textDocument/publishDiagnostics` (with `version` for open documents), `window/showMessage`, `window/logMessage`, and, if the client supports dynamic registration, one `client/registerCapability` asking it to watch `**/*.mint`, `**/mint.config` and `**/plugin.config`.

**Position encoding:** `utf-8`, `utf-16` or `utf-32`, the first of those the client lists in `general.positionEncodings`; `utf-16` if it lists none.

**Diagnostics:** `severity` 1 (error) or 2 (warning); `code`; `source`; `message` (the text, then `help:` with a fix when Mint is sure of one, or the list of possible causes when it is not); `relatedInformation` when the client supports it; `data` with `certainty` (`definite`, `probable`, `possible`), `applicability`, `causes`, and `fix` or `lint` when present. A luau-lsp diagnostic also has `data.generated` (whether it is in generated code) and `data.luau` (`file`, `line`, `column` in the generated module).

**Malformed input:** a message that is not valid JSON gets `ParseError` (-32700); valid JSON that is not a request, notification or response gets `InvalidRequest`. The server then continues with the next message. A message body larger than 64 MB is skipped.

**Internal errors:** if a request handler fails, that request gets `InternalError` (-32603) and the server keeps running. If a check fails inside the compiler, one `window/showMessage` says so, the diagnostics on screen stay, and the next edit is checked as usual. Both are bugs in Mint; please report them with the log.

## What has been tested, and how

- Scripted sessions against the real `mint lsp` process over pipes: `crates/mint-cli/tests/lsp_*.rs`. They run in `cargo test`, in `scripts/check-all.sh` and in CI.
- The luau-lsp parts are tested against a stand-in program (`crates/fake-luau-lsp`), because CI has no luau-lsp and its output changes between versions. What that proves is the proxy: mapping, restart, timeouts, degraded modes. It does not prove that a given luau-lsp version behaves like the stand-in.
- With the real luau-lsp (1.70.1) the server was run on `examples/arena` and on a generated 1,000-class project, on Linux: by hand, and by the measurement in `crates/mint-cli/tests/lsp_cost.rs`, which checks that a typed type error is shown and cleared. Neither runs in the gate or in CI.
