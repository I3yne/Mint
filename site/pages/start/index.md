# Install

Mint is one command-line program, `mint`. This page gets it and the two tools it works with onto your machine. Then [Your first project](./first-project) takes about ten minutes.

## What you need

| Tool | What for | Version |
|---|---|---|
| **`mint`** | the compiler | built from the repository, see below |
| **Rojo** | puts the compiled files into Roblox Studio | 7.7.1 |
| **luau-lsp** | type checking (`mint check` and the editor) | 1.70.1 |
| **Roblox Studio** | runs the game | current |
| An editor | optional; see [Editor setup](../guide/editor) | |

The versions are the ones Mint is tested with. `mint doctor` compares what it finds with them and says so when they differ. Other versions may well work; nothing has been tested with them.

`mint build` needs nothing but `mint`. `mint check` needs luau-lsp and Rojo. Getting the output into Studio needs Rojo.

## Install mint

There are no prebuilt binaries and no installer. You build `mint` from the source, which takes a Rust toolchain.

1. Install Rust with [rustup](https://rustup.rs/).
2. Get the repository and install the program:

```sh
git clone https://github.com/I3yne/Mint
cd Mint
cargo install --path crates/mint-cli --locked
mint --version
```

`cargo install` puts `mint` into Cargo's bin directory (`~/.cargo/bin`, on Windows `%USERPROFILE%\.cargo\bin`), which rustup adds to your `PATH`. The repository pins its Rust version in `rust-toolchain.toml`; rustup installs that version by itself on the first build.

To update later: `git pull`, then the same `cargo install` line again. The runtime modules are built into the program, so a new `mint` is also how you get a new runtime.

## Install Rojo and luau-lsp

[Install the tools](./tools) walks through every tool the commands need, how `mint setup` finds them on your machine, and the official install routes for each — generated from the same table `mint setup` prints from, with the source named for every route and none of them run in this sandbox. Install the Rojo plugin in Roblox Studio as Rojo's own documentation describes.

Mint looks for the analyzer under the name in `analyzer` in `mint.config` (`luau-lsp` in a new project), so a program in another place can be named there.

## Check

In a project directory, after [creating one](./first-project):

```sh
mint doctor
mint setup
```

`mint doctor` prints the versions it found in this project and exits with 2 when something a build or a check needs is missing or is another version than the pinned one. `mint setup` checks the same tools (and the optional ones) anywhere, prints install instructions for the missing ones from each tool's official docs, and writes nothing.

## Platforms

| Platform | State |
|---|---|
| Linux | Where Mint is developed and where its full set of checks runs. |
| Windows | The compiler builds and its Rust tests run on Windows in the project's CI. The rest of the checks (those that need Rojo, luau-lsp or Lune) are not run on Windows. `mint build --watch` has not been verified on Windows. |
| macOS | Never tried. |

On Windows, prefer forward slashes for paths in `mint.config`.
