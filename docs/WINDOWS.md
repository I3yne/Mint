# Windows

These commands are for PowerShell in a checkout. Install Rust using rustup, then install
Rojo, Lune and luau-lsp for Windows and put them on `PATH` (see the pinned versions in
[README](../README.md#pinned-tool-versions)). Install Node and Python as well for the full suite.

```powershell
cargo build -p mint-cli
$env:Path = "$PWD\target\debug;$env:Path"
mint doctor examples/combat
mint build examples/combat --mode debug
mint check examples/combat
rojo build examples/combat/default.project.json -o combat.rbxlx
```

Open `combat.rbxlx` in Studio, or run `rojo serve examples/combat/default.project.json`
and connect with the Studio Rojo plugin. Example configurations may point at the
checkout's `tools/` and definitions; adjust them if your installations are elsewhere.
For iterative builds use `mint build examples/combat --watch`; native Windows file-watch
behavior has not been verified here. Test edits, renames and deletes before relying on it.

For the repository suite use WSL or Git Bash, not PowerShell: `bash scripts/check-all.sh`.
The bootstrap script targets Linux; install native tools separately on Windows. Run
`cargo test --workspace` from PowerShell for Rust-only tests. The full suite also runs
Rojo, Lune, luau-lsp and Node tests and requires those tools on its shell's PATH.

Git normalizes tracked text to LF via `.gitattributes`; generated output and goldens use
LF. Mint normalizes CRLF/BOM input and strips Windows verbatim path prefixes from paths
rendered in diagnostics (D082–D083). Windows-native execution and `--watch` remain to be
verified; Linux or WSL results do not establish native Windows behavior.
