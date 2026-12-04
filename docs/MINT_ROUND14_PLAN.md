# Round 14 plan: documentation for packages, the installer, services, keywords and an API reference, plus one data-loss guard in `mint packages sync`

This is mostly a documentation round, but it starts with one small code change (section 2), so it is **not** a docs-only round. English first, everywhere. Thai pages come last (milestone M7) and only mirror what exists in English.

Read first (you have no memory of earlier work if you are a new agent): `docs/MINT_IMPLEMENTATION_PLAN.md` section 0 (operating rules), `docs/MINT_ROUND3_PLAN.md` section 0.2 (test conventions), the top of `docs/PROGRESS.md` (including "Round 13 owner verification"), `docs/ROUND14_INPUTS.md` (the owner's observations and the lists this plan is built on), `docs/MINT_ROUND13_PLAN.md` with its dated addenda, `docs/PACKAGES_SPIKE.md`, `docs/MINT_DOCS_SITE_PLAN.md` (Decision 3: generated reference pages are English in both locales; Thai review convention), `docs/PLUGIN_UX_FINDINGS.md`, and `docs/DECISIONS.md` from D180 onward (especially D183 to D196).

Honesty rule applies to every sentence written in the docs and in help text: say what is known, label what is possible, never state a cause or a fix as fact when it is not. A command or output shown in the docs must come from a run, or be labelled "not run here". A fact about Wally, Rojo, Roblox or any tool must come from its official docs, its source, or a run; otherwise it is labelled unverified.

## 0. Rules (hard)

- **Branch and PR.** New branch from the latest `main` (Round 13 is merged), new PR. Do not touch `main`. **Do not merge:** this round changes code (section 2); the owner re-runs the gate on their machine and merges with a merge commit only (never squash or rebase; `zed/extension.toml` names the grammar by commit).
- **Accepted red CI job:** `Rust (windows-latest)`, test `strict_luaurc`, `watch_brings_the_file_back_on_the_next_rebuild`, and only that test. Anything else red is yours to fix or report.
- **Compatibility.** Round 11 characterization tests stay green; exit codes follow the D180 table; `mint lsp` stdout stays protocol-only; `vendor/` is never modified. The only behaviour changes allowed in this round are in section 2 (and the help-text sentence in section 2.4).
- **Gate habit.** Run the full gate as `bash scripts/check-all.sh > /tmp/gate.log 2>&1; echo "EXIT=$status"` and report the exit code and the grep of failures; every script that runs `mint` must use the workspace binary (D-record from Round 13 item 0), never a stale `mint` from PATH.
- Do not decide design questions by asking the owner: decide from this plan and earlier answers, record the choice and reason in DECISIONS, and ask only if a choice would break existing behaviour or contradict an owner decision.
- The AI-authorship notice stays on every page and in the README.
- Do not change plugin behaviour or the plugin pages, except sentences made false by this round.

## 1. M0: verify the merge, then inventory (before writing or changing anything)

1. Confirm from real output that Round 13's merge commit is on `origin/main` with two parents, that the `zed/extension.toml` grammar rev is reachable from `origin/main`, and what CI said on `main`. Record it. If the grammar rev is not reachable, stop and report.
2. **Docs inventory**, written to `docs/ROUND14_INVENTORY.md`, each line backed by a file reference:
   - Every keyword in the keyword reference: has an explanation? has an example? is the example checked by the harness? (The owner reports many keywords have no explanation.)
   - Where services are mentioned in the docs today; confirm there is no page that explains them.
   - What the site calls an API reference today (if anything: the owner says there is none; verify and say what exists), and the list of the **public runtime surface** that `.mint` code can reach: runtime modules shipped with generated code, compiler-provided modules, plugin-provided modules, lifecycle hooks, annotations. Derive the list from source, not from memory (for example the runtime Luau files, the compiler's catalog data, the three built-in plugins). Record the count.
   - Every existing page that mentions packages, Wally, `ServerPackages`, `DevPackages`, `Packages`, `mint init`, `mint setup`, or the tools; which sentences are now false or incomplete.
3. Decide, with evidence, how each reference page will be produced: generated from data with a `--check` mode, or hand-written with a completeness check (see section 4). Log it.

## 2. M1: code follow-up first (small, tested)

1. **Data-loss guard in `mint packages sync`.** Before it runs `wally install`, if the mapping file has an entry with source `manual` whose `$path` is inside `Packages`, `ServerPackages` or `DevPackages` (the MINT1608 case), Mint must not run the install silently. Interactive (stdin and stdout are terminals): print which entries would be lost and that Wally deletes and recreates those folders, then ask whether to run `wally install` anyway, default No. Not a terminal: do not run `wally install`, print the same warning and what to do, and keep the exit-code rules (D180/D196). `--no-install` and `--check` stay unchanged. Real facts behind it, observed by the owner with the real tool: the hand-placed package in `Packages/` was deleted at once and unrecoverably when sync ran the real `wally install`. Say in the message that Mint cannot prevent a later manual `wally install` from doing the same.
2. Tests with the fake `wally` in a temp PATH: each of the three folders, manual entry versus wally-source entry (no guard for wally-source), interactive yes/no/default, non-terminal, `--no-install`, `--check`, and a project with no such entry (no behaviour change, no prompt).
3. Record in DECISIONS (next free D number). Update `ROUND14_INPUTS.md` status.
4. In the help text of `mint packages sync` (the command table, so the generated CLI reference follows), say in one or two sentences that it runs `wally install` last unless `--no-install`, and that Wally deletes and recreates its folders. Regenerate the CLI reference.
5. Keep the full gate green after this item before any page is written.

## 3. Content requirements (English)

Write for a first-time reader who has Roblox and Luau experience but has never seen Mint. Every page: what it is for, a short example that works, what can go wrong with the exact message, and links to neighbours. Every `.mint` and Luau block is compiled or checked by the existing harness; every `mint-packages.json`, `wally.toml` and Rojo project block is parsed or checked as far as the harness allows; every `mint ...` command shown has its output copied from a real run in a temp directory, or is labelled "not run here".

**3.1 Packages (concept, guide, reference, example).**
- Concept: what a package is in Mint; the `package` declaration (one-name and block forms); the mapping file `mint-packages.json` (every key, what `source`, `from`, `realm`, `dev` mean, which keys the developer may edit, which Mint writes); the folders `Packages`, `ManualPackages` and the Wally-created `ServerPackages` and `DevPackages`; realms; how the generated Luau obtains the package.
- Guide A: using Wally, from `mint init` through `wally install` to a class using a package, with the real commands and `mint packages sync`. Guide B: a package that does not come from a manager, in `ManualPackages`. Include a worked example project under `examples/` that the checks build.
- Reference: the `mint packages` and `mint packages sync` commands and flags (generated from the command table), the error and warning codes of the packages family (MINT1601 to MINT1608 and any others; from the generated catalog), the Rojo mapping snippets MINT0602 prints.
- **Warnings that must appear, plainly, as boxed notes on the concept page, both guides, and the sync reference, in these words or clearer (they come from the owner's real-tool results):**
  1. `wally install` deletes and recreates `Packages`, `ServerPackages` and `DevPackages`. Anything inside them, including files put there by hand, is removed immediately and cannot be recovered. Put hand-made packages in `ManualPackages` (or another folder Wally does not own). Mint warns (MINT1608, and the guard in section 2) but cannot stop the user from running `wally install` themselves.
  2. After `mint packages sync --no-install`, a later plain `mint packages sync` prints a notice telling the user to run `wally install` themselves. Explain exactly when it appears, what it means, and that running `wally install` by hand has the same effect as letting sync do it.
  3. Mint never creates or maps `ServerPackages` or `DevPackages`. If a project has server dependencies, the user must write the Rojo mapping for `ServerPackages` into `default.project.json` by hand; show the read-only snippet `mint packages` and MINT0602 print. Dev dependencies are not synced (say how sync reports them).
- Also explain the order sync does things in (write mapping file, offer the Rojo mapping, run `wally install` last), what runs when (`build`, `check`, `lsp`, `doctor`, `setup` and `sync --check` never run Wally), and what happens when Wally is missing (a warning only).

**3.2 `mint init` and the installer.**
- `mint init` page: the interactive questions in order, the default for each, every flag that answers a question, what is created on disk for each choice, what happens when not in a terminal, and that a cancelled run leaves nothing behind.
- "Install the tools" page: a step-by-step walk through every stage of `mint setup` (what it checks, how to read the required/optional groups, what it prints per missing tool, why a tool's instructions appear only after its prerequisite exists), then per tool the official install routes as `mint setup` prints them with the source named. **The instructions in the docs and in `mint setup` must not be able to drift:** generate the instruction tables from the same data the command uses, or add a check that fails when they differ. Include: using tools installed in a non-standard place (how Mint finds tools; adding a directory to PATH for bash, zsh, fish and PowerShell, with the exact line and the file it goes in, labelled by source and "not run here" where it was not run), the pins and the rojo tolerance rule from D192, and the JSON output shape (versioned) for editors and other programs. Say honestly which platforms the owner has verified (Linux) and which instructions are from the tools' docs only.
- Every statement of the form "this does not prove X is not installed" in the tool messages is explained.

**3.3 Services page.** A new page, linked from the guide and the language reference: what a service declaration is, the one-name and block forms with trailing comma and comments, which names are accepted and how Mint decides (from the source, not memory), side rules (client versus server), the exact errors (for example the unknown-service error) with fixes, how it differs from a package, and how completion behaves. Examples compiled by the harness.

**3.4 Keyword reference.** From the M0 inventory: every keyword gets a one-paragraph explanation and a short, harness-checked example, plus a link to the page that teaches it, where one exists. If the page is generated from catalog data, put the explanations in that data (not in the generated file) and regenerate. A keyword that cannot be explained honestly yet (because its behaviour is not verified) says so.

**3.5 API reference.** A real reference of the public runtime surface from M0.2, English first: for each item a signature or shape, a short description, parameters and return values, a short example, and notes or known limits (including limits recorded in DECISIONS, such as D109 to D119, where they affect the item). Group by module. Examples are checked: `.mint` examples by the compile harness, and Luau examples run by the existing runtime test harness (lune) where it can run them, otherwise labelled "compiled only". Measured performance numbers are quoted only if they appear in the repo's records, with their source; none are invented.

**3.6 Navigation and hygiene.** Sidebar, nav, glossary and search include every new page; the "what is verified" page is updated for what the owner has now verified (Round 13 owner verification) and still lists what is not; broken links and anchors are zero; every page carries the AI notice through the existing component.

## 4. Checks that keep the docs true (add to the gate, each with a self-test mutation)

- **Completeness:** every public runtime item from M0.2 and every keyword appears in its reference page; the check fails when a new public item is added without an entry. If an item is intentionally undocumented for now, it is listed in an explicit allowlist with a reason, and the page shows "N of M documented".
- **Drift:** the install instruction tables in the docs equal the data `mint setup` prints from; the CLI reference equals the binary's help (already checked, keep).
- **Example project:** the new package example builds in `check-examples.sh`. Also wire `check-examples.sh` into CI if it can run there without real Wally, rojo or luau-lsp beyond what CI already provides; if it cannot, say exactly why and leave it out. Do not claim it is in CI unless it is.
- **Command output blocks** (if feasible, else log that they are labelled by hand): blocks marked as real output are re-run in a temp directory and compared.

## 5. Milestones and priority

M0 inventory and merge check; M1 code follow-up (section 2); M2 packages docs (3.1); M3 init and installer docs (3.2); M4 services and keyword reference (3.3, 3.4); M5 API reference (3.5); M6 checks, navigation and the verified page (3.6, section 4); M7 Thai mirrors of every hand-written page, natural Thai with terms like `plugin`, `package` and `annotation` kept in English, `reviewed: false`, generated references stay English; the locale parity check must pass.

Priority if the budget runs short, from the last up: drop Thai depth first (a mirror may be a faithful but plain translation), then the API reference (publish what is complete, mark coverage honestly), then keyword and service examples beyond one each. Never drop M1, the three warning boxes, or the drift and completeness checks. Log every cut.

## 6. Deferred (not in this round)

A GUI or the Mint-Studio app; other package managers (only the boundary exists); automatic `wally install` safeguards beyond section 2; `mint init` writing an empty `plugins =` line (backlog); the error text when `rojo` is missing not naming rojo (backlog, only done if the owner adds it to this round); the Windows `strict_luaurc` flake; plugin docs rewrite; translating generated reference pages.

## 7. Owner checks (not verifiable headless)

1. `cargo install --path crates/mint-cli --locked` first, then the gate with the log redirect, then the checks below.
2. In a throwaway directory with real Wally: put a hand-made package in `Packages/`, add it to `mint-packages.json` as a manual entry, run `mint packages sync` at a terminal: it must warn and ask before running `wally install` (default No). Run it non-interactively (`< /dev/null`): it must skip the install and warn.
3. Follow the new Wally guide from scratch without AI help and note every place you got stuck.
4. Read the three warning boxes: are they unmissable and correct?
5. Read the install page next to `mint setup` output on your machine; try the PATH instructions for your shell.
6. Browse the keyword reference, services page and API reference; check search finds them; spot-check five API examples by running them.
7. Check the "what is verified" page against what you actually verified.

## 8. Process

Sub-checklist per milestone in `docs/PROGRESS.md`; targeted tests between steps; one full gate per milestone (log redirect, EXIT recorded); commit and push after every step; never stop for a blocker (reorder or simplify, log it); loop until every milestone is done or cut for a logged reason. Stop with CI green (apart from the accepted Windows test) and report; do not merge. Closeout sections: status table per milestone with commit and proof; M0 inventory summary; the code change and its tests; pages added or rewritten; checks added; coverage numbers (keywords explained, API items documented of total); cuts and their reasons; what could not be verified; real CI state of the final head; owner checks R14-01..; questions for the owner (only genuine ones).

## Addendum (2026-11-30, post-Round-14 correction, D204)

Owner correction applied on the Round 14 branch before merge (`docs/DECISIONS.md` D204), superseding the install-last order in §3.1 above and broadening the §2 M1 guard:

1. **Install-before-write 10-step order**: `mint packages sync` reads `wally.toml`, validates any existing `mint-packages.json` via `Mapping::parse_for_sync` (enforcing `MINT1601` / `MINT1603` while skipping `MINT1602`), non-recursively scans `Packages`, `ServerPackages`, and `DevPackages` on disk (ignoring `_Index` without entering it, recognising exact-case `<alias>.lua` and `<alias>.luau` per realm table, and labelling `MINT1608` manual entries), prompts `run wally install anyway? [y/N]: ` on an interactive terminal or skips install non-interactively when unrecognised entries exist, runs `wally install` **before** writing `mint-packages.json`, checks expected `<alias>.lua` / `.luau` link files (printing a non-fatal `note:` when missing), writes `mint-packages.json` atomically without post-write re-read gating, offers the Rojo mapping, and exits per D180.
2. **Read-only scan warnings**: `mint packages sync --check`, `mint packages`, and `mint doctor` report the same top-level folder scan findings as a warning without prompting, while keeping `MINT1602` and `MINT1608`.
3. **Warning boxes updated**: all three boxed warnings in §3.1 remain on `concepts/packages`, `guide/packages-with-wally`, `guide/packages-by-hand`, and `reference/packages`, updated to reflect the 10-step order and the Step 7 link-file `note:` under `--no-install` (a follow-up plain `mint packages sync` now installs cleanly without failing on `MINT1602`).

