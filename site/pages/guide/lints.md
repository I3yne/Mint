# Strictness and lints

Mint has two kinds of findings. **Errors** are rules of the language and cannot be switched off. **Lints** are checks whose level your project chooses. This page is about choosing.

## Start strict or start relaxed

Three independent switches decide how much is checked:

| Switch | In `mint.config` | What it changes |
|---|---|---|
| Lint preset | `lints = relaxed`, `default` or `strict` | the level of every lint |
| Type checking | `typeStrict = true` | luau-lsp checks every file in strict mode, also files without `--!strict` |
| Sides | `defaultSide = none` | every class must say `@server`, `@client` or `@shared` |

A project of `mint init` starts with `typeStrict = true`; the default of the key, for a project set up by hand, is `false`. A reasonable path: start a prototype with what `mint init` gives you; if the project has `typeStrict = false`, switch it on when the first type mistake costs you an evening; use `lints = strict` and `mint check --deny-warnings` when you set up CI (`mint build --deny-warnings` where luau-lsp and Rojo are not installed; it sees Mint's warnings only).

`typeStrict` changes what is reported and no generated code. The one file it makes a build write is `out/.luaurc`, the strict setting for tools that read `out/` directly, and only when that file is missing. It has not been tried on a full game.

## Levels

| Level | Effect |
|---|---|
| `allow` | not reported |
| `warn` | reported; the build succeeds |
| `deny` | an error; the build fails and writes nothing |
| `forbid` | `deny`, and nothing more specific may lower it |

## Setting levels

```text
lints = strict                -- a preset
lint.network = deny           -- a whole category
lint.yield-in-init = allow    -- one lint, by name or by code
```

A more specific line wins: preset, then category, then lint. `mint lints` prints every lint with its level in this project and the line that decided it.

The presets follow how sure Mint is. `strict` makes an error out of lints Mint is certain about; a lint that may be a false alarm is never made an error by a preset. `relaxed` switches the possibly-false ones off.

## Allowing one place

```mint check id=allow
--!strict
className Loader
service ReplicatedStorage

var Model: Instance = nil :: any

-- mint:allow(yield-in-init, "the model must exist before the object does")
func _init()
    Model = ReplicatedStorage:WaitForChild("Model")
end
```

The reason in quotes is required. A comment at the end of a line covers that line; on its own line it covers the next line, and the whole function when that line starts one.

## Runtime lints

Some lints cannot be decided by the compiler; the runtime detects them while the game runs, in a debug build. For those the levels mean:

| Level | In a debug build |
|---|---|
| `allow` | nothing is printed |
| `warn` | one line in the Output: `[MINT21xx] message` |
| `deny` | the same text is raised as an error where Mint detected it |

A release build does not read the levels. An inline `mint:allow` cannot name a runtime lint, because there is no source line for it to cover.

The [lint reference](../reference/lints) lists every lint with its category, default and certainty.

## Watch for

- **A lint that is `allow` is not a problem that is gone.** Prefer the inline form with a reason over switching a lint off for the project.
- **Warnings of luau-lsp are not Mint lints.** They are named `Luau.*` and are controlled by luau-lsp's own means and by `--!strict` / `--!nonstrict` on line 1.
- **`--deny-warnings` means two things.** On `mint build` it fails for a Mint warning. On `mint check` it also fails for a warning of luau-lsp in your code. The known type errors of the vendored signal library are neither: `mint check` names them in one `note:` line and does not count them, so both commands pass on a new project.

## Verified

Levels, presets and inline comments are covered by the tests of the gate. Of the runtime lints, two have been seen in Roblox Studio (`use-after-destroy` at `warn`, `double-destroy-pooled` at `deny`); the others have only run in Lune. See the [verification status](../project/verification#lints).
