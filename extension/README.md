# Mint Language

Syntax highlighting, snippets, diagnostics, hover, go-to-definition, completion, signature help, inlay hints, references, rename, document highlights, formatting, quick fixes and an outline for Mint projects, through the Mint language server (`mint lsp`).

Install the Mint CLI, then open a project containing `mint.config` in VS Code. On the first `.mint` file it starts `mint lsp` (set `mint.executablePath` if `mint` is not on your PATH). The server builds its Rojo-compatible sourcemap and writes any generated module missing from `out/` itself, so no prior `mint build` and no Rojo program are needed for diagnostics, hover, completion or the outline; Rojo is still used by **Mint: Map Roblox Error** and by `rojo build` / Studio sync. Studio sync is the normal Rojo flow: run `mint build --watch` (or **Mint: Watch**) and `rojo serve`, then connect with Rojo's Studio plugin. Nothing in the extension changes the Rojo project or `out/`. Set `mint.useLanguageServer` to `false` to use only the old CLI-based diagnostics. Set `mint.luauEngine` to `internal` to use Mint's in-process Luau engine; the `mint` binary then needs the `internal-luau` Cargo feature, and no `luau-lsp` process is started. The command palette provides **Mint: Build**, **Mint: Watch**, **Mint: Check**, and **Mint: Map Roblox Error**. Saved files are checked by the language server; without it the CLI check runs on save unless `mint.checkOnSave` is disabled. Find References, Rename Symbol and document highlights use the language server: class, struct, enum and interface names always; locals, parameters and project members when the server runs the in-process Luau engine (`luauEngine: "internal"` in an `internal-luau` build).

Type `SignalName:Con` inside a method and choose the Connect completion to insert a callback and an empty private handler with schema-derived parameter types. It works anywhere in a class body — at the very bottom of the class, after an `on ...()` handler, in any member order, and in a file that has never been saved — because declarations are always read from the buffer you are editing, not from the last saved file. Semantic field colors come from the same live schema.

Mapping Roblox paths uses the Rojo sourcemap; ambiguous runtime paths must be pasted as a generated `.luau:line[:column]` location instead.

Input and Component plugin declarations use the project's enabled plugins. Compiler and Studio limitations are documented in the Mint repository's `docs/` directory.

## Formatting and quick fixes

**Format Document** (`Shift+Alt+F`, or format on save when `editor.formatOnSave` is set) asks the language server to format the open `.mint` file: 4-space block indentation, trailing spaces removed, one final newline, the line ending kept. It changes whitespace only; lines inside brackets or long strings keep their text. Formatting works on unsaved text and does not need `luau-lsp`.

**Quick Fix** (the light bulb, or `Ctrl+.`) offers one fix: prefix an unused local or import with `_`, from a `Luau.LocalUnused` / `Luau.ImportUnused` diagnostic. Mint's own diagnostics keep their fix as `help:` text in the message. Both features call the language server, so they need `mint.useLanguageServer` on and a `mint` binary that supports `textDocument/formatting` and `textDocument/codeAction`.

