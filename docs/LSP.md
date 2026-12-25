# The Mint language server (`mint lsp`)

`mint lsp` is a Language Server Protocol server for `.mint` files. It speaks LSP over standard input and output, so any editor with an LSP client can use it. It is part of the `mint` program; there is nothing else to install for Mint's own diagnostics.

It works at compile time only. It does not run your game and does not need Roblox Studio.

## What it does

| Feature | Who answers | Notes |
|---|---|---|
| Mint diagnostics (syntax, names, sides, replication, lints) | Mint | For unsaved text, as you type. |
| Type errors and Luau lints | luau-lsp, through Mint | Needs luau-lsp; Mint builds the sourcemap itself by default and writes any missing generated module into the output folder. Multi-line internal `__mint_*` type aliases are rewritten back to your declared Luau type. See "Type checking". |
| Hover | Mint + luau-lsp | Inside function bodies and parameter names (luau-lsp), plus Mint annotations (`@server`, `@replicated`, ...), `service` names, and `on` engine events (Mint). |
| Go to definition: class names, `Class.member`, `self.member`, members of the class and its parents, `delegates` methods, `super.Method`, `override func`, `on` signal/field targets, and same-file `type`/`const`/`local` | Mint | Across files and within the open buffer. Works without luau-lsp and while a file has errors. |
| Go to definition: locals and parameters | luau-lsp, through Mint | Inside function bodies. |
| Document symbols (outline) | Mint | Classes, `struct`/`enum`/`interface` declarations, fields (`var`), `const`/`local`/`type`/`export type`, `func`, `signal`, `on` handlers, and `requires` clauses. Works while a file has errors. |
| Completion: annotations and their key/value arguments, declaration and top-level `const`/`type`/`export` keywords, names after `extends`, `use`, `implements`, `has`, `delegates`, `requires`, `on` (including `before`/`after`/`phase`), `override func`, `service`, `package`, `match`/`case`, `is`, `replicate(...)`, and types (`var a: `, parameter/return types, `struct` fields, `interface` methods, `type Name = `, `local b: `, compound `{ x: }` and `(a: ) -> `) | Mint | From the position, on unsaved text, while the project has errors. See "Completion". |
| Completion in function bodies and declaration initializers (`var`, `const`, top-level `local`, `has`, `func` parameter defaults, `struct` field defaults): members after `.` and `:`, locals, parameters, globals, `Instance.new("|")` | luau-lsp, through Mint, with Mint's own names | Needs luau-lsp and text that compiles apart from the line being typed (Mint's own names and visible receiver members remain available even without luau-lsp). See "Inside function bodies and declaration initializers". |
| Signature help (the parameters of the call being written) | luau-lsp, through Mint | Inside function bodies and declaration initializers (`var`, `const`, `local`, `has`, `func` defaults, `struct` defaults). See "Signature help". |
| Inlay hints: types on `var`, `has`, `on` parameters, void `func` `: ()`, and `local` / `const` / `for` bindings; parameter names at call arguments | Mint + luau-lsp | On Mint declarations and inside function bodies and top-level statements. See "Inlay hints". |
| References and rename: `className`, `struct`, `enum`, `interface` names | Mint | Whole-project search over project files and open buffers, skipping strings and comments. Locals, parameters and members declared in a project module (class fields/methods and local table fields) are answered by the in-process engine with `luauEngine: "internal"` in an `internal-luau` build; member references cover every loaded module, and a class member declaration in another file is included through its Mint schema. |
| Document highlights (`textDocument/documentHighlight`) | Mint + the in-process engine | In the current file only: `className`, `struct`, `enum` and `interface` names, all answered by Mint. With `luauEngine: "internal"` in an `internal-luau` build also locals, parameters and project members declared in a loaded module. The declaration has kind 3 (write); uses have kind 2 (read). |
| Formatting, code actions | nobody | Not implemented. |

