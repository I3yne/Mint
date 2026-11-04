# Mint Language

Syntax highlighting, snippets, compiler diagnostics and schema-driven navigation for Mint projects.

Install the Mint CLI and Rojo, then open a project containing `mint.config` in VS Code. Set `mint.executablePath` or `mint.rojoPath` if either executable is not on your PATH. The command palette provides **Mint: Build**, **Mint: Watch**, **Mint: Check**, and **Mint: Map Roblox Error**. Check runs automatically when a `.mint` file is saved unless `mint.checkOnSave` is disabled.

Type `SignalName:Con` inside a method and choose the Connect completion to insert a callback and an empty private handler with schema-derived parameter types. Semantic field colors and class definitions come from `mint schema` on the last saved file; save after changing declarations. Mapping Roblox paths uses the Rojo sourcemap; ambiguous runtime paths must be pasted as a generated `.luau:line[:column]` location instead.

Input and Component plugin declarations use the project's enabled plugins. Compiler and Studio limitations are documented in the Mint repository's `docs/` directory.
