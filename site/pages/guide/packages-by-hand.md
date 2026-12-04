# Use a package not managed by a manager

Not every project on Earth uses Wally. A package you vendor yourself — a single `.luau` or a small tree you copied in — works the same way as a managed one, with one difference: the mapping entry is yours to write (`mint packages sync` will not invent it, because it has no manager to read).

The worked example of this is the `Greeter` package in `examples/packages/`: one hand-made module under `lib/`, used by classes on both sides. This guide rebuilds it from nothing.

::: warning
**`wally install` deletes and recreates `Packages/`, `ServerPackages/` and `DevPackages/`.** Anything inside them, including files put there by hand, is removed immediately and cannot be recovered. Put hand-made packages in your own folder (`ManualPackages/`, `lib/`, anywhere Wally does not own). Mint warns via `MINT1608` and scans those three folders on disk by top-level entry name and type in `mint packages sync`, `mint packages`, and `mint doctor` (even before a file is added to `mint-packages.json`), but Mint cannot stop the user from running `wally install` themselves.
:::

## 1. Write or vendor the module

Create the folder you want to own. `ManualPackages/` is what the docs and the Mint tooling mean by "a folder Wally does not own"; the example uses `lib/` and it works the same:

```text
ManualPackages/Greeter.luau
```

```luau hand
--!strict
local Greeter = {}

function Greeter.hello(name: string): string
	return "Hello, " .. name .. "!"
end

return Greeter
```

A plain `.luau` file is fine; a `.lua` one works too. The module is a ModuleScript from Roblox's point of view: whatever `require` Mint emits for it must find it exactly there, so keep the folder stable and out of anything a package manager rewrites (the box above).

## 2. Map the folder in `default.project.json`

Under the parent whose side matches where the package lives — here `ReplicatedStorage`, like the example:

```json
"ReplicatedStorage": {
  "SharedContent": { "$path": "out/shared" },
  "Lib": { "$path": "lib" }
}
```

If it is missing, `mint packages sync` offers to write the mapping for the configured project (at a terminal), and `mint check` reports MINT0602 with the same gap. The snippet it prints is for the `ManualPackages` folder; substitute your own path if you keep a differently-named folder (the example's `Lib` is the same idea).

## 3. Declare it in `mint-packages.json`

`mint packages sync` only knows about managers; a manual entry you write yourself. The format is the strict mapping file, with `source = "manual"` and no `from`:

```json
{
  "Greeter": {
    "$path": "lib/Greeter.luau",
    "source": "manual"
  }
}
```

Rules that apply to hand-written entries exactly as to synced ones: the alias is a valid identifier, the `$path` exists relative to the project root, keys are `$path`, `source`, `realm`, `dev`, `from` (manual entries have no `from`), and an unknown key is a located error ([MINT1601](../reference/errors#MINT1601)/[MINT1602](../reference/errors#MINT1602)). If you place any file or folder inside `Packages/`, `ServerPackages/`, or `DevPackages/` in a project that has `wally.toml`, `mint packages sync` flags it during the Step 4 top-level folder scan (labelling it `declared as a manual package in mint-packages.json` when it also has a `MINT1608` manual entry) and asks before running `wally install` at a terminal or skips install non-interactively — move the file to `ManualPackages/` instead.

## 4. Use it in a class

```mint no-check reason="the snippet project has no mint-packages.json; the declaration only resolves in a project that has one (see examples/packages)"
--!strict
className GreeterUser
package Greeter
```

see the [concept page](../concepts/packages#declaring-a-package) for the declaration forms and the compiled output; the example project's `src/common/GreetUser.mint` uses block form with a hand-made and a managed package together.

## 5. Check

```sh
mint check
```

and that is it. A missing path is MINT1602; an unknown alias in a `package` header is MINT1605 with a list of names in the file; a server-realm manual entry used from client or shared code is MINT1606.

## When a manager is involved after all

If a later step adds Wally to this project (`mint init --packages wally` is only for fresh projects): run `wally init` yourself, add your dependencies to `wally.toml`, then `mint packages sync`. The sync adds the manager's entries next to your manual one and keeps everything you wrote: a manual entry is never touched, and an alias a manager wants that the file already maps is a reported conflict — nothing is overwritten.

::: warning
**After `mint packages sync --no-install`, `mint-packages.json` is written before Wally creates the link files on disk.** During that `--no-install` run, Step 7 prints a non-fatal `note:` listing the missing `<alias>.lua` (or `.luau`) link files and reminding you to run `wally install`. Until those link files exist, `mint build` (when a class declares the package), `mint check`, `mint lsp`, and `mint packages` report `MINT1602`. Running a plain `mint packages sync` afterwards (or running `wally install` yourself, with the deletion rules in the box at the top) installs the link files cleanly without failing on `MINT1602`. If there is no `wally.toml` in the project, `mint packages sync` skips the scan, install, and link-file check and states that there is no `wally.toml` so nothing was installed.
:::

See also: [use packages with Wally](./packages-with-wally), the [packages concept page](../concepts/packages), and the [packages reference](../reference/packages).
