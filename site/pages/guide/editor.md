# Editor setup

Mint has a language server, `mint lsp`, that works with any editor that speaks the Language Server Protocol. Zed has an extension that sets it up.

## What you get

| Feature | Comes from |
|---|---|
| Mint's errors and lints while you type | Mint |
| Type errors, on your `.mint` lines | luau-lsp, through Mint |
| Hover, inside function bodies and on annotations, `service` names, and `on` events | Mint + luau-lsp |
| Go to definition: classes, members, `delegates`, `super`, `override`, `on` targets, and file-local `type`/`const`/`local` | Mint |
| Go to definition: locals and parameters | luau-lsp, through Mint |
| Outline of the file (`var`, `const`, `local`, `type`, `func`, `signal`, `on`, `requires`, `struct`, `enum`, `interface`) | Mint |
| Completion of annotations and their arguments, keywords, types (`var a: `, parameter/return types, `struct` fields, `interface` methods, `type Name = `, `local b: `, `{ x: }`), and names after `extends`, `use`, `requires`, `delegates`, `on`, `match`/`case`, `is`, and `replicate(` | Mint |
| Completion in function bodies and declaration initializers (`var`, `const`, `local`, `has`, `func` defaults, `struct` defaults): members, locals, globals, `Instance.new("...")` | luau-lsp, through Mint |
| Signature help in function bodies and declaration initializers | luau-lsp, through Mint |
| Inlay hints: `var` and `has` types (including arrays and dictionaries), `<Class>.new(...)` arguments, `on` parameters, and void `func` `: ()` on declarations; locals, calls and lambdas in bodies | Mint + luau-lsp |
| Rename, references, formatting, code actions | not implemented |

The [language server reference](../reference/lsp) has the details and the options.

## What it needs

- `mint` on your `PATH`.
- For everything that comes from luau-lsp: `luau-lsp` (on `PATH`, or named in `analyzer` in `mint.config`), `rojo` on `PATH`, and `mint build` run once in the project.

Without luau-lsp, Mint's own diagnostics, the outline and go-to-definition across files still work, and the server says once what is missing.

## Zed

The extension is not in Zed's extension registry. It is installed from a clone of the repository, and Zed compiles it, so you also need Rust installed with rustup.

```sh
cd Mint
cargo install --path crates/mint-cli --locked
```

Then, in Zed, run `zed: install dev extension` from the command palette and choose the `zed` directory of the clone.

Zed fetches the grammar from GitHub at the commit `zed/extension.toml` names; the repository is public, so the fetch works without a login.

If the install fails, the reason is in Zed's log: `zed: open log`.

Settings are optional. The server's id is `mint-lsp`:

```json
{
  "lsp": {
    "mint-lsp": {
      "binary": { "path": "/home/me/.cargo/bin/mint", "arguments": ["lsp"] },
      "initialization_options": { "buildOnSave": false, "inlayHints": true }
    }
  }
}
```

Inlay hints are off in Zed by default; switch on Zed's own `inlay_hints` setting to see them. The extension also brings snippets: type `class`, `system`, `remote`, `bind` and so on in a `.mint` file.

## Any other LSP client

Every client needs the same four facts:

| Setting | Value |
|---|---|
| Command | `mint lsp` |
| Transport | stdio |
| Files | `*.mint`, language id `mint` |
| Workspace root | the directory that holds `mint.config` |

```json
{
  "command": ["mint", "lsp"],
  "filetypes": ["mint"],
  "rootPatterns": ["mint.config"]
}
```

The names of these keys differ from client to client. Syntax highlighting is not part of the protocol; without an extension for your editor, `.mint` files are plain text with diagnostics. The repository has a Tree-sitter grammar in `tree-sitter-mint/` for editors that can use one.

## VS Code

The repository has an older VS Code extension in `extension/`. It is kept as it is and is not developed further. It has highlighting, snippets, compiler diagnostics, completion from the project's schema and a command that maps a Roblox error to a `.mint` line. It does not use `mint lsp`. It was tried by the owner on VS Code 1.144.1 on Windows and WSL.

## Watch for

- **"Type checking is paused."** While any file of the project has a Mint error, nothing new is generated, so luau-lsp cannot check files that changed. Those files show one information line instead of type errors. Fix the Mint errors.
- **"Failed to load sourcemap.json for workspace '...' ... Studio Plugin".** If Zed's separate Luau extension is installed and you open a `.luau` file (such as `out/*.luau`), Zed starts a standalone `luau-lsp` looking for a root `sourcemap.json` (`mint lsp` keeps its own sourcemap at `.mint/lsp/sourcemap.json`). In `.zed/settings.json`, set `"languages": { "Luau": { "language_servers": ["!luau-lsp", "..."] } }`, or point `lsp.luau-lsp.settings.luau-lsp.sourcemap.sourcemapFile` at `".mint/lsp/sourcemap.json"`.
- **Expression completion via luau-lsp (in function bodies and declaration initializers) needs a project that compiles** apart from the line you are typing; Mint's own project and receiver names stay available either way.
- **Hover shows types, not documentation,** for the Roblox API.
- **Unclosed delimiters stop scanning inside a file.** Independent declaration and body mistakes in a file are reported together, whereas an unclosed `{`, `(`, or string stops scanning of the rest of that file until closed.
- **Declaration spaces open completion where Mint expects a name, type, or initializer.** Typing `: ` on a `var`, parameter, return type, or `local`, `= ` / `:= ` on a declaration initializer, or a space after `extends`, `use`, `implements`, `requires`, or `on`, triggers completion automatically; at the start of a blank line, use `ctrl-space` or start typing a keyword.

## Verified

The server is tested without an editor by the gate: tests speak the protocol to the real `mint lsp`, some of them with the real luau-lsp behind it. In Zed, the project's owner went through the features by hand on Linux: highlighting, outline, diagnostics, type errors, hover, go-to-definition, the missing-tool messages, snippets, completion, signature help and inlay hints, on Zed 1.29.3 and 1.30.2. **Not verified:** Zed on macOS or Windows, other Zed versions, any other LSP client, and the memory and start-up time of the server. See the [verification status](../project/verification#editor).
