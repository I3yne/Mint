# Mint in Zed

The Zed extension in [`zed/`](../zed) gives `.mint` files syntax highlighting, an outline, bracket matching, indentation and snippets, and connects Zed to the Mint language server (`mint lsp`) for diagnostics, hover, go-to-definition, references, rename, formatting, quick fixes and semantic tokens.

**Status: run in Zed 1.29.3 and 1.30.2 on Linux.** The owner installed it as a dev extension and went through the [sitting](#the-sitting-z01-to-z10) at the end of this page (Arch-based Linux, `mint` 0.1.0, luau-lsp 1.70.1). Nine of the ten items passed as written. The tenth (Z09) found a server bug; the Round 7.1 fix covered part of it, and the owner's second sitting found the rest (close the last Mint tab, break the project, open the tab again). That is fixed in Round 7.2, and the owner's third sitting (reported 2026-11-27) saw Z09 pass in all four steps. The Round 8 items (Z11 to Z18: snippets, completion, signature help, inlay hints, the trace) were run by the owner on Zed 1.30.2 and passed, one of them with a remark ([results](#round-8-results)); the server's own trace, which gave no file on 1.29.3, was written there. Not run: any other Zed version, macOS, Windows. What was checked without Zed is under [What has been checked](#what-has-been-checked-and-how).

**The command name.** Zed's terminal command is `zed` on most systems. Some Linux packages (Arch, CachyOS) install it as `zeditor`. This page writes `zed`; type the name your system has.

The extension does not contain or download a `mint` program. You install `mint` yourself.

## Prerequisites

| Needed | For | How to get it |
|---|---|---|
| Zed | everything | <https://zed.dev> |
| Rust installed with rustup | Zed compiles the extension when you install it | <https://www.rust-lang.org/tools/install> |
| Python 3 | the scripts used below (`scripts/zed_check.py`, `scripts/zed-sitting.py`) | your system's package |
| pip (`python-pip`), then `bash scripts/setup-zed-tools.sh` | only to run the checks: `python3 scripts/zed_check.py` with no argument, and `scripts/check-all.sh`. They need the Tree-sitter binding for Python, which the setup script installs into `tools/python` with pip. Installing and using the extension does not need it | pip is a separate package on some systems: `sudo pacman -S python-pip` on Arch and CachyOS, `sudo apt install python3-pip` on Debian and Ubuntu. Then `bash scripts/setup-zed-tools.sh`, once, in the clone. Without pip the script stops and says which package to install; without the binding the checks stop and name the script |
| `mint` on your `PATH` | diagnostics, hover, go-to-definition | `cargo install --path crates/mint-cli --locked`, run in a clone of this repository |
| `luau-lsp` | type errors, hover and go-to-definition inside function bodies | <https://github.com/JohnnyMorganz/luau-lsp/releases>; put it on your `PATH`, or name it in `analyzer` in `mint.config` |
| `rojo` on your `PATH` | optional: only when `rojo` is set to the Rojo program instead of the default `"internal"` sourcemap builder, or for `rojo build` / Studio sync | <https://rojo.space> |

Without `mint`, highlighting, outline, brackets and indentation still work. Without `luau-lsp`, Mint's own diagnostics still work and the server says once what is off.

## Install (dev extension)

The extension is not in Zed's extension registry. Install it from a clone of this repository.

```fish
cd ~/Mint            # your clone
git pull
cargo install --path crates/mint-cli --locked
```

Then in Zed: open the command palette, run `zed: install dev extension`, and choose the `zed` directory of the clone.

`zed/extension.toml` tells Zed to fetch the grammar from `https://github.com/I3yne/Mint` at the commit `rev` names. The repository is public, so the fetch works without a login and no step here points Zed at your clone.

Two commands exist for one case: a grammar change that is not pushed yet. Zed builds the grammar from the commit `rev` names, so a grammar you changed in this clone cannot be built from GitHub. `python3 scripts/zed_check.py local-grammar` rewrites the one `repository` line of `[grammars.mint]` to point at your clone (`file://...`), which Zed can fetch; `python3 scripts/zed_check.py remote-grammar` puts the line back exactly as it was. Change the grammar, run `python3 scripts/zed_check.py local-grammar`, install or rebuild the dev extension, and run `python3 scripts/zed_check.py remote-grammar` before you commit anything. The checks refuse a committed `file://` address.

Zed then does three things, and each can fail on its own:

1. It fetches the grammar commit named by `rev` in `zed/extension.toml` and compiles `tree-sitter-mint/src/parser.c` and `scanner.c` to WebAssembly. For this it downloads a C compiler (wasi-sdk) the first time.
2. It runs `cargo build --target wasm32-wasip2` in `zed/`. The repository's `rust-toolchain.toml` lists that target, so rustup installs it.
3. It loads `zed/languages/mint/`.

If the install fails, the reason is in Zed's log: run `zed: open log` from the command palette. See [Logs](#logs).

## Settings

The language server's id in Zed's settings is `mint-lsp`. All settings are optional.

```json
{
  "lsp": {
    "mint-lsp": {
      "binary": {
        "path": "/home/me/.cargo/bin/mint",
        "arguments": ["lsp"]
      },
      "initialization_options": {
        "debounceMs": 150,
        "onChange": "all",
        "buildOnSave": false,
        "luauLsp": true,
        "luauDiagnostics": "on-save",
        "bodyCompletion": true,
        "inlayHints": true,
        "rojo": "internal"
      }
    }
  }
}
```

- `binary.path`: the `mint` program to run. When it is set, Zed starts that program itself with `binary.arguments` and does not ask the extension for the command, so keep `"arguments": ["lsp"]` next to it. Seen in Zed 1.33.0: `binary.path` without `arguments` ran `mint` with `args: []`; `mint` printed its usage and exited, and Zed said `Server reset the connection`. Without `binary.path` the extension looks for `mint` on the `PATH` of the project's shell environment and runs it with `lsp`.
- `binary.arguments`: the arguments for `mint`. For a `binary.path` program these are the arguments Zed uses, and `["lsp"]` is what `mint lsp` needs; when the extension starts `mint` from `PATH`, they replace the default `lsp`.
- `binary.env`: an object of environment variables, added on top of the project's shell environment. Useful when `rojo` is not on the `PATH` Zed sees: set `PATH` here.
- `initialization_options`: passed to the server unchanged. The server reads these ten keys and ignores any other:

| Key | Default | Meaning |
|---|---|---|
| `debounceMs` | `150` | quiet time after the last keystroke before a check starts (at most 10,000) |
| `onChange` | not set | `"all"` also shows `compile` and `post-compile` lints for unsaved text |
| `buildOnSave` | `false` | run `mint build` (write `out/`) after a save that compiles; without it the server writes only missing generated modules and its own cache files |
| `luauLsp` | `true` | start luau-lsp |
| `luauDiagnostics` | `"on-save"` | when diagnostics from `luau-lsp` (`source: "luau-lsp"`) are shown: `"on-save"` (withhold on unsaved edits until save; Mint's own errors still show as you type), `"live"` (show on unsaved edits too), or `"build-only"` (report only in `mint check` and `mint build`); an invalid value warns once and falls back to `"on-save"` |
| `bodyCompletion` | `true` | ask luau-lsp for completion and signature help inside function bodies (a second luau-lsp process per project, started at the first such request) |
| `luauEngine` | not set | `"internal"` uses Mint's in-process Luau engine instead of starting `luau-lsp` (the `mint` binary must be built with the `internal-luau` Cargo feature); see [LSP.md](LSP.md#options-initializationoptions) |
| `inlayHints` | `true` | answer Zed's requests for inlay hints with Mint's declaration hints and luau-lsp's body hints; accepts `true`, `false`, or an object of per-kind switches (`enabled`, `variableTypes`, `fieldTypes`, `parameterNames`, `parameterTypes`, `functionReturnTypes`, `typeHintMaxLength`) (Zed asks only when its own `inlay_hints` setting is on; see [Inlay hints](#inlay-hints)) |
| `rojo` | `"internal"` | how the Rojo sourcemap is built: `"internal"` builds it inside Mint with no `rojo` program; any other value is the Rojo program to run for `rojo sourcemap` |
| `trace` | not set | a file the server writes a trace to: what Zed sent and what the server did with it (see [Logs](#logs)) |

The extension adds no setting of its own. What the server does with each key is in [LSP.md](LSP.md#options-initializationoptions). The path of luau-lsp is not a Zed setting: it is `analyzer` in the project's `mint.config` (without it, `luau-lsp` from the `PATH`). See [LSP.md](LSP.md#type-checking-luau-lsp).

### Signature help

Zed does not show signature help by itself. Press `ctrl-i` inside the brackets of a call (the action `editor: show signature help`; the key is the one of Zed's default Linux keymap), or turn it on in Zed's settings:

```json
{
  "auto_signature_help": true
}
```

`"show_signature_help_after_edits": true` shows it after a bracket pair is inserted or a completion is accepted. Zed does not ask for signature help while the completion menu is open. What the server answers is in [LSP.md](LSP.md#signature-help). Seen in Zed 1.30.2 (item Z16).

### Formatting, quick fixes and semantic tokens

The server announces `documentFormattingProvider`, `codeActionProvider` (quick fixes) and `semanticTokensProvider`. Formatting and quick fixes need no Zed-side setting: Zed asks when the server announces them. Semantic tokens need one setting, because Zed has them `"off"` by default:

```json
{
  "languages": {
    "Mint": {
      "semantic_tokens": "combined"
    }
  }
}
```

`"combined"` draws the server's tokens over the grammar's colours; `"full"` uses only the server's tokens. Put the block in Zed's settings (the top level `"semantic_tokens": "combined"` turns it on for every language) or in the project's `.zed/settings.json`, then run `editor: restart language server`. Seen in Zed 1.33.0: with `languages.Mint.semantic_tokens` in the project's `.zed/settings.json`, `mint lsp` got `textDocument/semanticTokens/full` and answered it; without it, Zed sent no such request, although it advertised the capability and the server announced `semanticTokensProvider`.

- **Formatting** (`editor: format`, or format on save when `format_on_save` is set in Zed): whitespace only — 4-space block indentation, trailing spaces removed, one final newline, line ending kept. Lines inside brackets or long strings keep their text. Works on unsaved text; no `luau-lsp` needed.
- **Quick fixes** (the code-action menu on a diagnostic): prefix an unused local or import with `_` when the diagnostic is `Luau.LocalUnused` or `Luau.ImportUnused`. Mint's own diagnostics still show their fix as `help:` text in the message.
- **Semantic tokens**: project class, enum, interface and struct names named in code, `package` aliases, and the current file's fields, methods, signals and enum variants. Keywords, comments, strings, locals and parameters stay with the grammar and theme.
- **Go to definition on a `package` alias** opens the module its generated `require(...)` loads (`$path` in `mint-packages.json`), or the alias line of the mapping file when that file is missing. The cursor on the member in `Alias.member` opens the line that declares it in the same mapped package file (`function Alias.member(`, `function Alias:member(` or `Alias.member =`), in both engines.

Tried in a live Zed 1.33.0 on Linux (isolated profile, `mint` built from this branch, the Mint extension built from `zed/`): formatting (`editor: format` indented the lines of an unsaved file), the quick fix (`Prefix unused variable 'unused' with '_'` applied, `unused` became `_unused`, and the diagnostic went away), go to definition on `Greeter` in `package Greeter` / `Greeter.hello("x")` opened `lib/Greeter.luau`, and the semantic-token request above was logged and answered. Also checked with scripted sessions against `mint lsp` (`crates/mint-cli/tests/lsp_extras.rs`, `lsp_session.rs`) and the formatter's unit tests. See [LSP.md](LSP.md) for the exact behaviour and limits.

**Local check of semantic-token colours and the `internal-luau` engine's UI features in Zed 1.33.0 (2026-12-31, Linux, isolated profile, `mint` built with `--features internal-luau`, the Mint extension built from `zed/`, One Dark theme):** in `Shop.mint`, with `languages.Mint.semantic_tokens` set to `"combined"`, the signal `Died` changed from the grammar's blue to the theme's teal event colour compared with `"off"`; with `"full"` the words the server colours kept a syntax colour (`Greeter` namespace, `stock` property, `Died` event, `Sell` method) and words without a server token fell back to plain text. With the internal engine: `.` after `values` (Ctrl+Space) offered `a` and `b` with detail `number`; Ctrl+I on `combine(` showed `function combine(first: number, second: string): number` with `first: number` active; the cursor on `hp` highlighted the declaration and both uses in `Hero.mint`; F2 rename `hp` → `health` showed a `Rename: hp → health` tab with the rewritten lines of both `Hero.mint` and the other file `Buyer.mint` (buffers edited, disk unchanged until saved). Inlay hints were shown after the first edit/check refresh with `languages.Mint.inlay_hints.enabled` in the project's `.zed/settings.json`. No `luau-lsp` child process was started; other Zed versions were not checked.

### References and rename

Zed's `editor: find references` and `editor: rename` work on `className`, `struct`, `enum` and `interface` names through `mint lsp`. Put the cursor on the declaration or any reference in a `.mint` file (for example `Base` in `extends Base`), then run the action or press its key. Rename updates the declaration and every whole-word code reference in the project's `.mint` files, including open unsaved buffers, and skips strings and comments; an invalid new name is refused with an error. Without the in-process engine (`luauEngine: "internal"` in an `internal-luau` build), members, locals and types are not renamed yet; with it, project locals, parameters and members are renamed too (external/Roblox members stay unsupported). Zed may still show its own rename prompt before the server refuses an unsupported position. No Zed-side setting is needed: the extension only passes `initializationOptions`, and Zed reads the server's capabilities.

### Avoiding the Luau extension's `sourcemap.json` popup

If Zed's separate **Luau** extension is installed and you open any `.luau` file in a Mint project (for example a generated file under `out/` or a library under `vendor/`), Zed starts a standalone `luau-lsp` directly for the workspace folder alongside `mint-lsp`. By default, `luau-lsp` looks for `sourcemap.json` in the workspace root (`autogenerate = false`) and shows a popup:

```
Failed to load sourcemap.json for workspace '<Folder>'. You can use the Studio Plugin for DataModel info instead
```

This message does not come from `mint lsp`: `mint lsp` names its internal workspace `mint`, writes its Rojo sourcemap atomically to `.mint/lsp/sourcemap.json`, and never forwards child `window/showMessage` popups (`D209`).

To avoid the popup in a Mint workspace, add one of the two blocks below to the project's `.zed/settings.json` (or your global Zed settings):

1. **Disable standalone `luau-lsp` on `.luau` files in the Mint project** (`mint-lsp` continues running its own managed `luau-lsp` for `.mint` files):

```json
{
  "languages": {
    "Luau": {
      "language_servers": ["!luau-lsp", "..."]
    }
  }
}
```

2. **Or keep standalone `luau-lsp` for `.luau` files and point it at Mint's sourcemap** (after `mint build` or opening a `.mint` file has created `.mint/lsp/sourcemap.json`):

```json
{
  "lsp": {
    "luau-lsp": {
      "settings": {
        "luau-lsp": {
          "sourcemap": {
            "enabled": true,
            "autogenerate": false,
            "sourcemapFile": ".mint/lsp/sourcemap.json"
          }
        }
      }
    }
  }
}
```

Verification in a live Zed installation with the Luau extension installed is tracked as owner check **[R15-06](#round-15-owner-checks)**.

## Snippets

Type a prefix in a `.mint` file and pick the entry from the completion menu; Tab moves to the next placeholder. Zed shows a snippet once two letters of its prefix are typed, or sooner when the completion menu is already open.

| Prefix | Inserts |
|---|---|
| `class` | a class with `func _init()` (a whole file) |
| `var` | a field: `var name: number = 0` |
| `func` | a method |
| `signal` | a signal |
| `on` | a handler: `on Heartbeat(deltaTime: number)` |
| `enum`, `struct`, `interface` | the declaration (each is a file of its own) |
| `match` | `match value` with one `case` (inside a function) |
| `remote` | `@remote static func` in a `@server` class (client to server) |
| `remote-request` | `@remote(timeout = 10) static func` that returns a value |
| `remote-client` | `@remote(to = all) static func` in a `@client` class (server to clients) |
| `replicated-class` | a `@server @replicated(rate = 20)` class with one `@replicated var` (a whole file) |
| `replicated-var` | a `@replicated var` |
| `replicate` | `replicate(field)` |
| `system` | a System with `on Startup()` (a whole file) |
| `shutdown` | `on Shutdown()`; for a `@server` System |
| `component` | a component with one `requires var` (a whole file) |
| `use`, `implements` | the header line; it goes above `className` or directly below it |
| `has` | an owned object with `delegates` |
| `bind` | a `@client @bind(Class)` class (a whole file) |

The remote, replication and `bind` snippets need `plugins = replication` in `mint.config`.

The snippets are static text. Zed scopes a snippet file to a language and to nothing smaller, so every snippet is offered everywhere in a `.mint` file: `match` is offered outside a function, `class` inside one. The table says where each belongs. Zed's snippet format has no file-name variable (a snippet that uses one is dropped), so the class name is a placeholder to type over; the file must be named after it.

Each snippet is tested without Zed (`crates/mint-cli/tests/zed_snippets.rs`): it must parse by the rules of Zed's snippet parser, and its text, with the default placeholder values, must compile in the place it is meant for. The same expansions pass `mint check` with luau-lsp 1.70.1; that test runs in the local gate (`scripts/check-all.sh`), not in CI, which has no luau-lsp. Three snippets of the legacy VS Code extension did not compile as written (`struct`, `match`, `system`) and are corrected here. Seen in Zed 1.30.2: the entries appear and expand ([Z11](#the-round-8-sitting-z11-onward) passed in the owner's sitting).

## Logs

- `zed: open log` shows Zed's own log. Extension install errors and the "`mint` was not found" message go there.
- `dev: open language server logs` shows the messages between Zed and `mint lsp`. Choose `mint-lsp` in the list.
- For more detail, quit Zed and start it from a terminal: `zed --foreground` (`zeditor --foreground` where the command has that name). The log is then printed in the terminal.
- **The server's own trace.** `mint lsp` can write down every document event it gets from Zed, every check with its number of errors, and which files it has compiled text for ([LSP.md](LSP.md#trace)). For the sitting project:
  ```fish
  python3 scripts/zed-sitting.py trace on      # quit Zed first; writes ~/mint-zed-sitting/.zed/settings.json
  zeditor ~/mint-zed-sitting                   # do the steps to be recorded
  cat /tmp/mint-lsp-trace.log                  # the path `trace on` printed
  python3 scripts/zed-sitting.py trace off
  ```
  The first line of the file says `trace started by initializationOptions.trace`. For any other project, add `"trace": "/tmp/mint-lsp-trace.log"` to `lsp.mint-lsp.initialization_options` yourself. `zed-sitting.py prepare` replaces the sitting project and keeps a trace that was on (it prints `trace: on, as before` or `trace: off`). Every server start adds a line `trace started by`; more than one of them in a recording means the server was started again in between. `trace on` deletes the trace file, so that each recording starts empty: run it once, before the steps, and not again in the middle of them. By Zed's source Zed starts the server again by itself when its `initialization_options` change ([How Zed combines the settings](#how-zed-combines-the-settings)); that was read, not seen.
- **When no trace file appears.** The server says in Zed's own log what it was given. Run `dev: open language server logs`, choose `mint-lsp` and the view `Server Logs`. The first line from the server is

  ```
  mint lsp 0.1.0 started, pid 4711. initializationOptions: {"trace":"/tmp/mint-lsp-trace.log"}. Trace: written to /tmp/mint-lsp-trace.log (initializationOptions.trace).
  ```

  | The line says | Meaning | What to do |
  |---|---|---|
  | (there is no such line) | The `mint` that Zed runs is older than Round 8. | `cargo install --path crates/mint-cli --locked`, then `editor: restart language server`. |
  | `initializationOptions: none` or without `"trace"` | Zed did not pass the project's settings to the server. | Put the block that `trace on` prints into Zed's own settings (`zed: open settings file`) and run `editor: restart language server`. |
  | `Trace: not started: cannot open the trace file ...` | The option arrived; the file could not be opened. The line ends with the system's reason. | Fix the path. |
  | `Trace: written to ...` | The trace is written to the file named there. | Read that file. |

  A second way needs no Zed setting: quit Zed and start it from a terminal with the variable set, `env MINT_LSP_TRACE=/tmp/mint-lsp-trace.log zeditor ~/mint-zed-sitting`. A language server gets the environment of the Zed that starts it; this was read in Zed's source and has not been tried in Zed. The same log window has a view `RPC Messages` with the messages between Zed and the server. It records from the moment the view is first opened, so open it before the steps to be recorded. The server's log lines are kept from the server's start (the last 2,000).
- **The trace in Zed.** Seen on Zed 1.30.2 (the owner's Round 8 sitting, item Z18): `trace on`, then Zed, gave `/tmp/mint-lsp-trace.log`, and the start line above was in `Server Logs`. On Zed 1.29.3 (reported 2026-11-27) the same command was followed by no file. **Why not is not established**, and it was not looked for again: one cause was found and removed in Round 8 (`prepare` used to delete the settings `trace on` had written, so `prepare` after `trace on` gave exactly that result; whether that is what happened is not known), and the start line was added so that a missing file names its reason.
- **Two lines from luau-lsp in Zed's log.** What luau-lsp logs to Mint is passed on to Zed with the prefix `luau-lsp:`, and luau-lsp's error output is Mint's own.
  - `No documentation file given. Documentation will not be provided` appears once at every start of the luau-lsp that checks types (41 lines for 41 starts in a run here). It means luau-lsp was started without `--docs`, and it is: Mint passes the definitions file and the flags, no documentation file (`DocumentationParser.cpp` lines 19 to 25 of luau-lsp 1.70.1). The effect on hover and completion: a name from the Roblox API shows its type and no description. Asked here, hover on `Magnitude` answered `number` and hover on `print` answered `function print(number): ()`, nothing more. Documentation comments in the project's own Luau are not affected (`Hover.cpp` lines 352 to 362 fall back to them). Passing a documentation file is [deferred](PROGRESS.md#round-8-deferred--simplified).
  - `terminate called without an active exception` is luau-lsp ending through an abort. It does that whenever its input closes and no `shutdown` request came first: the reading loop ends, `main` returns, and the server object is destroyed with a thread that was never joined (`main.cpp` lines 151 to 162, `LanguageServer.cpp` lines 35 and 616 to 671). Run here: input closed, exit by signal 6 with that line; killed, no line; `shutdown` and `exit`, exit 0 and no line. **When it happens with Mint:** every time `mint lsp` itself is killed (tried with `SIGTERM` and `SIGKILL`: one line from each of the two luau-lsp processes, and both were gone afterwards). Not when Zed stops `mint lsp` in order (`shutdown`, `exit`) and not when Zed closes its input: no line in either run. Mint's own way of stopping luau-lsp (a changed `analyzer` or flag in `mint.config`, a start that takes too long, the second process at shutdown) is a kill without `shutdown`; until this fix it closed the pipe a moment before the kill, which left room for the line. That room was not hit in 65 restarts here (25 idle, 40 under load), so it is not shown to be what the owner saw; the order is now kill first. What is left: Zed kills a server process outright in some cases (`crates/lsp/src/lsp.rs` of v1.30.2: `kill_on_drop` at line 548, and the kill at lines 1264 to 1265 that ends every shutdown, which reaches a `mint lsp` that is still alive when it did not answer `shutdown` within 5 seconds), and then the line appears. It is harmless: luau-lsp is gone either way, and nothing in the project is touched. On a system that records core dumps (`coredumpctl`), each such end leaves an entry for `luau-lsp`.
- When `mint` is not found, Zed 1.29.3 shows no pop-up. The message is in the language server list (the server icon at the bottom of the window, entry "Language server mint-lsp"), as text with a button.

### How Zed combines the settings

Read in Zed's source at tag v1.30.2 (commit `610ea4b8de1c`); paths are in that repository. **Read, not seen in Zed.** The owner's Round 8 sitting had a server that received `{"inlayHints":false,"trace":"/tmp/mint-lsp-trace.log"}`, but which file held `inlayHints` was not recorded, so that start does not show the merge of two files. It also had a start that this reading does not explain ([Z17](#round-8-results)).

- **Key by key.** `lsp.mint-lsp.initialization_options` in Zed's own settings file and in the project's `.zed/settings.json` are merged, not replaced: a key that is in one file only stays, and for a key in both the project's value wins. Settings are merged in the order defaults, user, project (`crates/settings_content/src/merge_from.rs` lines 3 to 13; the per-directory step is `crates/settings/src/settings_store.rs` lines 1465 to 1500). The map of servers is merged per server id (`merge_from.rs` lines 89 to 103, `crates/settings_content/src/project.rs` lines 22 and 272 to 294), and two JSON objects are merged key by key, recursively (`merge_from.rs` lines 159 to 174). What the extension returns is merged with the settings the same way (`crates/project/src/lsp_store.rs` lines 662 to 683, `crates/util/src/util.rs` lines 476 to 491); for Mint both are the same object.
- **No restart by hand.** When a settings file is saved and the merged `initialization_options` of a running server are different from the ones it was started with, Zed starts a new server with the new options and stops the old one (`crates/project/src/manifest_tree/server_tree.rs` lines 430 to 450, comment "Only compare settings that require server restart"; `lsp_store.rs` line 6414 `on_settings_changed`, lines 6599 to 6601). A settings file takes effect when it is **saved**; text typed into the settings tab and not saved changes nothing. `editor: restart language server` also reads the settings as they are at that moment (`lsp_store.rs` lines 13265 to 13312).
- By this reading each start line in `Server Logs` shows the settings as Zed had applied them when that process started, and two start lines with different options are a start before a settings change and a start after it.

### Inlay hints

Zed draws no inlay hints until you turn them on. Run `editor: toggle inlay hints` for the open file, or set this in Zed's settings (for Mint files only, as here, or at the top level for every language):

```json
{
  "languages": {
    "Mint": {
      "inlay_hints": { "enabled": true }
    }
  }
}
```

Then unannotated `var` and `has` fields (including homogeneous arrays `{1, 2}` -> `: {number}` and records `{a = 1}` -> `: { a: number }`), `<Class>.new(...)` constructor arguments, untyped `on` handler parameters, void `func` signatures (`: ()`), top-level `local`/`const` bindings, and `local` / `for` / call / closure expressions inside function bodies show their types and parameter names ([LSP.md](LSP.md#inlay-hints)). Zed's `show_type_hints` and `show_parameter_hints` (both `true` by default) hide one kind or the other; finer switches (`variableTypes`, `fieldTypes`, `parameterNames`, `parameterTypes`, `functionReturnTypes`, `typeHintMaxLength`) can also be passed in `"inlayHints"` under `initialization_options` or updated via `workspace/didChangeConfiguration`.

Zed asks for hints 700 ms after an edit (`edit_debounce_ms`). By then the server has usually checked the new text. When it has not, while the file does not compile, or on a line with an active error diagnostic, the server suppresses stale hints and tells Zed to ask again once the check catches up.

To turn hints off for Mint while they stay on for other languages, set `"inlay_hints": { "enabled": false }` under `"Mint"` as above, or `"inlayHints": false` in the server's `initialization_options` (for the sitting project: `python3 scripts/zed-sitting.py hints off`). Seen in Zed 1.30.2 (item Z17, plus Round 15B `R15B-02`): the hints, a new hint after an edit, the toggle, and no hints from a server that was given `"inlayHints": false`.

## Limits

- **Inlay hints are off in Zed by default**, and omit ambiguous expressions (`{}`, `nil`, mixed arrays, `table.freeze`, untyped `func` default parameters, and value-returning unannotated `func` signatures; see [Inlay hints](#inlay-hints) and [LSP.md](LSP.md#inlay-hints)).
- **Completion inside a function needs luau-lsp and a project that compiles apart from the line being typed.** No prior `mint build` is needed: Mint builds the sourcemap itself by default and writes any generated module missing from `out/`. Rojo is needed only when `rojo` is set to the Rojo program. Then members after `.` and `:`, locals, parameters and globals come from luau-lsp ([LSP.md](LSP.md#inside-function-bodies)). Without one of them the menu holds Mint's own names only (the class's members, the project's classes). The first menu in a project takes about two seconds: a second luau-lsp process starts then. Bare type names (`var a: `, parameter/return colons, `type Name = `, `local b: `) and top-level `type` / `export` keywords come directly from Mint without luau-lsp ([LSP.md](LSP.md#completion)). Seen in Zed 1.30.2 (items Z12 to Z15; type completion added in Round 15, owner check `R15-07`). After `extends `, `use `, or `var a: ` Zed 1.30.2 does not open the menu by itself until a letter is typed or `ctrl-space` is pressed. Inside a function Zed adds its own fuzzy matches to the list (typing `He` showed `Heal` and also `where`, `shared`, `while`).
- **Members and locals need the in-process engine; some things stay unsupported.** `className`, `struct`, `enum` and `interface` names are found across the project's `.mint` files (comments and strings skipped) in every build; members and locals need `luauEngine: "internal"` in an `internal-luau` build. External/Roblox member references are not answered. Formatting is whitespace-only, quick fixes cover unused locals and imports only, and semantic tokens cover names Mint knows; see [LSP.md](LSP.md).
- **Hover shows types, not descriptions, for the Roblox API.** luau-lsp is started without a documentation file ([Logs](#logs)).
- **Hover and go-to-definition need luau-lsp.** Mint writes a generated module that is missing from `out/` by itself. Hover answers for names inside function bodies and for a parameter's name on the `func` line (not for a parameter with a default value, the function's name, or a type on that line); go-to-definition on a type name in the `func` line works. Hover on a keyword (`if`, `end`, `return`, ...) answers nothing.
- **Unclosed delimiters stop scanning inside a file.** Recovering parsers report independent header, declaration, semantic, and function-body errors in one pass (`D206`), whereas an unclosed `{`, `(`, `[`, or string stops scanning of the rest of that file until closed.
- **Type errors are shown for open tabs, and are paused while the project does not compile.** A file whose text has not changed since the project last compiled keeps its type errors, also when its tab was closed and opened again in between. Any other open file shows one information entry on line 1, `type checking is paused: ...`, instead. A single click in the project panel opens a preview tab, which the next click replaces; the replaced file is then closed and its type errors leave the diagnostics list until it is opened again. See [LSP.md](LSP.md#while-the-project-does-not-compile).
- **Colours depend on the theme.** The extension names 27 kinds of token (keyword, type, property, and so on); a theme that has no colour for a kind leaves it plain.
- **The grammar accepts more than the compiler.** The grammar does not know about line breaks, so some text the compiler rejects is highlighted without any red mark from the grammar (for example a `func` with `...`, or an `enum` with no members). The compiler's diagnostic still appears.
- **Some broken lines still change the outline.** An unclosed `func` block (missing `end`) hides the functions after it, and a lone `requires` can take the next `func` signature as its requirement. After an unclosed string, a missing type, or a lone `var` / `func` / `signal` / `on`, the next `func ... end` is still listed.
- **The legacy VS Code extension has features this one does not**: schema-driven completion, semantic field colours.

Limits of the server itself are in [LSP.md](LSP.md#limits).

## How it is put together

| Path | What it is |
|---|---|
| `tree-sitter-mint/grammar.js` | the Tree-sitter grammar for Mint, written for this repository |
| `tree-sitter-mint/src/` | the generated parser (`parser.c`) and the hand-written scanner (`scanner.c`). Committed, because Zed compiles these files and does not run the generator |
| `tree-sitter-mint/test/` | grammar tests: `corpus/` (expected trees), `invalid/` (broken files); counts in the table of checks below |
| `zed/extension.toml` | the extension manifest: id `mint`, the grammar's repository and commit, the language server `mint-lsp` |
| `zed/snippets/mint.json` | the [snippets](#snippets); `extension.toml` lists the file |
| `zed/languages/mint/` | `config.toml` and the queries: `highlights.scm`, `brackets.scm`, `indents.scm`, `outline.scm`, `overrides.scm` |
| `zed/src/logic.rs` | which command to run and what to say when `mint` is missing; plain Rust, no dependencies |
| `zed/src/lib.rs` | the part that talks to Zed (`zed_extension_api` 0.7.0) |
| `zed/tests/` | highlight and outline expectations |
| `scripts/zed_check.py` | every check that runs without Zed |
| `scripts/zed-sitting.py` | the project for the sitting, and what the server reports for it |

After a change to `grammar.js`:

```fish
python3 scripts/zed_check.py generate        # needs tree-sitter CLI 0.25.10: npm install -g tree-sitter-cli@0.25.10
python3 scripts/zed_check.py update-corpus   # then review the diff of test/corpus
git commit -am "grammar: ..."
python3 scripts/zed_check.py set-rev         # extension.toml must name the commit that holds the new parser
git commit -am "zed: grammar rev"
```

`rev` must be a commit GitHub can serve. Merge the pull request with a merge commit, not a squash: a squash makes a new commit and leaves `rev` pointing at one that is no longer on `main`.

## What has been checked, and how

These checks run without Zed. `python3 scripts/zed_check.py` (in the local gate and in CI job "Zed extension") runs them with the Tree-sitter library and the real `mint` program. What ran inside Zed is the [sitting](#the-sitting-z01-to-z10).

| Check | What it shows | Result |
|---|---|---|
| `generated` | the committed parser is what tree-sitter 0.25.10 generates from `grammar.js` | 6 files match |
| `corpus` | each construct parses to the expected tree | 138 cases in 12 files |
| `differential` | every `.mint` file in the repository parses with no error node and no missing node | 168 .mint files, 0 with ERROR or MISSING nodes |
| `compiler` | the files of `differential` are files the compiler accepts, apart from a listed few | compiler accepts 164 files and 125 corpus cases; rejects 4 files and 13 corpus cases for the listed reasons |
| `luau` | the repository's Luau files parse as a function body | 250 of 252 Luau and Lua files parse as a function body; 2 known gaps |
| `negative` | broken input gives error nodes, and no crash or hang | 14 broken files give errors; 600 truncated or reversed inputs, 3000 nested parentheses, 2000 unclosed blocks and a 857 KB file parse without crash or hang |
| `queries` | every query compiles against the grammar | patterns: brackets.scm 22, highlights.scm 66, indents.scm 17, outline.scm 16, overrides.scm 2 |
| `highlights` | named tokens get the expected capture | 301 assertions in 6 files; 27 capture names, all documented by Zed and all asserted |
| `outline` | the outline of 9 files is the expected list | 60 outline entries in 9 files |
| `brackets` | every bracket pair in the repository's files is matched by `brackets.scm` | 1623 pairs of 19 kinds in 174 files |
| `indents` | the indent query agrees with how the repository's files are indented | 499 multi-line blocks agree with the files' indentation (0 exceptions, limit 0) |
| `manifest` | `extension.toml` and `config.toml` have the required keys and no unknown ones | pass |
| `local-grammar-command` | `local-grammar` changes one value; `remote-grammar` restores the file exactly | pass |
| `rev` | the commit named in `extension.toml` holds the grammar in this tree | pass |
| `fetch` | Zed's own `git` commands fetch that commit, and what arrives compiles | pass (native compiler, from a `file://` address) |
| `setup-hints` | without pip, `scripts/setup-zed-tools.sh` stops and names the package to install; without the Python binding, this script stops and names the setup script (so does the gate, which runs it); `local-grammar` and `remote-grammar` work without either | pass |
| `sitting-mint` | `zed-sitting.py mint off` and `mint on` (Z07) never lose or overwrite the program: run twice, with no record, with nothing on `PATH`, with a leftover `mint.off` | pass |
| `sitting-trace` | `zed-sitting.py trace on` writes the project's Zed settings with the server id of `extension.toml` and the option key the server reads; `mint lsp` started with those options writes its trace and logs the options and the trace file at start; `prepare` after `trace on` keeps the settings; `trace off` removes the file; a settings file the script did not write is left alone | pass |
| `sitting-state` | `zed-sitting.py trace on`, `hints off` and `prepare` keep each other's option in the settings file; `add`, `analyzer off` and `status` name what is left switched off and the command that undoes it; `expect` started with a server that never falls silent gives up at its limit and says what it waited for; that run and an `expect` interrupted with Ctrl-C leave every file of the sitting project as it was and remove their private copy | pass |
| `docs` | this table has a row for every check, and the result lines with counts are the ones the checks print | pass |

The result lines of the ten checks from `corpus` to `indents` are written by `python3 scripts/zed_check.py update-docs`, not by hand; the `docs` check fails when one differs from what the check prints.

What these checks cannot show:

- **The highlight, outline and indentation results follow Zed's rules as read from Zed's source** (commit `a3ce8d5e`), re-implemented in `scripts/zed_check.py`. In Zed 1.29.3 the highlighting of three files and the outline of one were as these checks predict (Z01, Z02). Indentation while typing is exercised by no check and was not part of the sitting: unverified.
- **A grammar of ABI version 14 is accepted by Zed 1.29.3 and 1.30.2** (the dev extension installed and highlighted). Other Zed versions: not verified.
- **Capture names** are all names Zed's documentation lists. One theme was looked at in the sitting; whether every theme colours each name was not checked.

The Rust part:

| What | Where it ran |
|---|---|
| 16 unit tests of `zed/` (command, missing-program message, settings mapping) | here, on the host target; in CI |
| the same logic compiled into `crates/mint-cli/tests/zed_extension.rs`: its option keys equal the keys the server reads; the command it builds starts the real `mint lsp`, which answers `initialize` | here and in CI, on Linux and Windows |
| `cargo build --release --target wasm32-wasip2` in `zed/` | **CI only** (job "Zed extension"; it passed there). It cannot run in the sandbox this was written in: no `wasm32-wasip2` target, and crates.io is unreachable there |
| loading the built extension in Zed | Zed 1.29.3 and 1.30.2 on Linux, as a dev extension (the owner's sittings). Zed's packaging tool for the registry: **not run** |

## Publishing to the Zed registry (not done)

Not part of this round. What the registry (`zed-industries/extensions`, read at commit `ef7fee4`) requires, for whoever does it:

- The extension id must match `^[a-z0-9\-]+$`, must not start with `zed-` or end with `-zed`, and must not contain "extension". `mint` passes.
- The version is `major.minor.patch`; the name must not start with "Zed " or end with " Zed"; the description must be non-empty and differ from the name.
- An accepted licence file in the extension's repository. MIT is accepted.
- Publishing is a pull request to the registry repository that adds this repository as a submodule and an entry in its `extensions.toml`.
- The extension must not bundle the language server. This one does not: it runs the `mint` the user installed.
- The registry adds the extension's repository as a Git submodule and builds it, grammar included, so both addresses must be readable without a login. This repository is public, so that condition is met; publishing has not been done. (This follows from how the registry is built; no rule that says so in words was found.)
- The registry's build used Rust 1.90, wasi-sdk 25 and tree-sitter 0.26.9 at the commit read.

## The sitting (Z01 to Z10)

Ten things to look at in a real Zed. Each item says what to do, what you should see, and what to paste back. The results of the first sitting are in the [table at the end](#results).

The file `~/mint-zed-expect.txt` made in the setup holds what `mint lsp` reports for the same steps without an editor. It was produced here too, and the expected lines below are copied from that run. If Zed shows something else, the difference is in Zed or in the extension, not in the server.

### Setup

```fish
cd ~/Mint            # your clone
git pull
cargo install --path crates/mint-cli --locked
python3 scripts/zed-sitting.py prepare
python3 scripts/zed-sitting.py expect > ~/mint-zed-expect.txt
zed --foreground ~/mint-zed-sitting 2>&1 | tee ~/mint-zed.log
```

(`zeditor` instead of `zed` where the command has that name.)

`prepare` copies `examples/combat` to `~/mint-zed-sitting`, points it at your `luau-lsp`, builds it, and puts the extra files in `~/mint-zed-sitting/sitting/`. `expect` takes two to three minutes and works on a private copy of the project, so it changes nothing in `~/mint-zed-sitting`; it prints its steps to the terminal while the answers go to the file. Every command that changes the project ends with its state (the analyzer, the files in `src/shared`, the trace), and `python3 scripts/zed-sitting.py status` prints it at any time. The last command keeps that terminal busy; use a second terminal for the commands below, started with `cd ~/Mint`.

In Zed: `zed: install dev extension`, choose `~/Mint/zed`.

### Items

**Z01 Highlighting.** Open `src/shared/Combatant.mint` (a class), `src/server/CombatService.mint` (a System) and `src/server/Enemy.mint` (a replicated class).
Expected: in all three, `className`, `func` and `end` have one colour (keyword); the name after `className` has another (type); strings and `--` comments have their own. In `CombatService.mint`, `@server` is coloured as one unit. In `Enemy.mint`, `@replicated` is coloured the same way as `@server`.
Paste back: a screenshot of each file, or for each file the words that have no colour.

**Z02 Outline.** In `src/server/Enemy.mint`, run `outline: toggle`.
Expected: exactly this list.
```
className Enemy
@replicated var hp
@replicated var state
@replicated var position
@replicated var loot
func _init
func Damage
func Move
func ResetHealth
func Tick
func AddLoot
```
Paste back: the list Zed shows, if it differs.

**Z03 The `clName` typo.** In `src/shared/Combatant.mint`, line 2, change `className` to `clName`. Do not save.
Expected: an error on line 2, `code outside func`, code `MINT0102`. Hovering it shows "possible causes (Mint cannot tell which applies; check each):" and three causes, the third being "a misspelled declaration keyword, or a missing or extra `end` above this line". While the typo is there, line 1 also has an information entry, `type checking is paused: Mint reports 1 error in this project (the first is at src/shared/Combatant.mint:2) ...`. Undo the change: both go away.
Paste back: the full text of the diagnostic.

**Z04 A type error from luau-lsp.** In the second terminal: `python3 scripts/zed-sitting.py add TypeMismatch`. Open `src/shared/TypeMismatch.mint`.
Expected: an error on **line 8** (`local text: string = half`): `Expected this to be 'string', but got 'number'`, source `luau-lsp`. The line is a line of the `.mint` file, not of the generated Luau.
Paste back: the line number and the text of the diagnostic.

**Z05 Hover.** In `src/shared/Combatant.mint`, line 13 (`Health -= record.amount`), hover `record`.
Expected: a box with `local record: {`, `amount: number,` and `state: "Defeated" | "Fighting" | "Idle"`.
Paste back: the text of the box, or "nothing".

**Z06 Go to definition across files.** In `src/shared/Combatant.mint`, line 12, put the cursor in `DamageRecord` and run `editor: go to definition`.
Expected: Zed opens `src/shared/DamageRecord.mint` at line 1.
Paste back: the file and line Zed went to.

**Z07 `mint` is missing.** Quit Zed. Then:
```fish
python3 scripts/zed-sitting.py mint off
zed --foreground ~/mint-zed-sitting 2>&1 | tee ~/mint-zed-missing.log
```
`mint off` renames the `mint` on your `PATH` to `mint.off`, after writing its path to `~/mint-zed-sitting/sitting/mint-path.txt`, and prints both names. It is safe to run twice: the second run changes nothing and says where the program is. (Changing a setting cannot stand in for this: with `binary.path` set, the extension does not look at `PATH`, and the message under test is the one for a `PATH` without `mint`.)
Open `src/shared/Combatant.mint`.
Expected: highlighting and outline still work. Zed's language server list (the server icon at the bottom of the window) has an entry "Language server mint-lsp" with a text that contains `` `mint` was not found on PATH `` and `cargo install --path crates/mint-cli --locked`, and a button. There is no pop-up (Zed 1.29.3). The same text is in `zed: open log`.
Afterwards quit Zed and run `python3 scripts/zed-sitting.py mint on`, then start Zed as in the setup. `mint on` reads the recorded path, renames the program back and prints the path; with nothing recorded it renames nothing and lists any `mint.off` it finds on `PATH`. `command -s mint` must print a path again before you go on.
Paste back: every line of `~/mint-zed-missing.log` that contains `mint`.

**Z08 `luau-lsp` is missing.** `python3 scripts/zed-sitting.py analyzer off`, then in Zed `editor: restart language server`. Repeat the typo of Z03.
Expected: this message, once (the wording after "started" depends on the operating system):
```
Mint: luau-lsp could not be started (/nonexistent/luau-lsp: No such file or directory (os error 2)). Type checking, and hover and go-to-definition inside function bodies, are off. Mint's own diagnostics still work. Set `analyzer` in mint.config to the luau-lsp program.
```
The `MINT0102` error of Z03 still appears. `TypeMismatch.mint` shows no error.
Afterwards: undo the typo, `python3 scripts/zed-sitting.py analyzer on`, restart the language server.
Paste back: the message, and how many times it appeared.

**Z09 Two or more errors in the project, in four steps.** These are the steps of the owner's second sitting. Have exactly one Mint tab, `src/shared/TypeMismatch.mint` (double-click it in the project panel; close every other `.mint` tab), and keep `diagnostics: deploy` open to read the list. `add` and `remove` are run in the second terminal; after `add`, `mint build` fails, which is intended.

*Step 1, the project compiles.*
Expected: `TypeMismatch.mint` line 8 shows its type error (Z04).

*Step 2, break the project and do not touch the tabs.*
```fish
python3 scripts/zed-sitting.py add BrokenOne
python3 scripts/zed-sitting.py add BrokenTwo
```
Expected: `BrokenOne.mint` line 5 `unknown name 'Missing'` (`MINT0320`); `BrokenTwo.mint` line 5 `unknown name 'Undeclared'` (`MINT0320`); and `TypeMismatch.mint` line 8 still shows its type error.

*Step 3, close the last Mint tab while the project is good, break it, open the tab again.*
```fish
python3 scripts/zed-sitting.py remove BrokenOne
python3 scripts/zed-sitting.py remove BrokenTwo
```
Close the `TypeMismatch.mint` tab (no Mint tab is open now). Then:
```fish
python3 scripts/zed-sitting.py add BrokenOne
python3 scripts/zed-sitting.py add BrokenTwo
```
Open `TypeMismatch.mint` again.
Expected: the two `MINT0320` errors, and `TypeMismatch.mint` line 8 shows its type error. (Up to Round 7.1 it showed the `type checking is paused` entry instead: the server forgot the project when its last tab closed. This is the step that failed in the second sitting and passed in the third.)

*Step 4, start Zed on a project that is already broken.*
```fish
python3 scripts/zed-sitting.py remove BrokenOne
python3 scripts/zed-sitting.py remove BrokenTwo
```
Quit Zed. Then:
```fish
python3 scripts/zed-sitting.py add BrokenOne
python3 scripts/zed-sitting.py add BrokenTwo
```
Start Zed and open `TypeMismatch.mint`.
Expected: the two `MINT0320` errors; `TypeMismatch.mint` shows **no** type error and one information entry on line 1: `type checking is paused: Mint reports 2 errors in this project (the first is at src/shared/BrokenOne.mint:5), so there is no generated Luau for luau-lsp to check. ...`. This is intended: a new Zed starts a new server, nothing has compiled in it, so there is nothing to type check. `editor: restart language server` on a broken project gives the same.

Afterwards: `python3 scripts/zed-sitting.py remove BrokenOne` and `python3 scripts/zed-sitting.py remove BrokenTwo`. The entry goes away and the type error on line 8 comes back.

If step 3 shows the entry and not the type error, try to record a trace of it: [Logs](#logs), "The server's own trace" (no trace has been recorded in Zed so far). A second line `trace started by` between the close and the reopen means Zed stopped the server while no Mint tab was open (it does that when its settings change), and step 3 was then step 4.

Two things about tabs of the broken files, if you open them: each shows the `type checking is paused` entry on line 1 next to its `MINT0320`; and a broken file that is deleted while its tab is open keeps its error until the tab is closed, because the tab's text stands in for the file (tested against the server; not seen in Zed).

Paste back: for each step, the list in the diagnostics view.

**Z10 Diagnostics for an unsaved buffer.** In `src/shared/TypeMismatch.mint`, line 7, change `hp` to `hpp`. Do not save.
Expected: within about a second, an error on line 7: `unknown name 'hpp'; did you mean 'hp'?` (`MINT0320`). While `hpp` is there, the type error on line 8 is not shown (the changed text has not compiled) and line 1 has the information entry `type checking is paused: Mint reports 1 error in this project (the first is at src/shared/TypeMismatch.mint:7) ...`. Undo the change: the error and the entry go away and the type error on line 8 comes back.
Paste back: the diagnostic text, and whether it appeared without saving.

### When you are done

```fish
python3 scripts/zed-sitting.py remove TypeMismatch
```

### Report format

```
Zed: <output of `zed --version` or `zeditor --version`>
OS: <name and version>
mint: <output of `mint --version`>   luau-lsp: <output of `luau-lsp --version`>
Dev extension installed: yes | no (if no: the error lines from `zed: open log`)
Z01: pass | fail | partial   <what you saw, exact text>
Z02: pass | fail | partial   ...
...
Z10: pass | fail | partial   ...
```

Attach `~/mint-zed.log` and `~/mint-zed-expect.txt`.

### Results

Three sittings by the owner, all on Zed 1.29.3, Arch-based Linux (CachyOS), `mint` 0.1.0, luau-lsp 1.70.1, dev extension installed, terminal command `zeditor`. The first went through Z01 to Z10. The second, on the Round 7.1 server, ran Z07 with the new steps, hover in three places, and Z09 in four steps. The third, on the Round 7.2 server (`60e78fd`, kernel 7.3.5-2-cachyos, reported 2026-11-27), ran Z09 in four steps, the three hovers and Z07 again.

| Item | Status |
|---|---|
| Z01 Highlighting on three files | verified on Zed 1.29.3, Linux |
| Z02 Outline | verified on Zed 1.29.3, Linux |
| Z03 `clName` typo with possible causes | verified on Zed 1.29.3, Linux |
| Z04 luau-lsp type error on the `.mint` line | verified on Zed 1.29.3, Linux |
| Z05 Hover | verified on Zed 1.29.3, Linux |
| Z06 Go to definition across files | verified on Zed 1.29.3, Linux |
| Z07 Missing `mint` shows the install hint | verified on Zed 1.29.3, Linux, in all three sittings: the text is in the language server list under "Language server mint-lsp", with a button; no pop-up. The second and third sittings used `zed-sitting.py mint off` and `mint on` |
| Z08 Missing `luau-lsp` degrades with one message | verified on Zed 1.29.3, Linux |
| Z09 Project with two or more errors | **verified on Zed 1.29.3, Linux, by the owner, reported 2026-11-27** (third sitting, Round 7.2 server `60e78fd`): step 1 the type error; step 2 it stays; step 3 it shows after "remove both, close the tab, add both, reopen the tab"; step 4 only the `type checking is paused` entry, as designed. The entry reads clearly and goes away when the project compiles again. History: the first sitting did not show the type error at all; the second (Round 7.1 server) failed step 3 with only the entry |
| Z10 Unsaved-buffer diagnostics | verified on Zed 1.29.3, Linux, in the first sitting. Since Round 7.1 the file also shows the `type checking is paused` entry while it has the `hpp` error; the entry was seen in Zed in Z09, **not in this item** |

Hover: the second sitting reports it passing in three places; the third names them: on `if`, on `record`, and on a parameter in the `func` line, each as expected.

**To run again in Zed** after any change to how `mint lsp` loads projects or talks to luau-lsp (last run: third sitting, all four pass):

1. Z09 step 1: the type error on line 8.
2. Z09 step 2: it stays when the two broken files are added.
3. Z09 step 3: it is shown again after "remove both, close the tab, add both, open the tab".
4. Z09 step 4, as the control: the `type checking is paused` entry, and no type error, in a Zed started on the broken project.

Not verified in any Zed: the order of the messages Zed sends in Z09 step 3 (read from Zed's source; no trace of that step was recorded); a broken file deleted while its tab is open; two unknown names in one file; the `type checking is paused` entry in Z10; indentation while typing; themes other than the one used; Zed versions other than 1.29.3 (and 1.30.2 for the Round 8 items below); macOS and Windows. Seen since, on Zed 1.30.2: the server's trace, and that Zed applies `initialization_options` from a project's `.zed/settings.json` (item Z18).

## The Round 8 sitting (Z11 onward)

Items added in Round 8: snippets, completion, signature help, inlay hints, and one item that finds out why the trace gave no file. **The owner ran them on Zed 1.30.2** (Arch-based Linux, CachyOS; `mint` 0.1.0; luau-lsp 1.70.1); what was seen is under [Round 8 results](#round-8-results). The "expected" lines for Z12 to Z17 are what `mint lsp` answered here without an editor (`zed-sitting.py expect`, the part headed `Round 8`).

### Round 8 setup

```fish
cd ~/Mint            # your clone
git pull
cargo install --path crates/mint-cli --locked
python3 scripts/zed-sitting.py prepare
python3 scripts/zed-sitting.py expect > ~/mint-zed-expect.txt
python3 scripts/zed-sitting.py add Round8
rm -f /tmp/mint-lsp-trace.log
python3 scripts/zed-sitting.py trace on
zeditor --foreground ~/mint-zed-sitting 2>&1 | tee ~/mint-zed.log
```

`expect` takes two to three minutes; its steps are printed to the terminal while the answers go to the file. It works on a private copy of the project and changes nothing in `~/mint-zed-sitting`, so it can run at any point, also while Zed has the project open, and it can be interrupted. If the server it starts does not fall silent within 90 seconds after a step, it stops with a message that names the step and the last messages it got. `add Round8` copies `Trainee.mint`, `Mentor.mint` and `Stamina.mint` into `src/shared` and builds. The last command keeps that terminal busy; use a second terminal, started with `cd ~/Mint`, for the commands below.

In Zed: rebuild the dev extension (`zed: install dev extension` and choose `~/Mint/zed` again, or the "Rebuild" button on the extensions page). New files in `zed/` take effect only after that.

Z12 to Z17 use `src/shared/Trainee.mint`:

```
 1  --!strict
 2  className Trainee
 3
 4  var hp: number = 100
 5  var where: Vector3 = Vector3.zero
 6
 7  func Hurt(amount: number)
 8      local left = hp - amount
 9      local far = where.Magnitude
10      Heal(left)
11      print(far)
12  end
13
14  func Heal(amount: number)
15      hp += amount
16  end
```

Do not save the file during the items. Each item starts from the text above: undo your typing after each one (the dot on the tab goes away when the buffer equals the file).

Three things about Zed that the items rely on, read in its source; the first was seen in Zed 1.30.2:

- Zed opens the completion menu by itself after a letter and after `@`, `.` and `:`. After a space it does not (Z13 in Zed 1.30.2); run `editor: show completions` (`ctrl-space`).
- Zed filters the server's list by the letters typed and adds the snippets. The server's list for a position is in `~/mint-zed-expect.txt`.
- When the server offers nothing, Zed shows no menu, or only snippets. Its own word list is used only when a server fails or is too slow (`completions.words` is `fallback`).

### Round 8 items

**Z11 Snippets.** Make a new file `src/shared/Probe.mint` in the sitting project. Type `cl`.
Expected: the completion menu has an entry `class` marked as a snippet ("A class with a constructor"). Accept it: the buffer holds

```
--!strict
className Name

func _init()
    
end
```

with `Name` selected. Type `Probe`, press Tab twice: the cursor is on the indented line inside `_init`. Then, on a new line below `end`, type `fu`, accept `func`, type `Run`, Tab, Tab, Tab: the cursor is on a line indented by four spaces between `func Run()` and `end`.
Paste back: whether the two entries appeared, the buffer's text after both, and where the cursor stood after the last Tab. If no snippet entry appears: the lines of `zed: open log` that contain `snippet`. Delete `Probe.mint` afterwards.

**Z12 Completion after `@`.** In `Trainee.mint`, put the cursor at the end of line 1, press Enter, type `@`.
Expected: a menu with `client` and `server`, and no other annotation (`replicated`, for one, is offered only in a class that is `@server` already). Accept `server`: the line reads `@server`.
Paste back: the entries of the menu, in its order, and the line after accepting.

**Z13 A class name after `extends` and `use`.** Put the cursor at the end of line 2 (`className Trainee`), press Enter, type `extends ` with the space. If no menu opens, press `ctrl-space`.
Expected: `Component`, `Mentor`, `System`. Not in the list: `Trainee` itself, `Stamina` (a component), `Combatant` (it is `pooled`), and the classes of `src/server` and `src/client` (they are `@server` or `@client`). Type `M`: `Mentor` remains. Accept it: the line reads `extends Mentor`.
Then replace the line by `use ` with the space (and `ctrl-space` if needed). Expected: `Stamina`, and no class.
Paste back: both menus, and the line after accepting `Mentor`.

**Z14 Members in a function body.** Put the cursor at the end of line 9, press Enter, type `where.`.
Expected: a menu with the 17 members of `Vector3` that luau-lsp knows: `Abs`, `Angle`, `Ceil`, `Cross`, `Dot`, `Floor`, `FuzzyEq`, `Lerp`, `Magnitude`, `Max`, `Min`, `Sign`, `Unit`, `X`, `Y`, `Z`, `lerp`. The first time, the menu can take two to three seconds: the second luau-lsp process starts then. Accept `Magnitude`: the line reads `where.Magnitude`.
Then empty the line and type `He`. Expected: the menu has `Heal` (the server sends 119 names, among them `Heal`, `Hurt`, `hp`, `where`, `left`, `far`, `amount`; Zed shows the ones that match `He`). Accept `Heal`: the line reads `Heal`, without brackets.
Paste back: the first menu's entries (or how many, and the first ten), how long the first menu took, and the line after each accept.

**Z15 A line that is not finished.** On the same new line 10:
1. Type `local reach = where.Mag`. Expected: `Magnitude` is offered. Accept it: `local reach = where.Magnitude`.
2. Replace the line by `if where.` (no `then`, no `end`). Expected: the 17 members again.
3. In the second terminal: `python3 scripts/zed-sitting.py add BrokenOne`. Replace the line by `where.`. Expected: **no members.** While another file of the project does not compile, nothing is generated for luau-lsp to read; this is a known limit ([LSP.md](LSP.md#inside-function-bodies)). `BrokenOne.mint` has its `MINT` error in the project panel or the diagnostics view.
4. `python3 scripts/zed-sitting.py remove BrokenOne`. Delete the `.` and type it again. Expected: the 17 members are back.

Paste back: for each of the four steps, whether the menu came and what was in it.

**Z16 Signature help.** On a new line 10 (cursor at the end of line 9, Enter), type `Heal(`. Zed adds the `)`. Press `ctrl-i` (`editor: show signature help`).
Expected: a pop-up with `function self:Heal(self: Trainee, amount: number): ()`, and `amount: number` marked as the parameter at the cursor. The signature is luau-lsp's, so it shows the Luau form with `self`.
Paste back: the pop-up's text and which part is marked. If nothing shows: whether the completion menu was open (Zed does not ask for signature help while it is), and the output of `rg -n "signature" ~/mint-zed.log`.

**Z17 Inlay hints, on and off.** With `Trainee.mint` as on disk, run `editor: toggle inlay hints`.
Expected, and nothing else in the file:

```
 8      local left: number = hp - amount
 9      local far: number = where.Magnitude
10      Heal(amount: left)
```

(`: number` and `amount:` are the hints.) No hint on lines 4 and 5 (Mint rewrites a field's line, so luau-lsp's hint there has no place in the source), none on lines 7 and 14.
Then put the cursor at the end of line 10, press Enter, type `local twice = far * 2`. Expected: within about a second, `: number` appears after `twice`, and the three other hints stay.
Then off, in two ways:
1. `editor: toggle inlay hints` again. Expected: all hints go.
2. By the server's option. The setting goes in **one place: the project's file `~/mint-zed-sitting/.zed/settings.json`**, where the trace already is. Do not put it into Zed's own settings file as well.
   1. Undo the typing. Have hints on in Zed. Do not run `trace off` and do not run `trace on` again (it deletes the trace file).
   2. In the second terminal: `python3 scripts/zed-sitting.py hints off`. It adds `"inlayHints": false` to that file next to the trace, **saves it**, and prints the file and the options the server should now get. Check it: `cat ~/mint-zed-sitting/.zed/settings.json` shows both keys. (If you edit the file in Zed by hand instead, save it before the next step.)
   3. Only after the file is saved: in `Trainee.mint` run `editor: restart language server`.
   4. `dev: open language server logs`, choose `mint-lsp`, view `Server Logs`; copy **every** line that starts with `mint lsp` from step 2 on, with its pid.

   Expected: the newest start line reads `initializationOptions: {"trace":"/tmp/mint-lsp-trace.log","inlayHints":false}`, and `Trainee.mint` shows no hints. By Zed's source Zed may already have started a new server by itself when the file was saved; then there are two new start lines, both with the key. Say how many there were and what each one's options were.
   Afterwards: `python3 scripts/zed-sitting.py hints on`, then `editor: restart language server` again; the hints come back.

   **What the first version of this step gave, and what is not known about it.** It said: run `trace off`, add the setting in Zed's own settings, restart the language server. The owner's sitting gave two starts, and the only record of them is their lines in Zed's log:

   | Start | Options the server got | Hints |
   |---|---|---|
   | pid 253332 | `{"trace":...}`, no `inlayHints` | stayed |
   | pid 253471 | `{"inlayHints":false,"trace":...}` | gone |

   The server did what its options said both times. **Why the first start had no `inlayHints` is unexplained.** Not known: in which file the setting was (Zed's own settings or the project's `.zed/settings.json`), whether that file was saved before the restart, and whether `trace off` was run. The owner removed the setting afterwards and says the JSON was valid. The trace file is no evidence for these two starts: it holds two later starts only (pid 253687 and pid 253900, both made in Z18, both with `{"trace":...}`).

   What the code does say:
   - *The script, as the owner ran it (`37e0d0f`).* `trace off` deleted the project's `.zed/settings.json` as a whole, or, when the file's text was not exactly what `trace on` had written, stopped with "left alone" and changed nothing (lines 787 to 799). `trace on` wrote the whole file with the `trace` key only, under the same condition, and deleted the trace file (lines 801 to 803). Neither wrote or removed `inlayHints`. So the script cannot have made one start lack that key and the next have it. That pid 253471 still had `trace` means one of: `trace off` was not run before it; it was run and refused; `trace on` was run again; the key was also in Zed's own settings. Which one is not known.
   - *Zed's source (v1.30.2).* A start gets the settings Zed has applied at that moment, and a settings file is applied when it is saved ([How Zed combines the settings](#how-zed-combines-the-settings)). By that reading the settings did not hold `inlayHints` when pid 253332 started. The source does not say why they did not, and without the three unknowns above nothing here can. Whether pid 253471 was started by Zed itself or by a restart is not known either.

   This is why the step now names one place, has the script save the file, puts the restart after the save, and asks for every start line. The step as written here has **not been run in Zed**.

Paste back: the three lines as Zed draws them, whether the hint for `twice` came, and for each "off" way whether the hints went. For way 2 also every start line of the server with its pid, and the output of the `cat`.

**Z18 Why the trace gave no file.** The setup ran `trace on` before Zed started. After `Trainee.mint` has been open for a few seconds, in the second terminal:

```fish
head -3 /tmp/mint-lsp-trace.log
cat ~/mint-zed-sitting/.zed/settings.json
```

In Zed: `dev: open language server logs`, choose `mint-lsp`, view `Server Logs`; copy the first line that starts with `mint lsp`.
Expected: the file's first line says `trace started by initializationOptions.trace`, and the log line reads `mint lsp 0.1.0 started, pid <n>. initializationOptions: {"trace":"/tmp/mint-lsp-trace.log"}. Trace: written to /tmp/mint-lsp-trace.log (initializationOptions.trace).`
If there is no file, the log line says which of the cases in [Logs](#logs) it is. Then try the second way and say whether it gives a file: quit Zed, `python3 scripts/zed-sitting.py trace off`, `env MINT_LSP_TRACE=/tmp/mint-lsp-trace.log zeditor ~/mint-zed-sitting`, open `Trainee.mint`, `head -3 /tmp/mint-lsp-trace.log`.
Paste back: the output of the two commands, the log line, and the result of the second way if you tried it.

### After the Round 8 items

```fish
python3 scripts/zed-sitting.py hints on
python3 scripts/zed-sitting.py trace off
python3 scripts/zed-sitting.py remove Round8
python3 scripts/zed-sitting.py status          # no NOTE line: nothing is left switched off
```

### Round 8 report format

```
Zed: <output of `zeditor --version`>
OS: <name and version>
mint: <output of `mint --version`>   luau-lsp: <output of `luau-lsp --version`>
Dev extension rebuilt: yes | no (if no: the error lines from `zed: open log`)
Z11: pass | fail | partial   <what you saw, exact text>
Z12: pass | fail | partial   ...
...
Z18: pass | fail | partial   ...
```

Attach `~/mint-zed.log`, `~/mint-zed-expect.txt` and `/tmp/mint-lsp-trace.log` if it exists.

### Round 8 results

One sitting by the owner on **Zed 1.30.2**, Arch-based Linux (CachyOS, kernel 7.3.5-2-cachyos), `mint` 0.1.0 at `37e0d0f`, luau-lsp 1.70.1, dev extension rebuilt, terminal command `zeditor`. The sittings above (Z01 to Z10) were on Zed 1.29.3.

| Item | Status |
|---|---|
| Z11 Snippets appear and expand | verified on Zed 1.30.2, Linux |
| Z12 Completion after `@` | verified on Zed 1.30.2, Linux: `client`, `server` |
| Z13 Class name after `extends`, component after `use` | verified on Zed 1.30.2, Linux: `Component`, `Mentor`, `System` after `extends `; `Stamina` after `use `. The menu does not open by itself after the space; `ctrl-space` opens it |
| Z14 Members in a function body | verified on Zed 1.30.2, Linux: 17 members of `Vector3`; typing `He` shows `Heal` and also Zed's fuzzy matches (`where`, `shared`, `while`) |
| Z15 A half-typed line; another file broken | verified on Zed 1.30.2, Linux: `Magnitude` after `if where.`; no members while `BrokenOne.mint` is in the project, and they are back after it is removed |
| Z16 Signature help | verified on Zed 1.30.2, Linux: `function self:Heal(self: Trainee, amount: number): ()` |
| Z17 Inlay hints on and off | verified on Zed 1.30.2, Linux: the hints, a new hint after an edit, the toggle (way 1), and no hints from a server that was given `"inlayHints": false`. Way 2 **partial**: a first start (pid 253332) got `{"trace":...}` without the key and the hints stayed; a later start (pid 253471) got `{"inlayHints":false,"trace":...}` and the hints were gone. The cause of the first start is **unexplained** (see the item); the record is Zed's log lines, not the trace file. The step as rewritten has **not been run in Zed** |
| Z18 The trace, or the reason it is missing | verified on Zed 1.30.2, Linux: the trace file was written and the start line was in `Server Logs`. The second way (`MINT_LSP_TRACE` in Zed's environment) was not tried |

**Not measured** in this sitting: the memory of the two luau-lsp processes (`ps` rss) and the time to the first completion menu. The owner's impression, which is an impression and not a measurement: completion stayed fast and the machine felt normal.

**What the owner's first attempt ran into, checked against the script.** The owner's `expect` was interrupted while it waited (`session.settle`, line 579 of the script at `37e0d0f`); a trace then showed `BrokenOne.mint` and `BrokenTwo.mint` in the project, deleted 1.6 seconds later, and Zed's log showed `/nonexistent/luau-lsp`.

- *Did the interrupted run leave them behind?* **Refuted for an interrupt at line 579.** That line is the wait after the `clName` typo is undone (Z03). Before it the script had only deleted sitting files from `src/shared` and built; the first file it copies in comes after that line, the broken files at line 620 and the analyzer at line 640.
- *Did `expect` put them there?* **Confirmed as what `expect` did to the sitting project in every run.** It worked in `~/mint-zed-sitting` itself: Z09 copied `BrokenOne.mint` and `BrokenTwo.mint` into `src/shared` three times and deleted them again some seconds later each time (lines 337 to 356), and Z08 wrote `analyzer = /nonexistent/luau-lsp` into `mint.config` for about ten seconds. A Zed that had the project open during any `expect` run saw exactly that: the two files there and soon deleted, and the missing analyzer. Only the analyzer was put back when a run was interrupted with Ctrl-C; an interrupt during Z09, or during Z04 to Z10 for `TypeMismatch.mint`, left the files, until the next `expect` or `prepare` removed them. Which run the owner's Zed saw cannot be told from the script.
- *Why did it wait?* **Not established.** `settle` returned only after 5 seconds with no message from the server and had no upper limit, so a server that keeps sending would hold it for ever. It is as possible that it was not stuck: with the output sent to a file, `expect` printed nothing for over two minutes, and nearly all of that time is spent in `settle`; line 579 is reached about 10 to 15 seconds after the start. Three full runs here (one with the script as it was, two with the new one) took 2 min 18 s or 2 min 19 s and none waited.

What was changed: `expect` works on a private copy that is removed afterwards (also after Ctrl-C and when the terminal is closed) and never touches the sitting project; a wait has a limit (90 s for silence, 60 s for an answer) and its message names the step, the last message sent and the last ones received; the steps are printed to the terminal while they run; `prepare`, `add`, `remove`, `analyzer`, `trace`, `hints` and `expect` end with the state of the project, with a `NOTE` line for a broken file or a missing analyzer and the command that undoes it. The `sitting-state` check runs an `expect` that is interrupted and one whose server never falls silent, and compares every file of the project before and after.

## Round 15 owner checks

Run `cargo install --path crates/mint-cli --locked` and `bash scripts/check-all.sh > /tmp/gate.log 2>&1; echo "EXIT=$status"` on the local machine first, then verify in live Zed:

- **R15-01 (Multi-line declarations and unclosed brace):** Paste a multi-line `var Position: { x: number, y: number } = { x = 2, y = 6 }` and multi-line `func Move(position: { x: number, y: number })` into a `.mint` file in Zed: confirm zero diagnostics for valid code, confirm `x: numebr` reports only the Luau unknown-type diagnostic on the `numebr` line (after save under default `on-save`), and confirm deleting a closing `}` reports a single error at the opening `{` with matching hover text.
  - **Status:** Verified automatically (`round15_red::{obs1_*,m1_*}`, `round15_real::{obs1_*,m1_real_*}`); **owner check pending in live Zed**.
- **R15-02 (Multiple independent errors shown at once):** Introduce two or three unrelated declaration/semantic/body errors on different lines of one `.mint` file (for example a bad declaration keyword, a duplicate `var`, and an unknown member in a `func` body): confirm all of them appear red simultaneously in Zed without fixing them one by one, and confirm `type-checking-paused` explains why Luau checking is paused when active.
  - **Status:** Verified automatically (`round15_red::{obs2_*,m2_*}`); **owner check pending in live Zed**.
- **R15-03 (`luauDiagnostics` routing — `on-save`, `live`, `build-only`, and invalid value):**
  1. With default settings (`"on-save"`), type a Luau type mismatch (`local n: number = "bad"`) without saving: confirm Mint-native errors still fire live while the `luau-lsp` mismatch waits until Ctrl-S.
  2. Set `"luauDiagnostics": "live"` in `lsp.mint-lsp.initialization_options`: confirm `luau-lsp` diagnostics appear while typing without saving.
  3. Set `"luauDiagnostics": "build-only"`: confirm `luau-lsp` diagnostics stay suppressed in Zed even after save while `mint check` still reports them.
  4. Set `"luauDiagnostics": "bogus"`: confirm `Server Logs` warns cleanly and falls back to `"on-save"` without crashing.
  - **Status:** Verified automatically (`round15_red::m3_*`); **owner check pending in live Zed**.
- **R15-04 (`extends System` unused warning suppressed, real unused local kept):** Open a System file whose `className` differs from its filename (`src/CombatFile.mint` with `className CombatSystem` and `extends System`), build, and save: confirm no yellow `Variable 'CombatSystem' is never used` warning appears on line 1, while adding an unused `local unused = 1` inside a `func` still warns.
  - **Status:** Verified automatically with real `luau-lsp 1.70.1` (`round15_real::obs4_*`, `round15_red::m3_false_positive_filter_*`); **owner check pending in live Zed**.
- **R15-05 (Cross-class reference types, strict member checks, and hover):** In a `--!strict` class referring to another class (including one in a subfolder or with `className != file_stem`), build and open in Zed: confirm no `Unknown global 'script'` or `Unknown type` appears, calling a misspelled method on an instance or typed parameter is flagged, and hovering a variable of that class shows its structural type.
  - **Status:** Verified automatically with real `luau-lsp 1.70.1`, `rojo 7.7.0`, and `lune 0.11.1` (`round15_real::{obs5_*,m4_real_*}`); **owner check pending in live Zed**.
- **R15-06 (External Luau extension `sourcemap.json` popup):** In a Zed installation that also has Zed's standalone **Luau** extension installed, open a Mint project folder (for example `Mint-Test`, after `mint build`, with no `sourcemap.json` at the folder root):
  1. Open only `.mint` files: confirm `mint-lsp` runs cleanly with no `Failed to load sourcemap.json` popup.
  2. Open a generated `.luau` file under `out/` without `.zed/settings.json`: confirm Zed's standalone Luau extension triggers `Failed to load sourcemap.json for workspace '<Folder>'. You can use the Studio Plugin for DataModel info instead`.
  3. Add one of the two `.zed/settings.json` snippets from [Avoiding the Luau extension's `sourcemap.json` popup](#avoiding-the-luau-extensions-sourcemapjson-popup), restart language servers (or reopen the project), and confirm the popup no longer appears while `mint-lsp` diagnostics, hover, and completion on `.mint` files remain intact.
  - **Status:** Protocol reproduction and `mint lsp` non-emission verified automatically (`round15_real::{obs6_*,m5_real_*}`); **owner check pending in live Zed**.
- **R15-07 (Completion outside functions and in type annotations):** In `Trainee.mint` in Zed:
  1. On a blank line between members, press `ctrl-space` (or type `ty` / `ex`): confirm `type` and `export` appear alongside `var`, `func`, `signal`, and typing `export ` + `ctrl-space` offers `type`.
  2. Type `var target: ` and press `ctrl-space` (or type `Ve` / `Me`): confirm Luau built-in types (`number`, `string`, `boolean`, ...), Mint classes (`Mentor`), and Roblox types (`Vector3`, `Part`, `Frame`, ...) are offered and insert only the bare type name; repeat inside `func Move(where: ` and `func Move(where: Vector3): `, and inside a function body at `local next: ` while confirming `if where.` inside a function body still offers `Vector3` members.
  - **Status:** Verified over LSP JSON-RPC (`round15_red::obs3_*`, `round15_red::m6_*`, and `complete_properties`); **owner check pending in live Zed**.
- **R15-08 (Core editor regression check):** Confirm `mint lsp` starts cleanly in Zed and existing hover, go-to-definition (across files and on locals/parameters), document outline, snippets, signature help, and inlay hints continue to work as in Round 8 (`Z01`–`Z18`).
  - **Status:** Automated LSP and Zed extension suites green (`lsp_*`, `zed_extension`, `zed_check.py`); **owner check pending in live Zed**.

## Round 15B owner checks

Reinstall `mint` (`cargo install --path crates/mint-cli --locked`), restart language servers in Zed (`editor: restart language server`), and verify the four Round 15B live-editor fixes plus bug-hunt navigation improvements (`docs/ROUND15B_BUGHUNT.md`):

- **R15B-01 (`var` and compound/snippet/multi-line type completion):**
  1. Type `var pos: ` character-by-character: confirm the completion menu opens automatically after the space (no manual `ctrl-space` required) and offers Luau built-ins, project classes/structs/enums/interfaces (`Position`, `Goblin`, `World`), and Roblox types (`Vector3`, `Part`, ...), while typing spaces on a blank indented line or inside `local x = 1 + ` does **not** pop up noisy completions.
  2. Expand the `var` snippet (`var ${1:name}: ${2:number} = ${3:0}`), tab to `number`, and type `Pos`: confirm `Position` is offered and replaces `number` cleanly without leaving `Positionber`.
  3. Confirm type completion also works inside `{ x: | }`, `(a: |) -> |`, `var pos:\n    |`, `struct` fields, and `interface` signatures.
  - **Status:** Verified over Zed JSON-RPC (`round15b_red::r15b_a_*`, `round15b_real::r15b_a_*`, `complete_properties`); **owner check pending in live Zed**.
- **R15B-02 (Declaration inlay hints on `var` and void `func`):**
  1. Enable Zed inlay hints (`"inlay_hints": { "enabled": true }` or `editor: toggle inlay hints`).
  2. Write `var count = 0`, `var origin = Position.new()`, and `func move(pos: Position)` (with no return value): confirm `: number`, `: Position`, and `: ()` appear cleanly on the declaration lines alongside body `local` and call-argument hints, while `func _init()` and annotated `var x: number = 0` get no duplicate/spurious hints.
  - **Status:** Verified against real `luau-lsp 1.70.1` (`round15b_real::r15b_b_*`, `lsp_hints_real`); **owner check pending in live Zed**.
- **R15B-03 (Deterministic project class names in type positions):**
  1. Across a multi-file project (including subfolders, `World/init.mint`, and files where `className` differs from filename), rename a class in another tab or add a new `.mint` file, then type `func move(position: ` in `Hello.mint`: confirm the current class names (`Position`, `World`, renamed class) always appear and old renamed names never linger, even while another file has an incomplete line.
  - **Status:** Verified via warm-vs-cold differential harness (`round15b_real::{r15b_c_*,r15b_step2_*}`); **owner check pending in live Zed**.
- **R15B-04 (Deterministic class references in code — `World`, `Goblin.new()`):**
  1. Inside `func move(position: Position)`, type `local w = Wor` and `local g = Goblin.`: confirm `World`, `Goblin`, `.new()`, and static members appear reliably on the first try, after closing `World/init.mint`, and after adding + building a new class while Zed is already open.
  - **Status:** Verified against real `luau-lsp 1.70.1` + `rojo 7.7.0` (`round15b_real::{r15b_d_*,r15b_step2_*}`); **owner check pending in live Zed**.
- **R15B-05 (Outline & Go-To-Definition on `struct`, `enum`, `interface`, and spaceless `:Type`):**
  1. Open a `struct`, `enum`, or `interface` file and make an unsaved edit: confirm Zed's outline keeps all fields, variants, methods, and signals.
  2. Run Go-To-Definition on spaceless `func check(pos:Position)` or `pos::Position`: confirm Zed jumps directly to the `struct Position` line (not line 1 comments).
  - **Status:** Verified over JSON-RPC (`round15b_red::r15b_step4_*`, `round15b_real::r15b_step4_*`); **verified by owner in live Zed (`7bfc34f`)**.

## Round 15C owner checks

Reinstall `mint` (`cargo install --path crates/mint-cli --locked`), restart language servers in Zed (`editor: restart language server`), enable Zed inlay hints (`"inlay_hints": { "enabled": true }` or `editor: toggle inlay hints`), and verify (`docs/ROUND15C_HINTS.md`):

- **R15C-01 (Array, dictionary, nested table, and `Enum.Variant` field & top-level hints):**
  1. Write `var nums = {1, 2, 3}`, `var cfg = {b = "ok", a = 1}`, `var lookup = {["x-y"] = true}`, `var grid = {{1, 2}, {3, 4}}`, `var mode = Mode.Idle`, and top-level `local TOP = {1, 2}`: confirm `: {number}`, `: { a: number, b: string }`, `: { [string]: boolean }`, `: {{number}}`, `: Mode`, and `: {number}` appear cleanly, while `var empty = {}` and `var mixed = {1, "a"}` show no guessed hint.
  - **Status:** Verified against real `luau-lsp 1.70.1` + `rojo 7.7.0` (`round15c_real`, `round15c_red`); **owner check pending in live Zed**.
- **R15C-02 (`has` owned fields, `<Class>.new(...)` constructor args, `{ ... }` call args, and `on` handler parameters):**
  1. Write `has bag := Bag.new(4, "canvas")`, `signal Scored(points: number, bonus: boolean)`, `on Scored(points, bonus)`, `on Heartbeat(dt)`, and a body call `TakeItems({ 7, 8 })`: confirm `: Bag`, `capacity:`, `label:`, `points: number`, `bonus: boolean`, `dt: number`, and `items:` before `{ 7, 8 }` all appear cleanly.
  - **Status:** Verified against real `luau-lsp 1.70.1` (`round15c_real`); **owner check pending in live Zed**.
- **R15C-03 (Error-line suppression & recovery):**
  1. Introduce a syntax or type error on one line of a file that has hints on neighbouring lines: confirm hints on the broken line disappear while healthy lines keep theirs, and return once fixed.
  - **Status:** Verified (`round15c_red::r15c_error_lines_suppress_inlay_hints`, `round15c_real::r15c_real_warm_vs_cold_inlay_hint_differential_and_examples`); **owner check pending in live Zed**.
- **R15C-04 (Per-kind `inlayHints` switches):**
  1. In `.zed/settings.json`, set `"inlayHints": { "fieldTypes": false, "parameterNames": "literals" }` under `lsp.mint-lsp.initialization_options` and save: confirm `var`/`has` field type hints and non-literal call-argument parameter names hide while body `local` type hints and literal argument names remain.
  - **Status:** Verified against real `luau-lsp 1.70.1` (`round15c_real`); **verified by owner in live Zed (`d37cb9f`)**.

## Round 15D owner checks

Reinstall `mint` (`cargo install --path crates/mint-cli --locked`), rebuild the Zed dev extension (`zed: install dev extension` on `zed/`), restart language servers in Zed (`editor: restart language server`), and verify (`docs/ROUND15D_COVERAGE.md`, `docs/ROUND15B_BUGHUNT.md` §6):

- **R15D-01 (Completion and signature help outside `func` bodies — `var`, `const`, `local`, `has`, `func` defaults, `struct` defaults):**
  1. In a class file, type `var pos = ` (and press `ctrl-space` or type `Pos` / `Vector3.` / `Enum.Material.` / `Goblin.` / `Instance.new("`): confirm visible project classes/structs/enums, Luau/Roblox globals (`Vector3`, `math`, `Enum`), `.`/`:` members, and creatable Roblox class names inside `Instance.new("|")` appear just as they do inside a `func` body, while `self` is excluded on ordinary `var` and offered on `@ready var`.
  2. Repeat on `const ORIGIN = `, top-level `local OFFSET = `, `has pet := Goblin.`, `func Hit(dmg: number = `, and inside a `struct` file on `origin: Vector3 = Vector3.`: confirm completion and `(` / `,` signature help (`var x = Goblin.new():Hurt(`) work across all six outside-`func` initializer sites.
  - **Status:** Verified against real `luau-lsp 1.70.1` + `rojo 7.7.0` (`round15d_real`, `round15d_red`); **owner check pending in live Zed**.
- **R15D-02 (Annotations, declaration clauses, and Mint body constructs):**
  1. Type `@replicated(` and `@remote(`: confirm argument keys (`rate`, `priority`, `mode`, `to`, `rateLimit`, `reliable`, `timeout`) and values (`"always"`, `"changed"`, `all`, `true`, `false`) complete; in a project with a custom `plugin.config`, confirm custom `@` annotations complete on matching targets.
  2. Confirm `const` completes at member start, `var`/`func` complete after `requires ` in a `Component`, `delegates` completes after `has inv := Inventory.new() `, `before`/`after`/`priority`/`phase` (and peer system/class names) complete after `on Heartbeat(dt: number) `, and `match`/`case` (`Enum.Variant`), `is` (classes/interfaces), and `replicate(` (`@replicated` fields) complete inside function bodies.
  - **Status:** Verified over JSON-RPC and real `luau-lsp 1.70.1` (`round15d_red`, `round15d_real`); **owner check pending in live Zed**.
- **R15D-03 (Hover on annotations, services, and engine events):**
  1. Hover `@server` / `@replicated`, `Workspace` on `service Workspace`, and `Heartbeat` on `on Heartbeat(dt: number)`: confirm concise Markdown hover cards appear, while hovering bare keywords (`var`, `func`, `if`, `end`) and rewritten declaration names still shows nothing (`D155`).
  - **Status:** Verified against real `luau-lsp 1.70.1` (`round15d_real`, `lsp_navigation`); **owner check pending in live Zed**.
- **R15D-04 (Go-to-definition, document symbols, Tree-sitter outline, and new snippets):**
  1. Run Go-to-Definition on a method name in `has inv := Inventory.new() delegates Add` (jumps to `func Add` in `Inventory.mint`, not the `has` line), `super.Hurt` and `override func Hurt` (jumps to `Base.mint`'s `func Hurt`), `on Defeated` / `on inv.Updated`, and a same-file `type Pair` or `const MAX`: confirm each jumps to the declaration line.
  2. Open Zed's outline panel on a file containing `const`, `local`, `type` / `export type`, `on`, and `requires`: confirm all appear in source order.
  3. Type `const`, `ready`, `reactive`, `service`, `tagcomp`, `type`, and `requires`: confirm the 7 new Zed snippets expand cleanly (`29` snippets total).
  - **Status:** Verified (`round15d_real`, `zed_check.py` `19/19`, `zed_snippets`); **owner check pending in live Zed**.
- **R15D-05 (Syntax robustness & multi-line diagnostic honesty):**
  1. Type a bare `@` above `className Hero`: confirm a single `MINT0120: expected an annotation name after '@'` appears on `@` without cascading a bogus error onto `className Hero`.
  2. Under `typeStrict = true`, write a multi-line `var pos: {\n    x: number\n} = "wrong"` and save: confirm both Zed and `mint check` report `Expected this to be '{ x: number }', but got 'string'` with zero internal `__mint_*` alias names.
  - **Status:** Verified (`round15d_red::r15d_step4_*`, `round15d_real::r15d_step4_*`); **owner check pending in live Zed**.
- **R15D-06 (Missing `rojo` hint):**
  1. Run `PATH="" ~/.cargo/bin/mint check` in a built project (or set `"rojo": "/nonexistent/rojo"` temporarily): confirm the error names `rojo` and directs you to `mint setup`.
  - **Status:** Verified (`round15d_red::r15d_step5_missing_rojo_mentions_mint_setup_in_cli_and_lsp`).

**Owner verification summary (Rounds 15, 15B, 15C, and 15D):** After `cargo install` of `arena/2610c88b-mint` and rebuilding the Zed dev extension on the owner's machine, the full gate (`scripts/check-all.sh`) and Zed checks `R15-01`–`R15-08`, `R15B-01`–`R15B-05`, `R15C-01`–`R15C-04`, and `R15D-01`–`R15D-13` all passed, with one accepted observation on `R15D-12` (`const` and `phase` highlight in plain text colour until `tree-sitter-cli@0.25.10` grammar regeneration; see `docs/PROGRESS.md`, "Round 15D owner verification").

**Local check on Zed 1.33.0 (2026-12-28, Linux, isolated profile, `mint` and the extension built from this branch):** `mint lsp` starts (with `binary.path` and `"arguments": ["lsp"]`; see [Settings](#settings)), diagnostics publish, `editor: format` indents an unsaved file, the `Luau.LocalUnused` quick fix (`Prefix unused variable 'unused' with '_'`) applies and the diagnostic goes away, go to definition on `Greeter` in `package Greeter` and `Greeter.hello("x")` opens `lib/Greeter.luau`, and `textDocument/semanticTokens/full` is requested and answered when `languages.Mint.semantic_tokens` is `"combined"` (see [Formatting, quick fixes and semantic tokens](#formatting-quick-fixes-and-semantic-tokens)). Seen in Zed's log with `binary.path` set and no `arguments`: `args: []`, `mint` prints its usage and exits, and Zed reports `Server reset the connection`. Not looked at: the colours a theme gives the semantic tokens, and the `internal-luau` engine in Zed.

**Local check of the `internal-luau` engine in Zed 1.33.0 (2026-12-30, Linux, isolated profile, `mint` built with `--features internal-luau`, the Mint extension built from `zed/`):** with `lsp.mint-lsp.binary.path` set to that `mint`, `"arguments": ["lsp"]`, an `internal`-engine option and the project's `mint.config`, Zed's log showed `starting language server process ... args: ["lsp"]` and the server's trace showed `initialize` with `"luauEngine":"internal"`, `didOpen src/Hero.mint`, a compiled check and the published `MINT0410` warning on the unopened `Buyer.mint`; no `luau-lsp` child process was started. `editor: toggle inlay hints` showed Mint's and the internal engine's hints in `Hero.mint` (`local left: number`, `local values: { a: number, b: number }`, `local combine: (first: number, second: string) -> number`, call-argument names `first:`, `second:`, `amount:`); the trace recorded inlay hint requests for `Hero.mint` and `Shop.mint`. A hover popup on `health` showed `number`, and F12 on `Greeter.hello` in `Shop.mint` opened `lib/Greeter.luau` with `hello` at line 2, character 19. In this run the project's `.zed/settings.json` with `languages.Mint.inlay_hints.enabled` alone did not show hints before the toggle. Checked on 2026-12-31 (see the semantic-token and UI paragraph above): theme colours of semantic tokens, completion, signature help, rename and document highlights in the UI. Not checked: other Zed versions.


