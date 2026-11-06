# Mint Language

Syntax highlighting, snippets, compiler diagnostics and schema-driven navigation for Mint projects.

Install the Mint CLI and Rojo, then open a project containing `mint.config` in VS Code. Set `mint.executablePath` or `mint.rojoPath` if either executable is not on your PATH. The command palette provides **Mint: Build**, **Mint: Watch**, **Mint: Check**, and **Mint: Map Roblox Error**. Check runs automatically when a `.mint` file is saved unless `mint.checkOnSave` is disabled.

Type `SignalName:Con` inside a method and choose the Connect completion to insert a callback and an empty private handler with schema-derived parameter types. It works anywhere in a class body — at the very bottom of the class, after an `on ...()` handler, in any member order, and in a file that has never been saved — because declarations are always read from the buffer you are editing, not from the last saved file. Semantic field colors come from the same live schema.

Mapping Roblox paths uses the Rojo sourcemap; ambiguous runtime paths must be pasted as a generated `.luau:line[:column]` location instead.

Input and Component plugin declarations use the project's enabled plugins. Compiler and Studio limitations are documented in the Mint repository's `docs/` directory.

## Luau grammar dependency

Mint's grammar embeds Luau syntax through `"include": "source.luau"`, which is **not** a grammar this extension ships. It is provided by the Luau language support extension, so:

- **How it is declared: recommended, not required.** `package.json` lists it under `extensionRecommendations` (`JohnnyMorganz.luau-lsp`) and deliberately does **not** put it in `extensionDependencies` or `extensionPack`. A hard dependency would make VS Code refuse to activate Mint — no diagnostics, no completion, no commands — whenever the Luau extension is missing or disabled, and it would force an install on users who only want the compiler integration.
- **What happens when it is missing.** VS Code cannot resolve the include and silently ignores it; there is no error, no notification and no broken activation. Highlighting degrades rather than failing: the extension's own grammar still colours comments, strings, annotations, Mint keywords (`className`, `var`, `func`, `signal`, `on`, `reactive`, `private`, …), numbers and the core Luau types from the bundled `#luau-minimal` fallback. What you lose is the full Luau grammar's depth — long-string edge cases, more precise keyword/constant scopes, and its broader set of Luau declarations. Field colors, go-to-definition, diagnostics and completion are unaffected either way, because they are driven by `mint schema`, not by TextMate scopes.
- **If you want the full Luau experience,** install `JohnnyMorganz.luau-lsp` (it contributes `source.luau` and is also the analyzer `mint check` drives). VS Code offers it as a recommendation when this extension is installed.

## Editor internals worth knowing

`mint schema` is the only compiler interface these features use, and it has two editor-facing flags:

- `--stdin` reads the source from standard input instead of the file, so unsaved buffers are analyzed. The path argument is still required: it selects the project, `mint.config` side and plugins.
- `--tolerant` never fails. If the strict parser rejects the buffer — which it will, because the line you are completing is usually half-written — the members it can index are still returned, so one incomplete line cannot hide the declarations around it. The same flag keeps the editor working when the project itself is misconfigured: a `mint.config` that does not parse falls back to shared-side indexing instead of disabling every schema-driven feature in the project.

These flags exist for editors. Use plain `mint schema <file>` when you want the compiler's verdict; `mint check` remains the authoritative diagnostic path.