Mint does not check types. Type checking is luau-lsp's job, on the Luau that Mint generates; Mint maps the results back to your `.mint` text. In a build with the optional Cargo feature `internal-luau` and `luauEngine: "internal"`, the in-process Luau analysis engine answers type diagnostics, hover, go-to-definition of locals/parameters/members inside one module, body completion, signature help, the Luau inlay hints and (inside the current file) references/rename of locals and parameters instead, and no `luau-lsp` process is started.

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
    "luauDiagnostics": "on-save",
    "rojo": "internal"
  }
}
```

The names `command`, `filetypes` and `rootPatterns` differ from client to client; look up what your editor calls them. `initializationOptions` is passed to the server as it is, and every key in it is optional.

### Options (`initializationOptions`)

| Key | Default | Meaning |
|---|---|---|
| `debounceMs` | `150` | How long the server waits after the last keystroke before it checks. `0` checks at once. Values above 10000 are read as 10000. |
| `onChange` | not set | Which lints are shown for unsaved text. When not set, a lint appears at its stage, which `mint lints` prints in brackets: a `compile` or `post-compile` lint (today that is every lint) appears when the file is opened or saved and is withdrawn from a file while it has unsaved edits. `"all"` shows every lint as you type. Errors are always shown as you type. |
| `buildOnSave` | `false` | Run the equivalent of `mint build` when a `.mint` file is saved. Off by default: the server then writes only its cache files and any generated module that is missing from the output folder (see "What it writes"). |
| `luauLsp` | `true` | Start luau-lsp for type checking, hover, definitions of locals, inlay hints, and completion and signature help in expressions and declaration initializers. `false` turns all of them off. |
| `luauDiagnostics` | `"on-save"` | When diagnostics from `luau-lsp` (`source: "luau-lsp"`) are shown in the editor. `"on-save"` withholds `luau-lsp` diagnostics on a file while it has unsaved edits and shows them as soon as the file is saved (or reverted to its saved text); Mint's own errors (`source: "mint"`) always update as you type. `"live"` shows `luau-lsp` diagnostics on unsaved edits too. `"build-only"` suppresses `luau-lsp` diagnostics in `mint lsp` so they appear only in `mint check` and `mint build` (hover, go-to-definition, completion, and inlay hints stay active when `luauLsp` is `true`). Any other value logs a warning once and falls back to `"on-save"`. |
| `bodyCompletion` | `true` | Ask luau-lsp for completion and signature help in function bodies and declaration initializers (`var`, `const`, `local`, `has`, `func` parameter defaults, `struct` field defaults). That starts a second luau-lsp process per project at the first such request. `false`: no second process; completion offers Mint's own names only, and signature help is not announced. |
| `luauEngine` | not set | `"internal"` uses Mint's optional in-process Luau analysis engine instead of starting the external `luau-lsp` process. It needs a `mint` built with the Cargo feature `internal-luau`; without that feature the server logs a note once and uses `luau-lsp`. In this mode type diagnostics still come from Luau analysis (mapped to `.mint` positions) with the same `luauDiagnostics` timing, and the engine also answers hover, go-to-definition of locals, parameters and members, completion and signature help in function bodies and declaration initializers, Luau inlay hints (local and numeric `for` types, unannotated function-value parameters, parameter names at call arguments), and references/rename of locals, parameters and members declared in the project (member references include uses in other loaded modules); Mint's own declaration hints are shown as well. No `luau-lsp` process is started. Go-to-definition from the engine also follows a member or local of another loaded module (a required package) and a property or global member declared in the project's definitions file, which opens that file. Limits: a target in generated code that has no `.mint` text (such as `Class.new`) is not mapped; external/Roblox member references and inherited-member uses are not answered, and the engine's hover text is Luau's type text rather than a `luau-lsp` answer. Other values keep the default. |
| `inlayHints` | `true` | Answer `textDocument/inlayHint` with Mint's declaration hints (`var` and `has` field types, `<Class>.new(...)` constructor parameter names, untyped `on` parameter types, void `func` `: ()`, and top-level table `local`/`const` types) and luau-lsp's body hints. Accepts `true`, `false`, or an object (`enabled`, `variableTypes`, `fieldTypes`, `parameterNames`, `parameterTypes`, `functionReturnTypes`, `typeHintMaxLength`), and can also be updated live via `workspace/didChangeConfiguration`. `false` (or `{"enabled": false}` at start-up): the capability is not announced and luau-lsp is not told to make hints. Your editor has its own switch as well, and in Zed that one is off by default. See "Inlay hints". |
| `rojo` | `"internal"` | How the Rojo sourcemap is built: `"internal"` builds it inside Mint from the project file and the generated files on disk, with no `rojo` program needed. Any other value is the Rojo program to run for `rojo sourcemap` (for example `"rojo"` or a path). `mint check` reads the same choice from the `rojo` key in `mint.config` (default `internal`). |
| `trace` | not set | Write a trace to this file (a path), or to the server's stderr (`"stderr"`). See [Trace](#trace). |

## Type checking (luau-lsp)

Type checking needs three things:

1. **luau-lsp.** The server runs the program named by `analyzer` in `mint.config`, or `luau-lsp` from `PATH` if there is none. It is started as `luau-lsp lsp`.
2. **Roblox type definitions.** `definitions` in `mint.config` names the definitions file. It is passed as `--definitions=@roblox=<file>`.
3. **Generated modules in the output folder.** luau-lsp finds the module behind each `require` through a Rojo sourcemap. By default (`"rojo": "internal"`) Mint builds that sourcemap itself from the project file and the generated files on disk, so no `rojo` program is needed; setting `rojo` to a program name or path runs that program instead. After a check that compiles, Mint writes any generated module that is not in the output folder yet, so no prior `mint build` is needed; a new class works the same way. It also removes generated modules the check no longer produces, using the files this server session wrote and the `outputs` list in `<cache>/manifest.json` from the last build; other files in `out/` are not touched. If a stale file cannot be removed, type checking is paused with that error.

```
# mint.config
analyzer = tools/luau-lsp
definitions = types/globalTypes.d.luau
analyzerFlags = LuauSolverV2=true
```

Each `analyzerFlags` entry `NAME=VALUE` is passed to luau-lsp as `--flag:NAME=VALUE`, the same as for `mint check`. Changing `analyzer`, `definitions`, `analyzerFlags` or `typeStrict` restarts luau-lsp at the next check.

`typeStrict = true` makes luau-lsp check every file that has no mode comment of its own in strict mode, the same as for `mint check`. The server writes `{"languageMode": "strict"}` to `<cache>/lsp/strict.luaurc` and starts luau-lsp with `--base-luaurc <that file>`. Without the key there is no file and no argument. A file whose first line is `--!strict` or `--!nonstrict` keeps its own mode. What strict mode finds and what it cannot find is in [LANGUAGE.md](LANGUAGE.md), "Nil safety".

After each check that compiles, the server gives luau-lsp the newly generated Luau in memory; only modules missing from the output folder are written there so luau-lsp can resolve them. By default (`"luauDiagnostics": "on-save"`), `luau-lsp` diagnostics are withheld on a buffer while it has unsaved edits and published on save, while Mint's own fast checks — including syntax, declarations, side rules, unknown identifiers, closed-world member checks (`Enum.<Variant>`, `Struct.<Member>`, `System.<Member>`, `Class.<Member>`, `self.<member>`/`self:<Method>()`), and direct `game:GetService("<Literal>")` validation (`MINT0320`) — run live as you type without needing `mint build` or `luau-lsp`. Set `"luauDiagnostics": "live"` to show `luau-lsp` diagnostics on unsaved edits too, or `"build-only"` to leave them to `mint check` and `mint build`.

### What you see

A diagnostic from luau-lsp has `source` `luau-lsp` and a code such as `Luau.TypeError`. Mint's own have `source` `mint` and a code such as `MINT0410`. When both report the same place, both are shown.

- **On text you wrote** (inside a function body): the diagnostic is on the exact words. Certainty `definite`.
- **In code Mint generated** (the constructor, type declarations, replication plumbing): there is no text of yours to point at. The diagnostic goes on the declaration the code was generated for, or on the `className` line. It is marked certainty `possible`, lists the possible causes, names the generated file, line and column, and offers no fix. It can mean a bug in Mint, or a declaration whose types do not fit together.

Certainty and the list of causes are also in the diagnostic's `data` field, for clients that can show them.

### False-positive filter table

Mint never runs a broad message filter over `luau-lsp` output. Only proven compiler translation artefacts — where Mint's own codegen emitted a binding the user did not write and cannot silence — are dropped, in both `mint check` and `mint lsp` (`codegen::filtered_alias_unused_artefact`, logged to the [trace](#trace) whenever fired):

| Filtered `luau-lsp` diagnostic | Exact match condition | Near-misses that still warn |
|---|---|---|
| `Luau.LocalUnused` (`Variable '<alias>' is never used; prefix with '_' to silence`) | File is `extends System` with `className <alias>` where `<alias> != <file_stem>`, and the diagnostic's generated Luau line and column fall inside the compiler-emitted prologue `local <file_stem> = {} :: any; local <alias> = <file_stem>; ` (`D207`) | Any `local <alias> = ...` written by the author on a body line; any other unused local or parameter; unused `service` declarations; `Unknown global 'script'` and `Unknown type` (never filtered — hiding them masks broken cross-class type checking) |

### While the project does not compile

Mint generates nothing while it reports an error anywhere in the project, so luau-lsp has no new code to check. The rule for each open file:

| The file | What is shown |
|---|---|
| Its text is the text of the last check that compiled | Its type errors, as luau-lsp reported them for that check. This also holds for a file opened only after the project broke. |
| Its text has changed since then, or the project has not compiled once in this session | No type errors, and one information diagnostic on the first non-empty line (line 1 when non-empty; `source` `mint`, code `type-checking-paused`): "Luau type checking is paused: Mint reports N errors in this project (the first is at FILE:LINE: [CODE] MESSAGE) ...", with `relatedInformation` links to the blocking errors when the editor supports them. |

So a type error never goes missing without a word: a file shows either its type errors or the note. The note goes away at the first check that compiles. The same note, with the reason, is shown on a file when the output folder cannot be written or a Rojo sourcemap cannot be built (see the next table).

A session "has not compiled once" when the server was started, or restarted, while the project was already broken. An editor that is quit and started again starts a new server, so this is what you see after reopening the editor on a broken project.

Closing files does not lose the last check that compiled. A project stays loaded after its last file is closed, so when you close a tab, break another file and open the tab again, the tab shows its type errors and not the note. The server keeps two projects this way; see [Limits](#limits).

The note is not shown when type checking is switched off (`luauLsp: false`) or when luau-lsp could not be started; that is said once, as described below.

### When something is missing

Each of these is reported once per session with a `window/showMessage`, and Mint's own diagnostics keep working in every case:

| Situation | What happens |
|---|---|
| luau-lsp cannot be started | One informational message. No type checking, no hover, no definitions of locals. Not retried until the server is restarted. |
| A generated module cannot be written into the output folder | One informational message with the path and error, and the `type-checking-paused` note as above. Retried at the next check. |
| The sourcemap cannot be built (Mint's internal builder reports an error, or the configured Rojo cannot be run or `rojo sourcemap` fails) | One informational message with the error, and the `type-checking-paused` note as above. Retried at the next check. |
| luau-lsp exits unexpectedly | Restarted after 0.2 s, then 0.4 s; logged, not shown. The third exit within a minute stops the restarts, with one warning. |
| luau-lsp does not answer a hover or definition request within 10 s | The request is answered with nothing. |

`mint lsp` writes its Rojo sourcemap atomically to `<cache>/lsp/sourcemap.json` (temporary sibling file plus rename, so an existing valid sourcemap is never truncated on failure) and passes workspace name `mint` to its managed `luau-lsp` children (`D209`). If an editor displays `Failed to load sourcemap.json for workspace '<Folder>'. You can use the Studio Plugin for DataModel info instead`, that popup comes from a separate standalone `luau-lsp` started by the editor's Luau extension on `.luau` files (for example `out/*.luau`), not from `mint lsp`; see [ZED.md](ZED.md#avoiding-the-luau-extensions-sourcemapjson-popup).

## Completion

With `luauEngine: "internal"` in an `internal-luau` build, the same probe finds the generated place, and the in-process engine answers the Luau part (members, locals, parameters, globals, types and signature help) instead of the second `luau-lsp` process; the filtering of items is the same as described below. The first request no longer starts a process, so it does not pay the start-up wait, and the probe writes no generated module or sourcemap for luau-lsp.

Mint completes what its own index knows for certain, and nothing else. An item is offered only where the compiler accepts it: `@replicated` is not offered in a class that is not `@server`, `use` lists components and not classes, `Shutdown` is not offered to a client class. Where the server cannot tell what the position is, it offers nothing, and the editor falls back to whatever it does by itself (Zed: words from the buffer).

It does not wait for a check and does not need the project to compile. The text is the editor's buffers for open files and the last checked text for the others; in a project that has not parsed since the server started, the files on disk.

| Where the cursor is | What is offered |
|---|---|
| After `@` | `server`, `client`, and the annotations of the enabled built-in and project plugins that fit this class or member (`replicated`, `bind`, `component`, `ready`, `remote`, custom `plugin.config` annotations). |
| Inside `@replicated(...)` or `@remote(...)` | Named argument keys (`rate`, `priority`, `mode`, `to`, `rateLimit`, `reliable`, `timeout`) and valid values (`"always"`, `"changed"`, `all`, `true`, `false`); after `@bind(`: server classes that replicate something. |
| Start of a line in the class header | The header keywords that are not there yet and fit the class: `extends`, `className`, `use`, `implements`, `service`, `package`, `tags`, `dynamic tags`, `tracked tags`, `pooled`; in an empty file also `enum`, `struct`, `interface`. |
| Start of a line between members | `var`, `const`, `private`, `static`, `reactive`, `func`, `signal`, `on`, `has`, `type`, `export`, and `override` or `requires` where they apply. |
| After `export` | `type`. After `requires` in a `Component`: `var`, `func`. |
| After `private`, `static`, `reactive`, or an annotation | The words that may follow, in the order the compiler accepts. |
| After `extends` | Classes this class can inherit from, and `System`, `Component`. |
| After `use` | Components. After `implements`: interfaces. Both continue after a comma. |
| After `className` | The file's name, if no other class has it. |
| After `service` or `package` | Roblox services that exist on the class's side, or declared packages; continues after a comma and inside `{ ... }` header blocks. |
| After `on` | The signals of the class, its parents, composed components, and owned `has` fields, reactive `<Field>Changed` signals, and the scheduled events of the class's side that have no handler yet. After `on ...(...)`: `before`, `after`, `priority`, `phase`, and peer system/class names after `before`/`after`. |
| After `override func` | The parent's public methods that are not overridden yet, with their signature. |
| After `has name :=` | Classes this class can own, plus Luau/project expression completions. After `has name := Class.new(...)`: `delegates`; after `delegates`: that class's public methods (continuing after a comma). |
| Declaration initializers (`var name = `, `const NAME = `, top-level `local name = `, `func F(x: T = `, `struct` field `x: T = `) | Visible project classes, structs, enums, systems, top-level `const`/`local` bindings (`self` and instance fields on `@ready var`), `Instance.new("|")` creatable Roblox classes, and luau-lsp's globals, constructors, and `.`/`:` members (`D218`). |
| Type positions (`var name: `, `requires var name: `, `local name: `, parameter types, `func` return types, `struct` fields, `interface` method signatures, `type Name = `, `export type Name = `, compound `{ x: }`, `(a: ) -> `, `val :: `, and multi-line type continuations) | Luau built-in types (`boolean`, `number`, `string`, `any`, `buffer`, `never`, `nil`, `thread`, `unknown`, `vector`), bare `type` aliases declared in the same file, visible non-cyclic Mint types (`class`, `System`, `Component`, `interface`, `enum`, `struct`), and the 907 non-deprecated Roblox `Instance` classes and `DataType` names verified against both `spikes/roblox/API-Dump.json` and `spikes/analyze/globalTypes.d.luau` (`data/roblox-types.json`). On `@replicated var` and `@remote static func`, only wire-serializable types are offered (`Player` first on server remotes). |
| Start of a statement in a function body | `local`, `if`, `for`, `while`, `repeat`, `match`, `replicate`, and the names below. |
| Mint body constructs (`match `, `case `, `val is `, `replicate(`) | Expressions after `match `; enum variants (`Enum.Variant`) after `case ` and `,`; visible classes and interfaces after `is `; and the class's `@replicated` fields inside `replicate(...)`. |
| Where a name is used in a function body (a statement, after `=`, `(`, `,`, an operator, `return`, `if`, `while`, ...) | The names the compiler resolves there without `self.`: the class's fields, methods and signals, the ones it inherits, what `use`d components provide (in a `static func` only the static members), and the classes, components, interfaces, enums and structs of the project that the file's side can see. Then luau-lsp's items: see below. |

Nothing is offered by Mint: in a comment or a string (except `Instance.new("|")`); when unrelated non-delimiter text follows the cursor outside a type position; at fresh binding name sites (`className |`, `var |`, `const |`, `func |`, `struct |`, `enum |`, `interface |`); for duplicate member, parameter, or `type` alias names; and in a class whose header contradicts itself (two sides, one annotation twice).

Names are matched as written: `use`, `implements` and `has` take the name after `className`, which need not be the file's name.

Each of Mint's items replaces the word being typed (including the remainder of an existing type identifier when editing or tabbing into a snippet placeholder in a type position) with plain text. There are no placeholders and no edits elsewhere in the file. The list is complete for the position (`isIncomplete: false`, with one exception below), in the order it should be shown (`sortText`). The trigger characters are `@`, `.`, `:`, and `" "` (space triggers are gated to header/declaration/type/initializer contexts such as `: `, `= `, and `:= `, and return empty on blank indentation lines and general body spaces so ordinary spaces never pop up noise).

The rules were found by compiling, and a test keeps them honest: it puts the cursor before every line of every file of a 22-file project, with 49 different line beginnings, accepts every item that is offered, finishes the declaration or the statement, and compiles the project (`crates/mint-core/tests/complete_properties.rs`; about 5,700 compiles). Two errors are allowed there, because they are about what the user writes next and not about the item: a class that `implements` an interface must still write its methods, and a host that `use`s a component must still provide what it requires.

### Inside function bodies and declaration initializers

Inside function bodies and declaration initializers (`var`, `const`, top-level `local`, `has`, `func` parameter defaults, and `struct` field defaults), the names and types belong to Luau, so luau-lsp is asked (`D153`, `D218`). It cannot be asked about the `.mint` text, and the line being typed does not compile (`position.` is a syntax error). So Mint compiles a copy of the buffer in which the word at the cursor is a placeholder name and the line is closed where it is open (brackets, `then`, `do`, `end`; or wrapped in a temporary probe function for `struct` field defaults), finds the placeholder in the generated Luau, puts the typed word back there, and asks luau-lsp at that place. Only the compiler knows what the line means: `position.` in a class with a field `position` is `self.position.` in Luau, whereas `self` is excluded from ordinary `var`, `const`, and `struct` initializers and allowed in `@ready var`.

| Typed in a function | luau-lsp is asked after | Offered |
|---|---|---|
| `position.` (a field of type `Vector3`) | `self.position.` | `X`, `Y`, `Z`, `Magnitude`, `Unit`, `Dot`, ... |
| `Enemy.` (a class of the project) | `Enemy.` | `new`, `is`, `cast`, its functions |
| `Enemy.new():` | `Enemy.new():` | the methods |
| `self.` / `self:` | the same | the class's members / its methods |
| `point.` (a local) | `point.` | the fields of its inferred type |
| `le` (a free name) | `le` | Mint's names (above), then locals, parameters and globals |

What is kept of luau-lsp's answer:

- An item is dropped when its label starts with `__` (Mint's generated names), when it would edit another place of the file (`additionalTextEdits`, such as an automatic `require` or `GetService` line), or when its `textEdit` covers anything but text you typed on the cursor's line. No item changes a line other than the cursor's.
- For a free name (not after `.` or `:`), a name is kept only when the compiler resolves it in a `.mint` body too: a word of the buffer (locals, parameters), `self`, or a global Mint knows. Names that exist only in the generated module are dropped. Of Luau's keywords only the values stay (`true`, `false`, `nil`, `not`, `and`, `or`, `function`); the statements are Mint's, offered where a statement can start.
- `command` and `data` are removed. A function is offered as luau-lsp writes it (`Count()$0` when the editor supports snippets).
- luau-lsp's items come after Mint's, in luau-lsp's order.

luau-lsp's items are missing, and Mint's own are still offered, when:

- **No copy compiles.** Up to three repairs of the line are tried. If the file has another error, or another file of the project does, nothing is generated and luau-lsp has nothing to read. The Mint diagnostic says where.
- **luau-lsp is missing, the sourcemap cannot be built, the output folder cannot be written, or `luauLsp` or `bodyCompletion` is `false`.** The message for the missing program is the one from "When something is missing"; it is not repeated.
- **luau-lsp does not answer within 5 seconds, or exits.** After three exits within a minute it is not started again for the project until the server restarts; one log line says so.
- **A newer request arrives.** The older one is answered with Mint's items at once.

The first request in a project starts the second luau-lsp process and waits for it (2.2 s measured, on the two-file test project); later requests took 17 to 85 ms (the long ones are the full list of names, 115 items). If the start takes longer than 5 seconds the answer is Mint's items with `isIncomplete: true`, so that the editor asks again at the next keystroke.

The text for completion goes to a **second luau-lsp process**, never to the one that checks types: a half-typed line must not appear in the diagnostics, and the diagnostics must not wait for completion. It reads the same sourcemap and definitions and costs the same memory again (143 MB measured on the test project). It is started at the first request in a function body, not before, and is stopped with the server or when its project is let go.

## Signature help

Inside the brackets of a call in a function body or declaration initializer (`var`, `const`, top-level `local`, `has`, `func` parameter default, or `struct` field default), `textDocument/signatureHelp` answers with luau-lsp's signature for that call and the parameter the cursor is at. The place is found as for completion: a copy of the buffer is compiled, so `Heal(` is asked about as `self:Heal(`. It works while a name, a number or a string is being typed as an argument, and with or without the closing bracket.

The answer is luau-lsp's, unchanged: it shows the Luau signature, with `self` as the first parameter of a method (`function self:Heal(self: Hero, amount: number): ()`), and a signal's `Fire` with Mint's signal type. The answer is `null` (nothing to show) when no bracket is open before the cursor on its line, outside an expression or initializer, when the line does not compile even after repair, when luau-lsp knows no signature, and in every case listed above in which luau-lsp is not asked. The trigger characters are `(` and `,`. The capability is not announced when `luauLsp` or `bodyCompletion` is `false`.

## Inlay hints

An inlay hint is a small grey label the editor draws inside a line. Mint combines exact compiler-backed hints on Mint declarations with luau-lsp's hints inside function bodies and top-level statements (`D213`, `D217`):

```
var scores = {alice = 10}         var scores: { alice: number } = {alice = 10}
has bag := Bag.new(4)             has bag: Bag := Bag.new(capacity: 4)
func Move(where: Vector3)         func Move(where: Vector3): ()
on Scored(points, bonus)          on Scored(points: number, bonus: boolean)
local left = hp - amount          local left: number = hp - amount
Heal(left)                 ->     Heal(amount: left)
for index, name in names do       for index: number, name: string in names do
```

**Which hints.** On Mint declarations (`Class`, `System`, `Component`), the compiler emits:
- `: <Type>` after unannotated `var` and `has` declarations when the initializer's type is known with certainty: primitives (`number`, `string`, `boolean`), homogeneous non-empty arrays (`{number}`, `{{number}}`), records (`{ a: number, b: string }`) and homogeneous maps (`{ [string]: number }`), Roblox constructors and constants (`Vector3.new(...)`, `Instance.new("Part")`, `Color3.fromRGB(...)`, ...), visible `Class.new(...)` / `Struct.new(...)` / `Enum.Variant`, arithmetic/concatenation/comparisons/conditionals, and unambiguous standard-library calls (`table.create(n, v)`, `math.*`, `string.*`, `tostring`, `tonumber`);
- `<param>:` before arguments of `<Class>.new(...)` in `var` and `has` initializers (skipping `_`, variadic `...`, and arguments whose variable or field name matches the parameter name);
- `: <Type>` after untyped parameters of `on` handlers across own, inherited, component, and `requires var` signals, reactive `<Field>Changed`, `RunService` events (`Heartbeat`, ...), `System.<Signal>`, `<field>.<Signal>`, and `@bind` `target.<Signal>` / `target.<Field>Changed`;
- `: ()` immediately after the closing `)` of unannotated void `func` declarations (excluding `_init`, `_ready`, and `_destroy`, and omitting any unannotated `func` that returns a value);
- `: <Type>` on top-level `local` and `const` table constructors when luau-lsp omits unsealed module-scope table hints.

Inside function bodies and top-level statements, Mint asks luau-lsp for four kinds: the type of a `local` / `const` and of a `for` variable, the name of the parameter at each argument of a call (including table `{ ... }` and string `""` arguments), the type of an untyped parameter in a function value (`function(value)`), and the result type of a function value. Neither Mint nor luau-lsp emits speculative hints when a type is ambiguous (`{}`, `nil`, mixed arrays `{1, "a"}`, `table.freeze({...})`, or untyped `func` default parameters, which compile as `any?`).

**Where.** luau-lsp makes its hints for the generated Luau, so each luau-lsp hint is placed in your `.mint` text before it is sent: a type hint stands after a name you wrote, and a parameter-name hint stands before the argument you wrote (including `{ ... }`, `""`, and unary prefixes, or before a bare member where Mint inserted `self.` or `self:`). Raw luau-lsp hints on lines Mint rewrites (`var`, `has`, `func`, `on`, `signal`, `className`, annotations, generated prologue/constructor/`is`/`cast`) are dropped and replaced only by Mint's own compiler-backed declaration hints (`D213`, `D217`). Any line carrying an active error diagnostic (`severity == 1`) suppresses inlay hints on that line until the error is fixed.

**The request.** The editor asks for a range of lines. luau-lsp 1.70.1 answers with the hints of the whole file whatever range it is asked for, so Mint merges its declaration hints and cuts the answer to the range. A hint is `position`, `label` (one string), `kind`, and padding. Text edits ("insert this type") are not passed on, because luau-lsp's edits belong to the generated file.

**When there are none.** The hints belong to the text of the last check. In the moment between a keystroke and the next check, and while the file or the project does not compile, the answer is an empty list. When the check has caught up, the server sends `workspace/inlayHint/refresh`, and the editor asks again; it does so only for an editor that announces `workspace.inlayHint.refreshSupport`. The answer is also empty when luau-lsp is missing or has stopped, for a file outside a project, and when luau-lsp does not answer within 10 seconds.

**Switches.** `inlayHints` in `initializationOptions` (and in `workspace/didChangeConfiguration` under `settings.inlayHints` or `settings.mint.inlayHints`) accepts `true`, `false`, or an object of per-kind switches:

| Key in `inlayHints` | Default | Controls |
|---|---|---|
| `enabled` | `true` | Master switch (`false` disables all inlay hints). |
| `variableTypes` | `true` | Body and top-level `local` / `const` / `for` type hints (and sets the default of `fieldTypes`). |
| `fieldTypes` | inherits `variableTypes` | Mint `var` and `has` field type hints (`null` resets inheritance from `variableTypes`). |
| `parameterNames` | `"all"` | Call-site parameter-name hints: `"all"` (`true`), `"literals"`, or `"none"` (`false`). |
| `parameterTypes` | `true` | Untyped `on` handler parameter types and closure parameter types (`function(x)`). |
| `functionReturnTypes` | `true` | Void `func` `: ()` hints and closure / `local function` return types. |
| `typeHintMaxLength` | `50` | Maximum character length of a type label before `... *TRUNCATED*` (`0` disables truncation; `null` resets to `50`). |

`luauLsp: false` also turns inlay hints off. The editor decides whether hints are drawn at all: in Zed they are off until `"inlay_hints": {"enabled": true}` is set or `editor: toggle inlay hints` is run ([ZED.md](ZED.md#settings)).

## Limits

- **Inlay hints follow the last check and stay conservative.** While the text does not compile (or on a line with an active error diagnostic) there are none, and after an edit they come back with the next check. Empty tables `{}`, `nil`, mixed-type arrays, `table.freeze({...})`, untyped `func` parameters (`func F(n = 1)`, which accepts `any?`), `signal` lines, and unannotated value-returning `func` declarations have no inlay hints.
- **Inlay hints cannot be inserted.** Double-clicking a type hint to write the type into the file is luau-lsp's text edit for the generated Luau; Mint does not pass it on. Hints have no tooltip and cannot be clicked to go to the type.
- **Completion and signature help in a body need the rest of the project to compile.** One error anywhere else, and luau-lsp is not asked (see "Inside function bodies"). Mint's own names are still offered.
- **Completion and signature help in a body cost a check.** Each request compiles the project once to three times (one copy per repair tried) before luau-lsp is asked: 17 to 85 ms in all on a two-class project. On a large project a check takes much longer (see "Large projects are not live"); completion there was not measured.
- **A call split over several lines has no signature help.** The open bracket must be on the cursor's line. The same holds for completion's repairs: a bracket opened on an earlier line is not closed.
- **Type completion covers Luau, project, and Roblox type names.** After `var a: `, `local b: `, parameter/return colons, `struct` fields, `interface` signatures, `type Name = `, and inside `{ x: }` / `(a: ) -> `, Mint offers Luau built-in types, file-local `type` aliases, visible Mint types, and the 907 Roblox classes and data types in `data/roblox-types.json` (excluding deprecated, `Internal*`, and API-Dump classes absent from `@roblox` definitions, as well as generic definitions that require `<...>`). Variant names inside `enum` declarations are fresh bindings and are not completed.
- **No descriptions for the Roblox API.** luau-lsp is started with the definitions file and without a documentation file (`--docs`), and says so at each start: `luau-lsp: No documentation file given. Documentation will not be provided`. Hover and completion show the type of a Roblox name (`number`, `function print(number): ()`) and no text about it.
- **luau-lsp prints `terminate called without an active exception` when `mint lsp` is killed.** It ends that way whenever its input closes and no `shutdown` came first. Mint asks it to shut down, or kills it before closing the pipe (D160), so the line does not come from a stop in order; it comes when the editor kills `mint lsp` itself. Nothing is lost: the processes are gone. Details in [ZED.md](ZED.md#logs).
- **Completion items are not resolved.** luau-lsp 1.70.1 does not offer `completionItem/resolve`, so neither does Mint; an item carries the documentation luau-lsp put into it.
- **Positions that do not map are answered with nothing.** Hover and luau-lsp definitions work where the text of a function body went into the generated Luau unchanged, plus parameter names on `func` lines (found in the generated signature by name) and Mint's own Markdown hover on annotations (`@server`, `@replicated`, ...), `service` names, and `on` engine events (`D218`). Rewritten declaration names (`className`, `var`, `func` names, `signal`), parameters with default values, and annotation argument keys return nothing on hover (`D155`).
- **Hover on a keyword answers nothing.** `if`, `then`, `end`, `return`, `local` and the other words that are never a name have no type; luau-lsp would answer with the type of the code around them. `true`, `false` and `nil` are values and keep their hover.
- **Unclosed delimiters stop scanning inside a file.** Recovering parsers report independent header, declaration, semantic, and function-body errors in one pass (`D206`), whereas an unclosed `{`, `(`, `[`, or string stops scanning of the rest of that file until closed. An unknown name in a field's default value is found by luau-lsp, not by Mint, so it shows only when the project compiles.
- **Hover shows Luau, not Mint.** It is luau-lsp's text for the generated code: a field appears as a member of the generated type, and so on.
- **Hover and luau-lsp definitions need text that compiles.** While a file has a Mint error, or in the moment between a keystroke and the next check, they answer nothing. Definitions from Mint's own index still work.
- **`Class.new`, `is` and `cast` have no definition.** Mint generates them; no line declares them.
- **Type errors are shown for open files only.** `mint check` reports them for the whole project. Closing a file's tab removes its type errors from the editor's list; an editor that shows one file per tab until you edit it (Zed's preview tab) closes a file when you click the next one. Opening the file again brings them back.
- **A project stays loaded after its last file is closed.** Its diagnostics are withdrawn; its compiler state and its luau-lsp process stay, with the memory given below, until the server exits. At most two projects are kept without an open file: closing the last file of a third one lets go of the one closed longest ago, and that project starts from nothing when one of its files is opened again (if it is broken at that moment, its files show the `type-checking-paused` note).
- **Large projects are not live.** Each check runs Mint's cross-file passes over the whole project. Measured on a 2-CPU machine: about 45 ms from an edit to diagnostics on a 30-class project, type errors included; 1.7 s on 1,000 classes, 2.4 s with luau-lsp, and about twice that when the machine is busy. Add the debounce (150 ms) to each.
- **A class with thousands of members is slow.** Compile time grows with the square of the member count: one file with 3,000 funcs takes 17 s. A 6,600-line file with 200 funcs is fine.
- **Memory.** `mint lsp` held 10 MB on a 30-class project and 165 MB on 1,000 classes; luau-lsp held 140 MB and 327 MB. The second luau-lsp process, for completion in function bodies, holds about as much again from the first request on (143 MB on a two-class project; not measured on 1,000 classes).
- **Windows.** The server passes its test suite on Windows in CI. It has not been run there with an editor or with a real luau-lsp.

All figures are in `docs/PROGRESS.md` (Round 6, "M6 numbers"), with how to repeat them.

## Trace

The trace is for the question "what did the editor send, and what did the server do with it?". It is off by default. Either switch turns it on:

| Switch | Value | Read |
|---|---|---|
| `trace` in `initializationOptions` | the path of a file, or `stderr` | at `initialize` |
| the environment variable `MINT_LSP_TRACE` | the same | when the server starts |

The file is appended to, never emptied; with `stderr` each line starts with `mint lsp trace:`. A file that cannot be opened is said once on stderr and the server runs without a trace. Whether the trace is on is also in the editor's log: after `initialized` the server sends one `window/logMessage` of type Info, `mint lsp 0.1.0 started, pid 4711. initializationOptions: {...}. Trace: ...`, with the options exactly as the editor sent them (`none` when it sent none) and one of `off`, `written to <target> (<switch>)`, or `not started: cannot open the trace file <path> (<switch>): <reason>`. It answers "did my setting reach the server?" without the trace. Each line starts with the seconds since the trace began. What is written:

- `initialize`: the editor's name and version, whether it can register file watchers, and the options it sent.
- Every `didOpen`, `didChange`, `didSave` and `didClose`, with the number of documents of the project that are open, and whether the project was loaded by this `didOpen`.
- Every `workspace/didChangeWatchedFiles` (created, changed, deleted), and which loaded projects are checked again because of it.
- When the last document of a project closes: that the project stays loaded and keeps its compiled text; and when a project is let go because two others were closed after it.
- `check start` and `check end`: whether the project compiled, the number of errors and the first one, the number of `.mint` files.
- After every check, one `state` line: whether the last check compiled; **which files the server has compiled text for**, and from which check; what luau-lsp holds; and, for each open document, whether it shows luau-lsp's findings or the paused entry.
- What luau-lsp is given and what it lets go of (one line per generated module), its start, its findings per module, any filtered compiler translation-artefact diagnostic (`filtered translation-artefact diagnostic on <file>`), and an unexpected exit.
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

With `luauEngine: "internal"` in an `internal-luau` build the server needs no generated files or sourcemap on disk: the engine reads the generated modules from memory, so it does not write generated modules into the output folder or `<cache>/lsp/sourcemap.json`. Other writes (the trace file, `strict.luaurc` when `typeStrict = true`) stay the same.

With `buildOnSave` off, the server writes `<cache>/lsp/sourcemap.json` (by default `.mint/lsp/sourcemap.json`), the Rojo sourcemap for luau-lsp, and any generated `.luau` module that is missing from the output folder (it never overwrites a file that is there). It never writes `.mint` sources, and with `typeStrict = true` it also writes `<cache>/lsp/strict.luaurc`.

With the [trace](#trace) switched on it also appends to the trace file you named.

## Protocol details

For people writing a client configuration or debugging a session.

**Requests answered:** `initialize`, `shutdown`, `textDocument/hover`, `textDocument/definition`, `textDocument/documentHighlight`, `textDocument/references`, `textDocument/prepareRename`, `textDocument/rename`, `textDocument/documentSymbol`, `textDocument/completion` (always a `CompletionList`; an empty one when there is nothing to offer), `textDocument/signatureHelp` (a `SignatureHelp`, or `null`), `textDocument/inlayHint` (a list, possibly empty; `null` when `inlayHints` or `luauLsp` is `false`, in which case `inlayHintProvider` is not announced either). `references`, `prepareRename` and `rename` answer when the cursor is on a `className`, `struct`, `enum` or `interface` declaration name or a reference to one; with `luauEngine: "internal"` in an `internal-luau` build they also answer for a local variable, parameter, or member of a class/local table declared in the project (cursor on a use or on a class member declaration line; member references and rename span all loaded modules, and a class member declaration in another file is included through the Mint schema). Otherwise they return `null`, and an invalid new name returns `InvalidParams` (-32602). `documentHighlight` returns the ranges of that symbol in the current file only (kind 3 on the declaration, 2 on uses), or `null` when nothing is found; with the internal engine it also covers locals, parameters and project members. Completion and signature help in a function body are answered after the compiler and luau-lsp have been asked, so other messages are handled in between; every such request is answered exactly once, also when it is overtaken by a newer one (with Mint's items, or `null`), cancelled (`RequestCancelled`, -32800), or still waiting at `shutdown` (answered before the `shutdown` response). Any other request gets `MethodNotFound` (-32601). A request before `initialize` gets `ServerNotInitialized` (-32002); after `shutdown`, `InvalidRequest` (-32600).

**Notifications handled:** `initialized`, `exit`, `textDocument/didOpen`, `textDocument/didChange` (incremental or whole-document), `textDocument/didSave`, `textDocument/didClose`, `workspace/didChangeWatchedFiles`, `$/cancelRequest`. Others are ignored.

**Sent by the server:** `textDocument/publishDiagnostics` (with `version` for open documents), `window/showMessage`, `window/logMessage`, and, if the client supports dynamic registration, one `client/registerCapability` asking it to watch `**/*.mint`, `**/mint.config` and `**/plugin.config`; and `workspace/inlayHint/refresh` (a request without parameters, whose answer is ignored) if the client announces `workspace.inlayHint.refreshSupport`.

**Position encoding:** `utf-8`, `utf-16` or `utf-32`, the first of those the client lists in `general.positionEncodings`; `utf-16` if it lists none.

**Diagnostics:** `severity` 1 (error) or 2 (warning); `code`; `source`; `message` (the text, then `help:` with a fix when Mint is sure of one, or the list of possible causes when it is not); `relatedInformation` when the client supports it; `data` with `certainty` (`definite`, `probable`, `possible`), `applicability`, `causes`, and `fix` or `lint` when present. A luau-lsp diagnostic also has `data.generated` (whether it is in generated code) and `data.luau` (`file`, `line`, `column` in the generated module).

**Malformed input:** a message that is not valid JSON gets `ParseError` (-32700); valid JSON that is not a request, notification or response gets `InvalidRequest`. The server then continues with the next message. A message body larger than 64 MB is skipped.

**Internal errors:** if a request handler fails, that request gets `InternalError` (-32603) and the server keeps running. If a check fails inside the compiler, one `window/showMessage` says so, the diagnostics on screen stay, and the next edit is checked as usual. Both are bugs in Mint; please report them with the log.

## What has been tested, and how

- Scripted sessions against the real `mint lsp` process over pipes: `crates/mint-cli/tests/lsp_*.rs`. They run in `cargo test`, in `scripts/check-all.sh` and in CI.
- The luau-lsp parts are tested against a stand-in program (`crates/fake-luau-lsp`), because CI has no luau-lsp and its output changes between versions. What that proves is the proxy: mapping, restart, timeouts, degraded modes. It does not prove that a given luau-lsp version behaves like the stand-in.
- Completion and signature help inside function bodies: the copies and the place of the cursor are tested against the compiler (`crates/mint-core/tests/complete_probe.rs`), the sessions against the stand-in (`crates/mint-cli/tests/lsp_body.rs`), and one session against the real luau-lsp 1.70.1 (`crates/mint-cli/tests/lsp_body_real.rs`), which runs in the local gate (`scripts/check-all.sh`) and not in CI.
- Inlay hints: where a hint is placed is tested on compiled text (`crates/mint-cli/src/lsp/hints.rs`, 8 unit tests), the sessions against the stand-in (`crates/mint-cli/tests/lsp_hints.rs`, 7: placement in UTF-8 and UTF-16, generated lines, ranges, unsaved text, the refresh, the option, a luau-lsp that hangs or exits), and one session against the real luau-lsp 1.70.1 (`crates/mint-cli/tests/lsp_hints_real.rs`), which compares the whole list of hints of a 51-line file and runs in the local gate, not in CI. Eight deliberate faults were put into the placement and the handler one at a time; each made at least one test fail. Not tested: the 10-second limit for a hint request (the same code as for hover, which has that test), and anything in an editor.
- With the real luau-lsp (1.70.1) the server was run on `examples/arena` and on a generated 1,000-class project, on Linux: by hand, and by the measurement in `crates/mint-cli/tests/lsp_cost.rs`, which checks that a typed type error is shown and cleared. Neither runs in the gate or in CI.
