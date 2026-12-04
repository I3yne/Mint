# Round 14 — inputs

Source: the owner's verification of Round 13 on the owner's machine, after `cargo install` of branch `arena/4281b7ae-mint` (the results are recorded in `docs/PROGRESS.md`, "Round 13 owner verification"). Facts only; nothing here is decided or implemented, and nothing here starts Round 14. Round 14 starts when the owner says so.

## a) Owner observations to document

1. **After `--no-install`, the next plain `mint packages sync` nags about the missing install.** `--no-install` and `--check` never run `wally install` (verified). But after a `--no-install` run, a later plain `mint packages sync` prints an error-style notice telling the user to run `wally install` themselves. It is not a defect to fix; it must be explained clearly in the docs.

2. **Wally deletes and recreates `Packages`, `ServerPackages` and `DevPackages` on install — including hand-placed files, unrecoverable and immediate.** The owner lost a hand-placed package this way: the real `wally install` that `mint packages sync` ran deleted it at once, and recreated the folder empty; the MINT1608 warning came but the file was already gone and unrecoverable. This must be stated plainly in the docs. Mint cannot prevent a user from running `wally install` themselves.

3. **`ServerPackages` is never mapped by Mint.** The user must write that mapping into `default.project.json` by hand, and nothing is created for it. (`mint packages` already says so.)

## b) Code follow-up for Round 14, to implement first — DONE (Round 14, M1, `docs/DECISIONS.md` D197)

`mint packages sync` must not run `wally install` when the mapping file has a manual-source entry whose `$path` is inside `Packages`, `ServerPackages` or `DevPackages` (the MINT1608 case).

- Interactive: say what would be lost; ask whether to run the install anyway (default No).
- Not a terminal: do not run the install; print the warning; keep the exit-code rules.
- `--no-install` and `--check` unchanged.
- Tests with the fake wally.

Implemented on this branch: shared `mint_core::packages::manual_wally_folder_entries` extracted from the MINT1608 predicate; the guard asks at a terminal (default No) and refuses anywhere else (exit codes unchanged); eleven end-to-end fake-wally cases in `crates/mint-cli/tests/packages_cli.rs` and twelve guard unit cases in `crates/mint-cli/src/packages.rs` (`packages::tests`), all green. The gate is the record for the milestone (see `docs/PROGRESS.md`).

## c) The docs list from the plan's section 5 (Round 13 plan, Deferred), as it stands

The owner's list:

- package and installer pages;
- interactive `mint init`;
- `ManualPackages` and the Wally folder rules;
- sync running `wally install`;
- the keywords reference gaps;
- a services page including the block form;
- an API reference with short examples (English first);
- the `MINT0602`/rojo wording.

Source of the list: `docs/MINT_ROUND13_PLAN.md`, section "5. Deferred" (the "Round 14" bullet), as amended by the 2026-12-03 addendum — the addendum superseded the "Not in this round: … running `wally install`" line (it **is** now run, see `docs/DECISIONS.md` D196) and left the docs list unchanged. The plan's Round 14 bullet as it stands:

> **Round 14 (docs, English first, Thai after):** write the prose pages for packages (concept, guide, reference, example) and for the installer (a detailed step-by-step page per stage of `mint setup`, including tools in a non-standard place); rewrite the Round 12 "use a Luau file or a package" guide; review `reference/keywords` and describe every keyword that has no explanation, each with a short usage example; add a page that explains **services** (and the block form `service { ... }`) (what they are, how declared, examples), which today appear only inside code samples; add a real **API reference** (runtime library and the compiler-provided modules) with a short description and a short usage example per item, English first. The plugin pages stay as they are except where packages change a sentence.

## d) Small backlog the owner knows about

- The error text when rojo is missing does not name rojo: `mint check` without rojo exits 2 with "cannot run rojo sourcemap: ...".
- The empty `plugins =` line written by `mint init`.
- `scripts/check-examples.sh` is not wired into CI.
- The Windows `strict_luaurc` watch test is flaky — observed failing on the item-B and item-C heads (`strict_luaurc.rs:212`, `watch_brings_the_file_back_on_the_next_rebuild`) and passing on the item-D heads; the accepted red stands, and that test must not be touched.
- The doctor Rojo pin is now tolerance-based (D192).