The language server also announces semantic tokens (class, enum, interface and struct names, package aliases, and the file's members). This extension keeps drawing its own field colours (`mintProperty`, see below) so fields stay coloured when the language server is off; the server's tokens are there for editors that ask the server directly. VS Code uses only one semantic-token provider per document (the best-matching one), so this extension cannot register the server's provider next to its own `mintProperty` provider.

## Remote-name completion, and the output channel

Typing `Shop.` in a Mint file offers the remotes of `Shop`, whichever file you
are in — `Shop.mint` does not need to be open, and the list is not the current
file's remotes. Only `@remote` members are offered, because a facade exports
nothing else: `Shop.new` and `Shop.Prices` are analyzer errors, so suggesting
them would be suggesting a compile failure. The direction is filtered too — a
client file is offered the client-to-server remotes, a server file the
server-to-client ones, since those are the stubs it can actually invoke.

If the list is wrong or empty, open the **Mint** output channel (View →
Output, then pick `Mint` in the dropdown) and trigger the completion again. Each
trigger appends two lines:

```
[completion] "Shop" after "." in Hud.mint (client, class Hud); files indexed 42; resolved Shop (server) via index; known: Hud, Item, Player, Purchase, Shop
[completion] Shop: 3 callable remote(s) Buy, GetPrice, Greet
```

The four ways this can fail each look different there, which is why the line
exists:

| What you see | What it means |
| --- | --- |
| `"Shpo" after "."` | the identifier parsed is not the class you meant — a typo, or a `.` inside a comment or string |
| `files indexed 0` | no `mint.config` above this file, or the CLI could not run: check `mint.executablePath` and **Mint: Check** |
| `resolved no class (none)` plus `known: …` | the name is not a class in this project; `known` lists the ones that are |
| `resolved Shop (server) via index` then `nothing offered — no callable remote survived…` | the class was found but every remote points the other way; report it, with both lines |
| `resolved Shop (server) via index` then `nothing offered — it is this file's own class…` | you are in `Shop.mint`; member completion there is the ordinary schema path, not a facade |

`via current` means the name matched the file's own class, where ordinary member
completion applies instead. `via underscore` means `_Shop` was resolved as
`Shop`, the usual local binding for a facade.

**Checking it from a clean state:** run `npm run compile` in `extension/`,
reload the extension host (**Developer: Reload Window**), open
`examples/shop/src/client/Hud.mint`, and type `Shop.` inside the class body.
Expect `Buy`, `GetPrice` and `Greet` — not `Announce`, `AnnounceExcept` or
`ShowMessage`, which are Hud's. The Node suite covers the same flow against
Windows path spellings and an unopened opposite-side file
(`npm test`, the `BUG K:` tests).

## Luau grammar dependency

Mint's grammar embeds Luau syntax through `"include": "source.luau"`, a grammar this extension does not ship. It is provided by the Luau extension (`JohnnyMorganz.luau-lsp`).

**How it is declared: recommended, not required.** `package.json` lists it under `extensionRecommendations` and deliberately does **not** use `extensionDependencies` or `extensionPack`. A hard dependency would make VS Code refuse to activate Mint — no diagnostics, no completion, no commands — whenever the Luau extension is missing or disabled, and it would force an install on users who only want the compiler integration.

**The Luau extension never attaches to `.mint` files.** Its `documentSelector` is `{language: luau}` / `{language: lua}` only (verified against `luau-lsp` 1.70.1's `editors/code/src/extension.ts`), and it contributes no `files.associations` for `.mint`. Since this extension registers `.mint` as language id `mint`, the Luau server, its diagnostics and its semantic tokens cannot reach Mint documents; it keeps checking your generated `out/**/*.luau` exactly as before. Nothing here changes if you keep it installed and enabled — you never need to disable it.

**What actually used to go wrong.** `source.luau` is embedded as a dependency grammar, so its TextMate rules apply *inside* `.mint` files. On its own it opens a `type_annotation` region at a bare `:` and closes it only at `)`, `=`, `;`, end-of-line, `return` or `end`. A Mint declaration such as `signal Damaged(amount: number)` or `func Go(a: number)` left that region open, so the declarations after it tokenized as `variable.other.readwrite.luau` — a scope no theme colours as a keyword, which is why field colours appeared to "stop after a signal" and why disabling the Luau extension "fixed" it. The fix is in Mint's grammar, not in a setting: every member declaration is claimed as a whole-line region whose zero-width `begin` closes the pending annotation at the newline, keeping the keyword, modifiers and types scoped. No user configuration is required, and none of it depends on whether the Luau extension is installed.

**If you are missing the grammar,** highlighting degrades rather than failing: VS Code silently ignores the unresolvable include and Mint's own rules plus the bundled `#luau-minimal` fallback still cover comments, strings, annotations, Mint keywords, numbers and the core Luau types. Diagnostics, completion, definitions and field colours are unaffected either way.

**Field colours.** Semantic tokens use the contributed type `mintProperty` (see `semanticTokenScopes` in `package.json`), which maps to `variable.other.property.mint` first and to the generic property scopes only as a fallback, so a co-installed grammar or theme cannot claim it. `[mint]` defaults keep semantic highlighting enabled.

## Reporting a colouring problem

When a token is the wrong colour, VS Code can show you exactly which scopes produced it:

1. Open the `.mint` file and put the cursor on the token.
2. Run **Developer: Inspect Editor Tokens and Scopes** from the Command Palette (`Ctrl+Shift+P`). On older builds it is **Developer: Inspect TM Scopes**; the same information is under **Developer: Toggle Developer Tools** → Console if the palette entry is missing.
3. Hover the token — the panel follows the cursor. It shows the embedded language, the TextMate **scope stack** (outermost first), and the **semantic token type/modifiers** when one applies on top.

Send a copy of that panel for one example token, plus:

- the exact line of Mint source (copy the text, not a screenshot), and its position in the file — is it the first declaration, or is something typed above it?
- whether `JohnnyMorganz.luau-lsp` is installed and enabled, and its version;
- your colour theme;
- the extension version (**Extensions** → Mint Language) and VS Code version (**Help → About**, or **Code → About Visual Studio Code** on macOS).

A complete report looks like this:

```
Line: signal Damaged(amount: number)      (line 3, first declaration after className)
Theme: Default Dark Modern
luau-lsp: 1.70.1, installed and enabled
VS Code: 1.144.1 (WSL)
Mint Language: 0.1.0
Developer: Inspect Editor Tokens and Scopes:
  language: mint
  standard token type: Other
  foreground: #C586C0
  scopes:
    source.mint
    meta.declaration.mint
    keyword.control.mint
```

The scope stack is the part that decides the outcome. `keyword.control.mint`, `meta.declaration.mint`, `storage.modifier.mint` and `variable.other.property.mint` are Mint's; a `*.luau` scope on a declaration line means the embedded grammar claimed it, which is a Mint bug worth reporting.
