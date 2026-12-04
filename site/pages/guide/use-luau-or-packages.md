# Use a Luau file or a package

There are exactly four ways to get Luau that Mint does not compile into your project. They are listed from most to least supported, and every one of them is narrower than you probably want. The short version:

| Route | Checked by `mint check` | Checked by `mint build` | Typed | Supported |
|---|---|---|---|---|
| A. a plugin `provides` module | yes (it is in the output tree) | no (copied verbatim) | no | yes |
| B. a top-level `local x = require(...)` in a `.mint` file | yes (path via the Rojo sourcemap) | **no** | no | unofficial passthrough |
| C. a plain `.luau` under `src/` | yes (same) | **no** | no | unofficial passthrough |
| D. a package-manager tree mapped into `default.project.json` | yes (path via the sourcemap) | **no** | no | unsupported, unverified with Wally |

"Checked by `mint build`" is **no** for all four: the compiler never runs the analyzer during a build. If you rely on `mint check` in CI, all four routes get their paths verified; if you don't, none do.

## Route A: ship it as a plugin (the supported route)

A plugin's `provides` key is the only way to give a name to Mint's name resolution — the module is then visible by its bare name in every class body, with the side rules (`MINT0901`–`MINT0903`) enforced at the use site. If your Luau file is meant to be part of your project permanently, this is the route. See [Write your own plugin](./write-a-plugin).

## Route B: a top-level `local` in a `.mint` file

Top-level `local` statements, types and functions in a `.mint` file are ordinary Luau and are copied to the output module unchanged (after the class declaration lines):

```mint check id=routebproject
--!strict
className Hello
local Helper = require(script.Parent.util.Helper)
func Get(): number
	return Helper.answer()
end
```

- The name `Helper` means nothing to Mint; it is just Luau in the output file.
- Mint never evaluates the require. `mint build` succeeds whatever the path says.
- `mint check` does verify the instance path against your Rojo project (a `require` naming a module that does not exist fails with `Luau.TypeError: Unknown require: game/...` and exit 1). It also warns about unused locals, and it resolves everything else in the file as usual.
- Put the `local` **after** the class declaration lines; before them, the parser reports `code outside func` at the class header.
- The require must be instance-relative (`script.Parent...`) or through the Rojo tree — the file on disk is not visible to Roblox by any other path.

## Route C: a plain `.luau` file under `src/`

A `.luau` file anywhere under `src/` is copied to the output, mirroring its path relative to `src/` **including the first component**:

```text
src/util/Helper.luau            ->  out/shared/util/Helper.luau
src/shared/util/Helper.luau     ->  out/shared/shared/util/Helper.luau
src/server/util/Helper.luau     ->  out/shared/server/util/Helper.luau   (side comes from defaultSide, not the folder)
```

and a class that wants it uses Route B to require it. The folder layout is mirrored, never interpreted; the side of a generated class is decided only by `@server`/`@client` and `defaultSide`. The file is plain Luau: Mint does not look inside it, and the analyzer treats it as an ordinary ModuleScript.

## Route D: a package-manager tree (Wally-style) — unsupported and unverified

Mint has no general dependency manager and no `mint plugin add`; there is still no `packages` key in `mint.config`. For packages managed by Wally (or kept by hand), use [packages with Wally](./packages-with-wally) or [a package not managed by a manager](./packages-by-hand) — both cover the `package` header and `mint-packages.json`; this page covers the routes for when you are not using them. What you *can* do, at your own risk, is what a plain-Luau Roblox project does:

1. install your packages with the package manager of your choice, producing a folder like `Packages/`;
2. map that folder into `default.project.json`, e.g. under `ReplicatedStorage`:
   ```json
   "ReplicatedStorage": { "MintShared": { "$path": "out/shared" }, "Packages": { "$path": "Packages" } }
   ```
3. require packages with an instance-relative path from a Route B `local`.

The layout below is what **Wally** produces, from its installer source (`UpliftGames/wally`, `src/installation.rs`, read 2026-12-01 — not from memory, and Wally was never run in this sandbox; its registry is unreachable from here, as is crates.io): shared dependencies go to `Packages/`, server ones to `ServerPackages/`, dev ones to `DevPackages/`; each realm has `_Index/<scope>_<name>@<version>/<name>/` with the package contents, plus root-level proxies `Packages/<Alias>.lua` (a `.lua`, not `.luau`) of the form:

```text
return require(script.Parent._Index["scope_name@1.2.3"]["name"])
```

With a tree assembled exactly like that, a top-level `local` in a `.mint` file resolves it, verified end to end in a scratch project:

```mint no-check reason="requires a hand-assembled Packages tree; builds fine, verified by `mint check`, not by this snippet runner"
--!strict
className Hello
local Acme = require(script.Parent.Parent.Packages.acme)
func Get(): number

	return Acme.answer()
end
```

- `mint build`: succeeds whether or not the packages exist.
- `mint check`: **passes** with the correct tree; fails with `Luau.TypeError: Unknown require: game/ReplicatedStorage/Packages/typo_alias` (exit 1) with a wrong alias — verified both ways.
- None of this is a supported Mint feature: nothing validates the layout, the proxies are hand-maintained by the package manager, `mint.config` does not know the folder exists, and no one has run this against a real Wally installation or a real Roblox session. Treat it as "the same as plain Luau, one level deeper". If you need dependable packages in a Mint project, the honest options today are vendoring the Luau source (Route C) or Route A.

## What about requiring from inside a `provides` file?

A provides file can require any of the eleven runtime modules with a `__MINT_REQUIRE_<Name>__` marker (see the [plugin example](../examples/plugin#the-runtime-module)). Requiring *another plugin's* provided module has no marker; the side-by-side placement in `out/<side>/Mint/` makes a relative `require(script.Parent.Other)` work at runtime, but it is not checked by anything and has not been run in a game — treat it as unverified.
