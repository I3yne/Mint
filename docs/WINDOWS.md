# Windows-native workflow

These commands are for PowerShell on Windows. GitHub Actions compiles Mint and runs
the Rust tests on Windows for every pull request; the Bash gate
(`scripts/check-all.sh`) and everything that needs Rojo, Lune, luau-lsp or Studio
are **not** verified on Windows. From a Git checkout, install a supported Rust toolchain
with [rustup](https://rustup.rs/), then install the CLI:

```powershell
cd C:\path\to\Mint-Extension
cargo install --path crates/mint-cli --locked
mint --version
mint doctor examples/combat
mint build examples/combat
mint check examples/combat
mint build examples/combat --mode release
```

Put `%USERPROFILE%\.cargo\bin` on `PATH` (restart the terminal if needed).
Install Roblox Studio separately. Install Rojo, Lune, and luau-lsp from their
respective GitHub releases or a Windows tool manager, and ensure `rojo`, `lune`,
and `luau-lsp` resolve on PATH. The repository's `scripts/setup-tools.sh` and
`tools/env.sh` are POSIX shell scripts, not PowerShell installers. The example
`mint.config` files may point to checkout-relative Linux tool binaries: change
`analyzer` and `definitions` to valid Windows paths for your setup before
`mint check`. Prefer forward slashes in config paths, and quote PowerShell paths
containing spaces when invoking commands.

```powershell
rojo build examples/combat/default.project.json -o combat.rbxlx
# Or serve the project and connect from the Studio Rojo plugin:
rojo serve examples/combat/default.project.json
mint build examples/combat --watch
```

Open the `.rbxlx` in Studio or sync with the plugin. `--watch` uses Rust `notify`;
Windows notifications, editor atomic saves, rename/delete and recovery behavior
are **not yet verified on Windows** (see S50). If changes are missed, stop watch
with Ctrl+C and run a fresh `mint build`.

For the full repository suite use WSL (recommended) or Git Bash with compatible
Rust, Python, Node and the project tools installed in that environment:

```sh
source tools/env.sh
bash scripts/check-all.sh
```

Do not mix Windows executables and WSL paths without translating them. Tool setup
and packages in WSL are separate from native Windows. The suite is Bash-based and
is not a native PowerShell script. `cargo test --workspace` and the extension's
`npm ci; npm test` can also be run natively; they are not substitutes for the full
suite. Offline environments need a pre-provisioned Cargo/vendor cache and tools.

## Paths and line endings

Mint normalizes Windows verbatim path prefixes and reads UTF-8 BOM, CRLF and LF;
outputs use LF. The headless `line_endings` tests compare full generated trees
and assert no CR. `.gitattributes` pins tracked text/goldens to LF. Avoid project
file names that differ only by case: Windows filesystems commonly treat them as
the same path, while Linux does not. Do not assume drive-letter case or slash
style in diagnostics. Third-party tools may still return verbatim paths or behave
differently; report the actual tool version and path if encountered. Native path,
Rojo mapping, and watcher claims need the Windows S50 run, not just Linux tests.
