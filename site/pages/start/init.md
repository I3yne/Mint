# `mint init` in detail

[Your first project](./first-project) is the ten-minute tour. This page is the reference for the command: every file it writes, the questions it asks and in which order, what each flag answers, what happens without a terminal, and what a cancelled run changes (nothing).

## The files it writes

`mint init my-game` validates everything first and writes nothing until every check has passed, so a failing invocation never leaves half a project behind. What a fresh project contains:

| Path | What it is |
|---|---|
| `mint.config` | the project's settings. Every key is at its default, except `analyzer` (`luau-lsp`, not `tools/luau-lsp`), `definitions` (`definitions/globalTypes.d.luau`) and `typeStrict = true` |
| `default.project.json` | the Rojo project: `out/shared` under `ReplicatedStorage` (as `MintShared`), `out/server` under `ServerScriptService`, `out/client` under `StarterPlayerScripts`; plus any package folders you chose to map |
| `src/Hello.mint` | a first class |
| `out/.luaurc` | the out directory needs it; a build writes it back when it goes missing |
| `definitions/globalTypes.d.luau` | Roblox's type definitions, for luau-lsp |
| `.gitignore` | ignores `/out/*` (except `out/.luaurc`), `/.mint/` and Roblox build artifacts |
| `Packages/.gitkeep` | only when the package choice maps `Packages` (see [packages](../guide/packages-with-wally); on the first `mint packages sync`, `.gitkeep` is flagged by the top-level Wally-folder scan as not recognised as Wally output — answer `y` at the prompt or remove `Packages/.gitkeep` first) |
| `ManualPackages/.gitkeep` | only when you answered yes (or passed `--manual-packages`) |

Every file that already exists makes the run stop with `already exists; refusing to overwrite` and nothing is written.

## The questions, in order

Questions are asked only when both stdin and stdout are terminals and `--no-prompt` was not passed. Each question re-asks up to three times; EOF (you went away) cancels the run and nothing is created.

1. **Which package manager should this project use?** — `1) none` (default, answer `[1]`), `2) wally`. Only asked when a package manager is registered with Mint (Wally is today). Choosing Wally maps `Packages` in `default.project.json` automatically — there is no question for it — and creates `Packages/` with a `.gitkeep`; `wally init` is then attempted under a 15-second timeout:
   - `wally init wrote wally.toml.` — the tool ran and wrote the manifest;
   - `wally init left a wally.toml in place; keeping it.` — the tool exited non-zero but a manifest appeared;
   - `<reason>; wrote a placeholder wally.toml — set name and registry, then run \`wally install\`.` — the tool is missing, could not be started, failed, or timed out. The placeholder is Wally's own pre-substitution default (its docs fetched 2026-12-02), with `name` and `registry` to edit.
2. **Create a ManualPackages folder?** `[y/N]` (default **No**) — the only package question. Yes creates `ManualPackages/`, maps it and adds a `.gitkeep`.

With Wally chosen, the two lines after the creation notice name the manifest and the mappings, for example (a real run with a stand-in `wally`):

```text
Initialized Mint project in my-game
wally init wrote wally.toml.
default.project.json maps: Packages.
```

## The flags

From `mint init --help`:

| Flag | What it does |
|---|---|
| `[directory]` | where the project is created; default: the current directory |
| `--packages none\|wally` | sets up (or not) the package manager, answering the manager question; anything but `wally` means `none` |
| `--manual-packages` | create and map `ManualPackages` without asking; requires `--packages` (usage error otherwise) |
| `--no-prompt` | ask no questions; unanswered questions take their defaults (manager: none; ManualPackages: No) |

Exit codes: `0` the project was created; `2` wrong usage (an invalid `--packages` value, `--manual-packages` without `--packages`), a file exists, or a write failed; `3` an internal compiler error.

## Without a terminal

No questions are asked; every unanswered question takes its default. With no flags at all the result is the classic layout, byte for byte what earlier Mint versions wrote (the interactive flow was added without changing that path). `mint init my-game --packages wally` still runs `wally init` even without a terminal, with the same timeout rules and the same placeholder fallback.

## When something goes wrong

- **A file exists** — `<path> already exists; refusing to overwrite`; exit `2`; nothing was written. Remove or move the file, or choose a different directory.
- **Cancelled at a question (EOF)** — `cancelled before any answer was given; nothing was created` (before the manager answer) or `cancelled before any file was created; nothing was created` (at the ManualPackages question); exit `2`; nothing was created.
- **Three unanswered questions in a row** — `no valid answer after 3 attempts`; nothing was created.
- **`wally init` timed out or failed** — the project is created; the manifest is a placeholder with `name` and `registry` to edit (see above). The failure never aborts the project.
- **Not a Mint project yet** — `mint init` does not require an existing project; it creates one.

## See also

[Install the tools](./tools) — what each tool is for and how to install it. [Your first project](./first-project) — the guided walk. [Packages with Wally](../guide/packages-with-wally) — what to do with the `wally.toml` it wrote. [Troubleshooting](./troubleshooting) — when a command says it cannot find something.
