# Plugin example

The smallest useful Mint plugin: an `audit` plugin that counts construction and
destruction of the classes that ask for its `@audit` annotation, and ships a
`Audit` runtime module that it feeds.

The plugin (`plugins/audit/`):

- `plugin.config` declares one class annotation (`audit:class`), two per-instance
  hooks (`hook.init`, `hook.destroy`) and one provided module (`Audit`).
- `Audit.luau` is a plain Luau module. It is copied verbatim to
  `out/shared/Mint/Audit.luau` the first time a compiled class references `Audit`,
  and its `__MINT_REQUIRE_TableUtil__` marker is replaced with a require of the
  `TableUtil` runtime module.
- `audit-init.luau.template` / `audit-destroy.luau.template` render one line per
  class, only when the class carries `@audit(...)` — the `{% if class.annotationArgs.audit %}`
  guard is what makes hooks optional. Without the guard a hook runs for every class
  in the project.

The project (`src/`) has an annotated class (`Enemy`) and a class without the
annotation (`Villager`). `Villager` is not recorded.

From the repository root run:

```sh
mint build examples/plugin
mint check examples/plugin
```

For a headless mock-based smoke test run `mint build examples/plugin --target lune` and
`cd examples/plugin && lune run run.luau`. This tests compiler/runtime integration,
not Roblox. The repository `scripts/check-examples.sh` verifies the other examples in
temporary directories; this one is covered by the same gate.
