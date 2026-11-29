# License

Mint is published under the **MIT License**. The full text is the file `LICENSE` in the repository.

In short, and without replacing that text: you may use, copy, change and distribute Mint, also commercially, as long as the copyright notice and the license text stay with it. It comes without warranty of any kind.

## The code Mint writes into your game

A build copies Mint's runtime modules into `out/shared/Mint/`. They are part of Mint and under the same MIT License. Two libraries by other authors are copied with them, unmodified, each with its license file next to it:

| Library | Version | License | Used for |
|---|---|---|---|
| [Trove](https://github.com/Sleitnick/RbxTrove) | 1.8.0 | MIT, © 2025 Stephen Leitnick | the `maid` clean-up container |
| [SignalPlus](https://github.com/alindholt/SignalPlus) | 3.7.2 | MIT, © 2025 Alexander Lindholt | signals |

If you ship a game built with Mint, those license files ship in the place file with the modules. Keep them.

SignalPlus is written even for a project with a single class. Trove is written when a class needs a `maid`. [Your first project](../start/first-project) shows both file lists, as the gate measured them.

## The Roblox type definitions

`mint init` copies `globalTypes.d.luau` into a new project, for luau-lsp. It comes from [luau-lsp](https://github.com/JohnnyMorganz/luau-lsp) 1.70.1 (MIT, © Johnny Morganz).

## The editor grammar

The Tree-sitter grammar for Mint derives its Lua and Luau rules from two MIT-licensed grammars, [tree-sitter-luau](https://github.com/tree-sitter-grammars/tree-sitter-luau) and [tree-sitter-lua](https://github.com/MunifTanjim/tree-sitter-lua). Both notices are kept in `tree-sitter-mint/LICENSE`.

## Tools Mint works with

Rojo and Lune (both MPL-2.0) and luau-lsp (MIT) are separate programs that you install yourself. None of their code is in Mint.

## This site

The site is built with [VitePress](https://vitepress.dev) (MIT). It loads no external fonts or scripts and has no analytics.

The complete list, with the test fixtures and the build tools, is the file `THIRD_PARTY_NOTICES.md` in the repository.

Mint is not affiliated with Roblox Corporation. Roblox and Roblox Studio are trademarks of Roblox Corporation.
