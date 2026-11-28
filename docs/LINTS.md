# Mint lints

Generated from `data/lints.json`. Do not edit by hand; run `MINT_BLESS=1 cargo test -p mint-cli lints_document`.

A lint is a check whose level the project chooses. Everything else Mint reports is a hard error and cannot be switched off. Mint does not type-check Luau itself: `mint check` runs luau-lsp on the generated code and reports its findings as `Luau.*` diagnostics, which are not lints.

## Levels

| Level | Effect |
|---|---|
| `allow` | Not reported. |
| `warn` | Reported. The build succeeds. |
| `deny` | Reported as an error. The build fails and writes nothing. |
| `forbid` | `deny`, and no more specific setting or inline comment may lower it. |

## Setting levels

In `mint.config`:

```
lints = strict                     -- preset: relaxed | default | strict
lint.network = deny                -- a whole category
lint.yield-in-init = allow         -- one lint, by name or by code (lint.MINT0420)
```

In a source file, for one line or one function, with a reason:

```
var hp: number -- mint:allow(uninitialized-field, "assigned by the pool before use")

-- mint:allow(yield-in-init, "the asset must be loaded before the object exists")
func _init()
    self.model = Assets:WaitForChild("Enemy")
end
```

A comment at the end of a line covers that line. A comment on its own line covers the next line of code, and the whole function when that line starts one.

A more specific setting wins: preset, then category, then lint, then the inline comment. `forbid` cannot be lowered: a `lint.<name>` line below a forbidden category and an inline `mint:allow` for a forbidden lint are errors (`MINT0007`). An unknown lint, category, level or preset is an error with a suggestion (`MINT0005`). An inline directive without a quoted reason is an error (`MINT0006`).

Presets follow how sure Mint is (see `docs/ERRORS.md`):

| Preset | Effect |
|---|---|
| `relaxed` | Lints that may be false alarms (certainty `possible`) are `allow`. |
| `default` | Each lint has the default below. |
| `strict` | Lints Mint is sure about (certainty `definite`) are `deny`. A lint that may be a false alarm is never made an error by a preset. |

`mint lints` prints this list with the level each lint has in the current project and the setting that decided it.

## Lints

| Code | Name | Category | Stage | Default | relaxed | strict | Certainty |
|---|---|---|---|---|---|---|---|
| `MINT0331` | `narrowing-skipped` | type | compile | warn | warn | deny | definite |
| `MINT0410` | `uninitialized-field` | type | compile | warn | allow | warn | possible |
| `MINT0420` | `yield-in-init` | lifecycle | compile | warn | warn | warn | probable |
| `MINT0603` | `lazy-registry-on-lune` | compat | compile | warn | allow | warn | possible |
| `MINT0711` | `yield-in-frame-handler` | performance | compile | warn | warn | warn | probable |
| `MINT1101` | `remote-default-limit` | network | compile | warn | warn | deny | definite |
| `MINT1214` | `possible-external-replicated-write` | network | compile | warn | allow | warn | possible |
| `MINT1215` | `class-snapshot-chunk-ignored` | network | compile | warn | warn | deny | definite |
| `MINT1216` | `replicated-read-before-ready` | type | compile | warn | allow | warn | possible |

## Why each lint exists

- `narrowing-skipped` (`MINT0331`): An `is` test did not narrow the variable because the branch assigns to it, so later uses in the branch keep the wider type.
- `uninitialized-field` (`MINT0410`): A field with a non-optional type and no visible initial value is `nil` at run time until something assigns it.
- `yield-in-init` (`MINT0420`): A constructor that yields hands out an object before it is fully built, and stalls whoever called `new`.
- `lazy-registry-on-lune` (`MINT0603`): A lazy registry requires a module on first access, inside a metamethod, where Lune may not allow a yield.
- `yield-in-frame-handler` (`MINT0711`): A per-frame handler that yields delays every handler scheduled after it in the same frame.
- `remote-default-limit` (`MINT1101`): A string or array parameter of a remote is bounded only by the project-wide default, which hides how much a client is allowed to send.
- `possible-external-replicated-write` (`MINT1214`): A write to a replicated field from outside its class is not sent to clients, so server and client state drift apart silently.
- `class-snapshot-chunk-ignored` (`MINT1215`): A per-class snapshot chunk size is accepted but has no effect; the project-wide setting applies.
- `replicated-read-before-ready` (`MINT1216`): A replicated System field whose initial value is not a literal is nil on a client until the System is ready, although its type does not say so.

## Categories

- `compat`: Behaviour that differs between Roblox and Lune.
- `lifecycle`: Construction, readiness and teardown order.
- `memory`: Leaks and lifetime mistakes. No lint yet.
- `network`: Remotes and replication.
- `performance`: Code on hot paths.
- `project`: Project layout and configuration. No lint yet.
- `syntax`: Constructs that parse but are likely not what was meant. No lint yet.
- `type`: Mint-only checks around types. Luau type checking itself is done by luau-lsp when `mint check` runs (D123); its findings are reported as `Luau.*` and are not lints.
