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

For a lint of stage `runtime` the levels mean something else, because the lint is reported while the game runs and not by the build; see "Runtime lints" below.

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
| `MINT1608` | `manual-package-in-wally-folder` | project | compile | warn | allow | warn | possible |
| `MINT2101` | `double-destroy-pooled` | memory | runtime | warn | warn | warn | probable |
| `MINT2102` | `use-after-destroy` | memory | runtime | deny | deny | deny | probable |
| `MINT2103` | `reentrant-changed` | lifecycle | runtime | warn | warn | warn | probable |
| `MINT2104` | `replication-desync` | network | runtime | warn | warn | warn | probable |
| `MINT2105` | `early-replicated-read` | network | runtime | warn | warn | warn | probable |
| `MINT2106` | `replica-write` | network | runtime | deny | deny | deny | probable |
| `MINT2107` | `unknown-replication-class` | network | runtime | warn | warn | warn | probable |
| `MINT2108` | `unknown-replication-op` | network | runtime | warn | warn | warn | probable |
| `MINT2109` | `slow-startup-phase` | lifecycle | runtime | warn | warn | warn | probable |
| `MINT2110` | `slow-system-startup` | lifecycle | runtime | warn | warn | warn | probable |
| `MINT2111` | `system-shutdown-timeout` | lifecycle | runtime | warn | warn | warn | probable |
| `MINT2112` | `bootstrap-root-missing` | project | runtime | warn | warn | warn | probable |
| `MINT2113` | `remote-violation` | network | runtime | warn | warn | warn | probable |
| `MINT2114` | `remote-never-arrived` | network | runtime | warn | warn | warn | probable |

## Runtime lints

A lint of stage `runtime` is a condition the Mint runtime detects while the game runs. It cannot fail a build. The build writes the level of each runtime lint into the debug output, and the runtime acts on it when the condition occurs:

| Level | Effect in a debug build |
|---|---|
| `allow` | Nothing is printed. Where the check exists only to report (use after Destroy, a client write to replicated state), the code behaves as in a release build. |
| `warn` | One line in the Output: `[MINT21xx] message`. |
| `deny` | The same text is raised as an error, in the code that Mint was running when it detected the condition. Whether that stops the caller depends on the lint; `docs/LANGUAGE.md`, "Runtime lints", has the table. |
| `forbid` | `deny`, and no more specific line in mint.config may lower it. |

A release build does not read the levels. It keeps the behaviour it had before the lints had levels; `mint explain <code>` says what that is for each lint (most are silent, four print the same message without the code). An inline `-- mint:allow` cannot name a runtime lint (`MINT0005`): there is no source line for it to cover. A preset does not change a runtime lint. Changing a level rebuilds the debug output; it does not need a clean build.

The message after the code is the text Mint printed before the lint had a code. `mint explain <code>` gives possible causes; Mint does not know which one applies, so it names no fix.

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
- `manual-package-in-wally-folder` (`MINT1608`): A manual entry in mint-packages.json points inside a folder Wally deletes and recreates on every install; the package may be lost.
- `double-destroy-pooled` (`MINT2101`): `Destroy` was called on a pooled object that is already destroyed and back in its pool.
- `use-after-destroy` (`MINT2102`): A field of an object was read or written after `Destroy`.
- `reentrant-changed` (`MINT2103`): A `Changed` handler of a reactive field wrote the same field again; the nested notification was suppressed.
- `replication-desync` (`MINT2104`): A replicated field changed on the server without the write that Mint instruments, so clients were not told.
- `early-replicated-read` (`MINT2105`): Client code read a replicated System field before the System was ready; the value is the declared literal default, or nil.
- `replica-write` (`MINT2106`): Client code assigned a replicated field of a replica or of a replicated System; replicated state is changed on the server.
- `unknown-replication-class` (`MINT2107`): A client received a replicated object of a class it has no description for and skipped it.
- `unknown-replication-op` (`MINT2108`): A replication batch contained an operation code this build does not know; the rest of the batch was dropped.
- `slow-startup-phase` (`MINT2109`): A start phase has run longer than `startupWarnSeconds`; the handlers still running are named.
- `slow-system-startup` (`MINT2110`): Systems of one dependency layer are still starting after `startupWarnSeconds`.
- `system-shutdown-timeout` (`MINT2111`): System shutdown did not finish within its time limit; the Systems still shutting down are named.
- `bootstrap-root-missing` (`MINT2112`): A folder the bootstrap needs did not appear in time; requires through it will fail.
- `remote-violation` (`MINT2113`): A remote call was rejected: over the rate limit, or with arguments that fail validation.
- `remote-never-arrived` (`MINT2114`): A client handler waited for its remote and it never appeared; the handler is not connected.

## Categories

- `compat`: Behaviour that differs between Roblox and Lune.
- `lifecycle`: Construction, readiness and teardown order.
- `memory`: Leaks and lifetime mistakes.
- `network`: Remotes and replication.
- `performance`: Code on hot paths.
- `project`: Project layout and configuration.
- `syntax`: Constructs that parse but are likely not what was meant. No lint yet.
- `type`: Mint-only checks around types. Luau type checking itself is done by luau-lsp when `mint check` runs (D123); its findings are reported as `Luau.*` and are not lints.
