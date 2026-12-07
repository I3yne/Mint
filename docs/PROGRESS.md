# Round 14 — documentation (packages, installer, services, keywords, API reference) plus the data-loss guard

**Branch:** `arena/d6f23b91-mint` (new branch from `main` @ `9322e00`; PR #4; do not touch `main` directly; merge authorized by the owner on 2026-11-30 with a merge commit — exception only for PR #4).
**Resume point:** Round 14 owner verification is complete on the CLI and D204 sync checks (owner's machine, real Wally 0.3.2, after `cargo install` of this branch; the full gate passed and sync checks 1 to 9 passed — see "Round 14 owner verification" below; web pages `R14-03` to `R14-07` are pending post-merge review and Thai mirrors stay `reviewed: false`). This docs-only commit records the owner verification before merging PR #4 with a merge commit; Round 15 does not start. M1 = D197, M2 = D198, M3 = D199, M4 = D200, M5 = D201, M6 = D202, M7 = D203, post-Round-14 sync correction = D204.

Plan: `docs/MINT_ROUND14_PLAN.md` (on `main` @ `9322e00`). Rules: same operating rules as Round 13; the accepted red CI job is `Rust (windows-latest)` / `strict_luaurc` / `watch_brings_the_file_back_on_the_next_rebuild` — do not touch that test.

**Known sandbox facts (2026-12-04):** crates.io unreachable (offline Git-source vendor via `MINT_SANDBOX_OFFLINE=1`, rebuilt this round; rust 1.97.0 marked fallback); GitHub/npm/PyPI reachable; Wally, its registry and rojo/luau-lsp/lune **cannot be used for real in this sandbox** (fixtures are hand-made; the owner's checks cover the real tool). The sandbox was reseeded before this round began; `.git/shallow` was the cause of an "unrelated histories" scare — fixed by `git fetch --unshallow origin main`, then the branch was fast-forwarded to `9322e00`.

## Milestones

- [x] **M0 — inventory + merge check** (`2887270`): Round 13 merge confirmed on `origin/main` (two parents), grammar rev `8c1e258f` reachable from `origin/main`, CI on `main` read from real output (merge commit: all five jobs green; plan-only head `9322e00`: four green, the accepted Windows red and only that test). Inventory in `docs/ROUND14_INVENTORY.md` (runtime surface from source: 17 modules, 36 documented symbols, 0 examples at round start; 63 keywords, 0 explained; services void; pages flagged).
- [x] **M1 — data-loss guard** (`docs/DECISIONS.md` D197): `mint packages sync` does not run `wally install` silently when the mapping holds a manual entry inside a Wally-managed folder; interactive: warn + ask, default No; non-terminal: warn, skip, exit codes unchanged; `--no-install`/`--check` unchanged. Tests: 12 unit + 11 fake-wally end-to-end cases. Help text, CLI reference and `--no-install` flag row regenerated. Full gate green on this tree (see `/tmp/gate-item-m1.log`).
- [x] **M2 — packages docs** (concept, Wally guide, ManualPackages guide, packages reference, three warning boxes, `examples/packages` built in the checks) — `examples/packages` README corrected, four new pages, Thai stubs, D198. Gate: `All enabled checks passed.` (EXIT=0, `/tmp/gate-item-m2.log`).
- [x] **M3 — `mint init` and installer pages** (interactive questions, every flag, step-by-step `mint setup`, non-standard-place tools, PATH per shell, instruction drift check) — D199
- [x] **M4 — services page + keyword reference** (every keyword explained, harness-checked example, "63 of 63") — D200
- [x] **M5 — API reference with short examples** (parameters/returns/example per documented symbol; coverage "N of M"; notes incl. DECISIONS limits where they bite) — D201
- [x] **M6 — checks + navigation + verified page** (runtime/keyword completeness enforced with selftest mutations, allowlist with reason, sidebar/nav/glossary/search verified, Round 13 owner verification merged into "what is verified") — D202
- [x] **M7 — Thai mirrors** of the hand-written pages; generated references stay English
- [x] **Post-Round-14 `mint packages sync` correction (`D204`)** — install-before-write 10-step order, top-level Wally-folder data-loss scan (`Packages`, `ServerPackages`, `DevPackages`), post-install link-file check, `mint packages` and `mint doctor` scan warnings, and EN + TH docs updated

## Post-Round-14 `mint packages sync` correction (2026-11-30, D204)

Owner reproduction and correction before merging Round 14 (`docs/DECISIONS.md` D204):

- **Root cause verified in pre-fix code**: `packages::run_sync` wrote `mint-packages.json` before `run_wally_install`, and `dangerous_manual_entries` re-read the freshly written `mint-packages.json` via `Mapping::parse` (which checks `!root.join(&entry.path).exists()` → `MINT1602`). For any new Wally dependency (`knit` in `wally.toml`, no `Packages/knit.lua` yet), `dangerous_manual_entries` failed with `MINT1602`, printed `note: mint-packages.json could not be re-read after the sync, so wally install was not run.`, and left `mint-packages.json` pointing at a missing path so every subsequent `mint packages sync` failed at Step 1 with `MINT1602`.
- **Red-before-green test evidence**: `test_a_owner_repro_new_dependency_runs_install_before_writing_mapping` (and `test_b`–`test_j`) added first in `crates/mint-cli/tests/packages_cli.rs` and run against unmodified Rust code — `test_a` reproduced the exact `error[MINT1602]: the path 'Packages/knit.lua' of package 'knit' does not exist` + `note: mint-packages.json could not be re-read after the sync, so wally install was not run.` failure.
- **What landed (`D204`, superseding D196's order and extending D197)**:
  - `crates/mint-core/src/packages/mapping.rs`: added `Mapping::parse_for_sync` (enforces `MINT1601` and `MINT1603`, skips `MINT1602`; `Mapping::parse` and `Mapping::load` unchanged for `build`, `check`, `lsp`, and `mint packages`).
  - `crates/mint-core/src/packages/scan.rs` (re-exported from `packages/mod.rs`): `WallyAliases` (derived from `wally.toml` `[dependencies]`/`[server-dependencies]`/`[dev-dependencies]`), `scan_wally_folders` (non-recursive top-level entry name+type scan of `Packages`, `ServerPackages`, `DevPackages`; ignores `_Index` folder without entering it; recognises exact-case `<alias>.lua` and `.luau`; never opens files or enters subfolders; reuses `manual_wally_folder_entries` for `"declared as a manual package in mint-packages.json"` labels sorted first), and `check_wally_links` / `format_missing_links_note`.
  - `crates/mint-cli/src/packages.rs` and `crates/mint-cli/src/doctor.rs`: implemented the 10-step `mint packages sync` order (install before write; interactive `run wally install anyway? [y/N]: ` default No and non-TTY skip; full D196 warning details on missing/failing `wally`; non-fatal Step 7 link-file `note:`; atomic write without post-write re-read gating; Rojo offer; D180 exit codes), plus non-prompting Step 4 warnings in `mint packages sync --check`, `mint packages`, and `mint doctor`.
  - CLI help (`crates/mint-cli/src/cli.rs`), `site/data/reference.json`, `data/verification.json`, regenerated `site/pages/reference/cli.md` and `site/pages/project/verification.md`, EN + TH pages (`concepts/packages`, `guide/packages-with-wally`, `guide/packages-by-hand`, `reference/packages`, `start/init`, `reviewed: false`), `README.md`, `docs/PACKAGES_SPIKE.md`, `docs/MINT_ROUND13_PLAN.md`, `docs/MINT_ROUND14_PLAN.md`, and `docs/SITE_THAI_REVIEW.md` updated.
- **Verification**: all unit and integration suites green (`mint-core` 356 lib tests, `mint-cli` 130 bin tests, `packages_cli` 43 tests including `test_a`–`test_j` + real PTY `y`/`n`/Enter + `chmod 0o000 _Index` and subfolders, `setup_cli` 12 tests), `site_gen.py --check` (28 pages current), `site_i18n.py --check` (57 translated, 0 stale), and full gate `bash scripts/check-all.sh > /tmp/gate.log 2>&1` (`All enabled checks passed.`, `EXIT=0`).

## M7 record (2026-12-04)

Plan §5. What landed:

- **Ten mirrors, all stamped, all `reviewed: false`**: `start/init`, `concepts/packages`, `guide/packages-with-wally`, `guide/packages-by-hand`, `reference/keywords`, `reference/language`, `reference/packages`, `reference/plugin-config`, `reference/plugins-built-in`, `reference/services`. Translated against the English page as the source of truth: identical fence groupings/info strings, identical heading levels, numbers and identifiers in code blocks preserved verbatim (the keywords and language mirrors keep the checked blocks byte-identical to English). `package`, `annotation`, `plugin`, `Wally` kept in English per the glossary `keep` terms; the Thai `avoid` lists scanned clean across all ten.
- **The mirrors surfaced one more untrue sentence in the English source**: `project/limits.md` said "`match` tests enums, booleans, `nil` and literals" — false (`MINT0811`; every case arm must be a qualified enum member; the D200 finding applies there too). Fixed in **both locales** in this milestone ("`match` matches one value against enum members; no patterns, no literals"), stamped.
- **Checks**: `site_i18n.py --check` exit 0 — **57 translated, 0 not translated, 0 stale** (was 47 / 10 / 1); `--review` regenerates `docs/SITE_THAI_REVIEW.md` (57 translated total; 19 unreviewed). Built site: 84 English / 84 Thai pages, 15770 internal links, 2474 anchors; heading-anchor parity of the Thai pages against English passes; AI notice on every page. Three Thai headings matched to their glossary `navLabels` (`Language`, `Roblox services`, `Keywords and annotations`, `The built-in plugins`) so the mirror headings match the nav dictionary.
- **Honesty**: the mirrors are natural Thai written this round against pages the owner has not read yet; nothing here is reviewed. `docs/DECISIONS.md` D203 records how each mirror was made and what is not verified (the owner's read of the Thai text is R14-03..R14-08 of plan §7).
- **Full gate: `bash scripts/check-all.sh` → EXIT recorded in `/tmp/gate-item-m7.log` (see D203); the run covers the exact tree that follows this commit** (the ten mirrors + the `limits.md` honesty fix, both locales).


## M6 record (2026-12-04)

Plan §3.6 + §4. What landed:

- **"What is verified" updated from the record, not from memory.** `data/verification.json` gains a `round-13` sitting (2026-12-03, owner's machine; the record does not state OS or which Studio/Rojo probes ran, and the sitting says so) and a new `packages` feature row (tests yes / Lune yes / Studio partly with `round-13` named; `neverVerified` lists the fake-wally-only guard test, the package-loading Studio session that was never run, Wally's registry/publishing, and a real-terminal guard run — owner check R14-01). The `editor` row gains Round 13 item 8 (completion both declaration forms, hover on a package member, highlighting, `mint lsp` start). README and both locale pages are regenerated by `site_gen.py` (28 pages current); the Thai page uses the existing Thai labels.
- **AI notice on every page.** `site_check.py` B9 strengthened: from the two home pages to every built page in its locale (404 exempt); selftest gains the non-home mutation (`reference/runtime/timer.html` stripped of the notice fails B9).
- **Explicit allowlist with a reason.** `site/data/runtime-api.json` gains enforced `internalReason`; the generator refuses to build when `internal` is non-empty without it; the runtime index renders "36 of 131 exported symbols are documented … The remaining 95 sit in an explicit allowlist (`internal` …): <reason>"; selftest gains the drop-`internalReason` mutation.
- **"N of M documented" on both pages** (keywords 63 of 63 since M4; runtime 36 of 131 computed at generation).
- **Drift checks** confirmed in place: tools page generated from `tools.rs` (M3), CLI reference generated; `site_gen.py --check` is the freshness gate; all ten R14 pages verified present in nav+sidebar (route match incl. `/reference/runtime/`) and the Thai `navLabels` (i18n-enforced); search needs no wiring (VitePress local provider).
- **Broken links/anchors zero** (built: 84 + 84 pages, 15771 links, 2474 anchors); **AI notice on every page** (B9 all pages); glossary gains `package`, `annotation`, `Wally` (keep, Thai `avoid` lists); stale Thai `แพ็กเกจ` in `th/project/limits.md` corrected to `package` (the English changed in M3 — M7 owns the mirror).
- **`examples/packages` stays in `check-examples.sh` only** (needs rojo + luau-lsp; CI has neither and the plan's bar for wiring it in is not met). Not claimed as CI. Command-output blocks logged as labelled by hand (real stand-in runs labelled; the rest "not run here"); no automated output-block comparer added — logged, per the plan's fallback.
- **CI fix ships with this item:** the Docs site job gains pinned Lune v0.11.1 (the M5-head Docs site failure at `check-site.sh`; hypothesis — the `luau run` examples need Lune, CI did not install it). The real result is whatever the next run reports; the hypothesis is not asserted before then.

**Full gate: `bash scripts/check-all.sh` → EXIT recorded in `/tmp/gate-item-m6.log` (see D202); the run covers the exact tree that follows this commit.**

## M1 record (2026-12-04)

The owner's Round 13 verification (recorded in `docs/ROUND14_INPUTS.md`, observation b): the real `wally install` that `mint packages sync` ran deleted a hand-placed package from `Packages/` immediately and unrecoverably. The guard now stands between the mapping and the install:

- `mint-core`: `manual_wally_folder_entries` extracted (shared with the MINT1608 warnings; their behaviour and tests unchanged).
- `mint-cli` (`packages.rs`): before the install spawns, the guard re-reads the mapping, lists every manual entry whose `$path` is inside `Packages/`, `ServerPackages/` or `DevPackages/`, and: interactive → prints the entries + asks `[y/N]` (default No; only y/yes proceeds); non-terminal → prints the same warning and skips; unreadable re-read → skip with a note. `--no-install`/`--check` never consult it. Exit codes unchanged in every path.
- Help text of `mint packages sync` (command table) now says the install runs after a successful sync unless `--no-install`, and that Wally deletes and recreates those folders on every run. `site/data/reference.json`'s `--no-install` row and the CLI reference page regenerated from it.
- `docs/DECISIONS.md` D197 (the full record incl. the re-read choice and the honesty constraints); `docs/ROUND14_INPUTS.md` item (b) marked done.
- Tests: `cargo test -p mint-cli --test packages_cli` 43/43 green; `cargo test -p mint-cli --bin mint -- packages::tests` 18/18 green; `cargo test -p mint-core --lib packages` 55/55 green; `cargo clippy -j2 --workspace --all-targets -- -D warnings` clean (after fixing one `unused_mut` and one `unused_imports` the first gate run caught in the new code). **Full gate: `bash scripts/check-all.sh` → `All enabled checks passed.` (EXIT=0, `/tmp/gate-item-m1.log`), on the exact tree that follows this commit.**

## M2 record (2026-11-30)

Plan §3.1. Four new hand-written pages carry the content; the concept page is `concepts/packages` (what a package is; the `package` one-name and block forms; `mint-packages.json` every key; folders table `Packages`/`ServerPackages`/`DevPackages`/`ManualPackages`; realms; how generated Luau obtains the package — with the block filled by `site_snippets.py --write` from a real `examples/packages` build; the order of operations of `mint packages sync`; what runs when for every command; what a missing `wally` does). `guide/packages-with-wally` (from `mint init --packages wally` through `mint packages sync` to a class using a package; the stand-in-wally outputs are real runs, labelled; the failure modes with the exact `MINT1602` output verified in a scratch project). `guide/packages-by-hand` (a package not from a manager, in the spirit of Guide B of the plan; the example's `lib/` layout explained and the `ManualPackages` convention stated). `reference/packages` (mapping file model + strict reader, both commands, exit codes verified against `packages.rs`→`CliError`, MINT1601–1608 table linked to the generated catalog, the MINT0602 note quoted from `note_wally_rojo_gap`, the three warning boxes). **The three warning boxes of plan §3.1 appear on the concept page, both guides and the sync reference**, in the plan's wording with the owner's real-tool facts.

Also: `examples/packages/README.md` no longer says "Mint never writes or runs it" (false since D196/D197) or "Until M4 lands" (landed Round 13); it now documents the hand-mapped `ServerPackages`, the Wally-deletion rules and the stale Round 13 references removed. `guide/use-luau-or-packages.md` Route D now links the two new guides (Thai counterpart updated line-for-line and re-stamped; still `reviewed: false`). `site/nav.json` sidebar/nav and Thai `navLabels` gained the four pages; Thai stubs generated (`generated: untranslated` / `reference`); `docs/SITE_THAI_REVIEW.md` records them as not translated, and the `use-luau-or-packages` re-stamp. `docs/DECISIONS.md` D198 (how the pages are produced, the honesty notes, what is checked and what M6 adds). `reference/packages.md` links the generated CLI reference (never duplicated). No gate-relevant behaviour changes.

Rendered/built: `vitepress build` green (81 English / 81 Thai pages; 14401 links; 2168 anchors); `site_gen.py --check` 28 pages current; `site_snippets.py --check` clean (the two blocks that cannot compile in the snippet project because it has no `mint-packages.json` are `no-check` blocks with the reason stated in the block); `site_i18n.py --check` exit 0 (remaining reports are pre-existing: `project/limits.md` Thai stale since Round 11); `site_check.py --built` ok.

**Full gate: `bash scripts/check-all.sh` → `All enabled checks passed.` (EXIT=0, `/tmp/gate-item-m2.log`), on the exact tree that follows this commit.**

## M3 record (2026-11-30)

Plan §3.2. Two pages, produced two different ways on purpose:

- **`start/tools` (generated)** — `scripts/site_gen.py` gains a `tools` generator that parses `crates/mint-cli/src/tools.rs` strictly (rust-shape-aware; any missing `ToolSpec`/`InstallOption` aborts with `Stop`) and emits the pages from the same table `mint setup` renders: required/optional groups with versions, pins and needed-by commands, every install route verbatim (label, prerequisite, commands, source), the non-standard-place section with per-shell PATH lines, the Rojo tolerance window, and the golden `setup-json.json` embedded verbatim as a ```json fence (generated pages are exempt from `site_snippets.py`, so the generator embeds it itself). The usage wording the page quotes (`MISSING —`, `UNUSABLE —`, `Every tool Mint uses is present.`, `Installing what is missing (`, `Tools in a non-standard place.` and the PATH lines' shells) is asserted to occur in `setup.rs` on every generator run — reworded source fails the generator rather than publish a lie. `site_gen.py --check` stays the drift check; `site_selftest.py` gains the case `gen tools: an install route changes in tools.rs` (tools.rs + setup.rs + the golden file added to the copied tree; I18N-only run green). The page also carries a "A run, stage by stage" section with the three status-line shapes shown with variable parts in angle brackets, explicitly named as such.
- **`start/init` (hand-written)** — from `crates/mint-cli/src/scaffold.rs` and `cli.rs`, every behavioural claim traceable: files written, both questions in order, `[y/N]` default-No, flags (`--packages none|wally`/`--manual-packages`/`--no-prompt`), the 15 s `wally init` timeout with all four outcomes, non-terminal defaults, byte-for-byte classic layout, cancellation leaving nothing behind, exit codes 0/2/3. Example outputs are real stand-in-`wally` runs, labelled as such. No firstrun-checked command block (the walk at first-project remains the tested path); the two pages link each other.
- Sidebar/nav gain both pages (Thai `navLabels` in the glossary); Thai stubs generated (`untranslated` / `reference`); `th/start/index.md` and `th/start/first-project.md` updated line-for-line for the English edits (the Rojo/luau-lsp section now defers to the generated page; one sentence links the two new pages) and re-stamped (`reviewed: false`); `docs/SITE_THAI_REVIEW.md` records both. `start/index.md` no longer hand-copies install routes — it links the generated page.

Also fixed this milestone: the tools-page golden JSON section first shipped as a `text file=…` excerpt fence, which `site_snippets.py` never checks on a generated page (dead syntax) — replaced by the inline embed. `site_selftest.py`'s copied tree was missing `setup.rs` and `tests/golden/setup-json.json`, which the tools generator needs; both added. `site_gen.py --only tools` passes; the gate shows 63 mutations (was 62).

**Full gate: `bash scripts/check-all.sh` → `All enabled checks passed.` (EXIT=0, `/tmp/gate-item-m3.log`), on the exact tree that follows this commit.** `site_check.py --built`: 83 English / 83 Thai pages, 15136 links, 2242 anchors; `site_i18n.py --check` exit 0 (remaining reports are pre-existing).

## M5 record (2026-11-30)

Plan §3.5. The runtime API reference now documents every public item one by one, and the examples are enforced, not aspirational:

- **Descriptions with parameters, returns and examples.** `site/data/runtime-api.json`'s `symbols` are objects now: `text`, `parameters`, `returns`, `exampleLang` (`mint`/`luau`), `exampleMeta` and `example` (plus optional `notes`). `scripts/site_gen.py` renders each documented export as signature, description, **Parameters**, **Returns**, **Example** and optional **Notes**, and **fails** when any of the four required fields is missing or an example carries no usable mode (a `mint` example without a `check`/`error`/`fragment` mode; a `luau` example whose mode is neither `run` nor `hand`). The index page gains a computed **Coverage** section.
- **The examples are checked.** The snippet harness (`scripts/site_snippets.py`) no longer exempts generated pages wholesale: a block in a `generatedBy` page that *carries a mode* is compiled exactly like a hand-written page (mode-less blocks in generated pages stay exempt — they are proved by `site_gen.py --check`). New `luau` mode `run`: the block is written to a temporary file in the repository root and executed by Lune (`lune run`), exit 0 required. The gate compiles the 26 `mint` examples and runs the 5 Lune examples on every run.
- **Coverage: 36 of 36 documented symbols.** 26 examples are `mint` files built by the harness (Timer 2, Spring 2, TweenHelper 1, Object 6, Mint 4, Net 3, Input 7, ComponentService 1); 5 are Lune-run (TableUtil's five, `require("./runtime/TableUtil")`); 5 are hand-written Luau (Replication's five: the module is not reachable by name from `.mint` source and loading it needs a fake service tree, so those examples show the call shape for debug wiring, are marked `hand` and are not executed — behaviour is covered by `tests/runtime/`). The index prints the counts, totalled from the JSON, not typed by hand.
- **Notes where the limits bite (D109–D119 were the relevant range).** The Replication page carries a module-level block: `@replicated(chunk = N)` is accepted but **not enforced** — the sender uses the project-wide `replicationSnapshotChunk` (D114); estimated bytes are **not** wire bytes (the numbers are recorded); rate windows use `time()` in Roblox and `os.clock` in headless runs, whose per-second figures say nothing about Studio; and one repo record is quoted with its source — Round 4 Studio, Windows, release, 40 synthetic enemies, ≈155.94 ops/s and an estimated ≈6,237 bytes/s — labelled as one machine, one short window, not a budget (recorded in `docs/PROGRESS.md` Round 4). Per-function notes cover the idempotency of `Object.Destroy`, the release-before-unbind pairing of Input, the debug-only leak list, the MINT0730 hint on `AddTag`, and the flush/resetReport semantics.
- **TableUtil's page no longer discourages use.** Its old text told readers to use `table.clone`/`table.freeze` directly; the module is now documented like any other, with the honest boundary stated: usable from Luau code in the project, not from `.mint` source (`MINT0320`).
- **Selftest: 63 → 69 mutations**, each one made to fail its check: `gen runtime: a documented symbol loses its example` ("has no example"), `… loses its parameters`, `… loses its returns`, `… a mint example without a mode`, plus two snippet mutations proving the examples themselves are gated: a `mint check` example appended to the generated timer page that does not compile, and a `luau run` block asserting false. The pre-existing runtime cases still fail as before (59 → the runtime prefix now covers 11 cases).
- Built/checks: `site_gen.py --check` 28 pages current; `site_snippets.py --check` clean (84 pages + README; 140 check, 5 run, 8 hand); `site_i18n.py --check` exit 0 (remaining reports are pre-existing); `site_check.py --sources` ok (168 files); `vitepress build` green (84 English / 84 Thai pages; 15769 links; 2472 anchors); `site_check.py --built` ok.

**Full gate: `bash scripts/check-all.sh` → `All enabled checks passed.` (EXIT=0, `/tmp/gate-item-m5.log`), on the exact tree that follows this commit.**

## M4 record (2026-11-30)

Plan §3.3, §3.4. Two reference pages, both hand-written (nothing generates content), every claim sourced and every code block harness-checked:

- **`reference/services.md` (Roblox services)** — what a `service` declaration is, the one-name and block forms (trailing comma, comments and the empty block verified to compile), which names are accepted and how Mint decides (the 344-name `data/sides.json`, an API-dump snapshot from 2026-10-27, read at compile time by `sides.rs`; 335 shared, 5 server-only, 4 client-only; only 6 Studio-verified lookups, labelled as such), the side rules with the exact `MINT0901`/`MINT0902`/`MINT0311` diagnostics as harness-checked `mint error=` + `text diagnostic=` pairs, the probable `MINT0320` unknown-name case with its possible-causes list, services vs packages, how completion behaves (D193, labelled as protocol-test-covered, not editor-verified), and an honest verified/not-verified section. Linked from the guide index (one bullet), the language reference headers row, the keywords page, and the sidebar/nav (Thai `navLabel` "service ของ Roblox"). The English title is "Roblox services" to avoid a Thai-stub title collision with the generated runtime `Services` module page (both want the title "Services"; nav labels are keyed by title).
- **`reference/keywords.md` (rewritten)** — from a generated list into a hand-written reference: one `### \`word\` {#anchor}` per word with a one-paragraph explanation, a short harness-checked example (73 blocks on the page: 40 `check`, 33 `fragment`; the one `no-check` is `package`, with its reason) and a link to the teaching page where one exists (the Luau group defers depth to Coming from Luau). New gate check `scripts/site_keywords_check.py`: every word of `data/keywords.json` must have a section; the page may document nothing else; prints `63 of 63 keywords documented`. Wired into `check-site.sh`; selftest gains the two mutation cases (`keywords: a keyword is added to the shared list` — fails "no section for `brandnew`"; `keywords: the page documents a word that is not a keyword` — fails "documents `fleeb`"). The keywords generator is removed from `site_gen.py` (and its `keywordGroups` prose from `site/data/reference.json`); the two old `gen keywords` selftest cases are gone; the page links the teaching pages.
- **Language-reference honesty fix:** the claim "`match` tests an enum, a boolean, `nil` or a literal" was wrong — the compiler rejects any case arm that is not a qualified enum member (`MINT0811`, verified in `body/prepass.rs` and by a live build). The sentence now states the real rule. The `@replicated` keyword-description is worded from the facade fact. `site/snippets.py` needed no change; `language.md` is a Thai stub, so nothing of the Thai tree needed an edit for it.
- Thai: `th/guide/index.md` gained one Thai bullet and was re-stamped (`reviewed: false`, re-read pending). Both new pages are Thai stubs (`untranslated`); the keywords stub switched from `generated: reference` to `untranslated`. `docs/SITE_THAI_REVIEW.md` records both; M7 owns mirrors.
- `site_check.py --built`: 84 English / 84 Thai pages, 15745 internal links, 2468 anchors; heading-anchor parity ok; sources ok (168 Markdown files); `site_gen.py --check` 28 pages current.

Also found and fixed while probing: the docs claimed `match` over booleans compiles (it does not; arms are enum members), and the first draft of this milestone titled the services page "Services" — the Thai stub for it then silently retitled the unrelated runtime `Services` module stub to the new Thai nav label; caught by reading the `git diff` of `th/reference/runtime/services.md` before commit and fixed by retitling.

**Full gate: `bash scripts/check-all.sh` → `All enabled checks passed.` (EXIT=0, `/tmp/gate-item-m4.log`), on the exact tree that follows this commit.**

## Round 14 closeout (2026-12-04)

Round 14 is landed end to end on this branch. Merging is the owner's act (merge commit; never squash or rebase — the Zed extension names the grammar by commit). Nothing in this round is owner-verified; every owner check below is listed, not performed.

### Status table per milestone

| Item | What | Commit | Proof |
|---|---|---|---|
| M0 | merge verification + inventory (`docs/ROUND14_INVENTORY.md`) | `2887270` | Round 13 merge confirmed on `origin/main` (two parents); grammar rev `8c1e258f` reachable; CI on `main` read from real output (merge: 5/5 green; plan-only head `9322e00`: Docs/Catalog/Zed/Ubuntu green, accepted Windows red only) |
| M1 | `mint packages sync` data-loss guard (D197) | `86c257c` | gate EXIT=0 (`/tmp/gate-item-m1.log`); 12 unit + 11 fake-wally end-to-end tests; help text/CLI ref regenerated |
| M2 | packages documentation (D198) | `86b66f6` | gate EXIT=0 (`/tmp/gate-item-m2.log`); 4 new pages; `examples/packages` built in checks; 3 warning boxes; Thai stubs |
| M3 | `mint init` + installer pages (D199) | `21e2a7c` | gate EXIT=0 (`/tmp/gate-item-m3.log`); tools page generated from `tools.rs` with drift check; init page hand-written from source; Thai stubs |
| M4 | services page + keyword reference (D200) | `f364031` | gate EXIT=0 (`/tmp/gate-item-m4.log`); `site_keywords_check.py` prints 63 of 63; services page sourced from `data/sides.json` (344 names; 6 Studio-verified, labelled) |
| M5 | API reference, examples checked (D201) | `d6bcbb4` | gate EXIT=0 (`/tmp/gate-item-m5.log`); 36 documented symbols each with signature/description/parameters/returns/example; 26 mint-built, 5 Lune-run, 5 hand (labelled) |
| M6 | checks, navigation, verified page (D202) | `5b05f9d` | gate EXIT=0 (`/tmp/gate-item-m6.log`); AI notice on every page (B9); runtime `internalReason` enforced; coverage "36 of 131" computed; Lune v0.11.1 pinned in the Docs site CI job |
| M7 | Thai mirrors (D203) | `6a74a8e` | gate EXIT=0 (`/tmp/gate-item-m7.log`); i18n check 57 translated / 0 not / 0 stale; `reviewed: false`; `limits.md` match-arm honesty fix (EN+TH) |

### M0 inventory summary

At round start: 63 keywords with list-only stubs (0 explained, 0 examples); no services page; no API reference (runtime surface present but undocumented: 36 public symbols with **0 examples**); packages/Wally/`mint init`/`mint setup` scattered with false sentences; 29 stubs. Sources of the inventory: `docs/ROUND14_INVENTORY.md` (file-referenced). The M0 production-method decision (generated vs hand-written, with a completeness check for the latter) is recorded at the top of that file and in D198–D201.

### The code change and its tests (M1, the only behaviour change)

`mint packages sync` no longer runs `wally install` silently when `mint-packages.json` holds a `manual` entry whose `$path` sits inside `Packages`, `ServerPackages` or `DevPackages` (the MINT1608 case). Interactive: warn + ask `[y/N]` (default No); non-terminal: warn and skip; `--no-install`/`--check` unchanged; exit codes unchanged. Tests: 12 unit + 11 fake-wally end-to-end; full gate green. Help text and the generated CLI reference regenerated (D197, D196 boundary respected).

### Pages added or rewritten

New: `concepts/packages`, `guide/packages-with-wally`, `guide/packages-by-hand`, `reference/packages`, `start/init`, `start/tools` (generated), `reference/services`, `reference/keywords` (rewritten from a generated list into a hand-written explained reference), `reference/runtime/*` (regenerated; every documented symbol restructured to signature/description/Parameters/Returns/Example/Notes), runtime index (computed coverage + internalReason allowlist), `project/verification` (Round 13 sitting + packages row), `README.md` (regenerated table), Thai mirrors of all ten hand-written Round 14 pages. Rewritten: `reference/language.md` (false `match` claim fixed — M4 and again in M7 for `project/limits.md`), `guide/use-luau-or-packages.md` (links the new guides), `examples/packages/README.md`, `th/guide/index.md`, `th/start/index.md`, `th/start/first-project.md`, `th/guide/use-luau-or-packages.md`. `reference/packages.md` links the generated CLI reference and is never duplicated.

### Checks added (each with a selftest mutation)

- `scripts/site_keywords_check.py` — keyword list ↔ page section both directions; prints `63 of 63`; two mutations.
- Snippet harness: generated pages with mode-bearing blocks are now compiled; new `luau run` mode executes blocks under Lune; runtime examples are gated (build or run); selftest 63 → 71 mutations in total.
- `site_gen.py`: documented runtime symbols must carry text/parameters/returns/example (four new mutation cases); `internalReason` mandatory when `internal` is non-empty (mutation); tools generator with source-occurrence assertions + `gen tools:` mutation.
- B9 AI-notice check strengthened from two home pages to **every** built page (404 exempt); mutation added.
- Wired in: `site_keywords_check.py` and all of the above into `scripts/check-site.sh` / `check-all.sh`.

### Coverage numbers

- Keywords: **63 of 63** explained, each with a harness-checked example (printing `63 of 63 keywords documented`).
- Runtime API: **36 of 131 exported symbols documented** (26 mint-built examples, 5 Lune-run, 5 hand-written/labelled, not executed). The remaining 95 are listed with signatures only in the explicit `internal` allowlist, with the enforced `internalReason`; page shows the count.
- Thai: **57 pages translated, 0 not translated, 0 stale**; 27 reference pages kept in English; 19 unreviewed (none reviewed this round; the ten new mirrors start `reviewed: false`).
- Built site: 84 English + 84 Thai pages; 15770 internal links, 2474 anchors; heading-anchor parity; AI notice on every page.

### Cuts, with reasons

- **Command-output auto-comparer** (plan §4 "if feasible, else log"): cut, logged in D202 — no output-block re-run/compare harness exists in the repo; building one is a new tool, not a docs change. Every output block in this round's pages is either a real run in this sandbox (labelled) or labelled "not run here".
- **`examples/packages` in CI**: not wired in; `check-examples.sh` needs rojo and luau-lsp, which CI's Docs site job does not have; installing them is beyond what CI already provides (the plan's bar). Not claimed as CI. The example is built by the gate (and locally) instead. See D202.
- **Thai depth first if short of budget**: not needed — the mirrors were done in full, including the two large reference mirrors. No other cuts. M1, the three warning boxes, the drift checks and the completeness checks all landed.

### What could not be verified (in this sandbox)

Real Wally (registry, publishing, `wally install` behaviour against the live service), Rojo against a real Studio session, luau-lsp against a real editor, Roblox Studio itself, Thai readers (no native-speaker review of any mirror), `cargo install --path crates/mint-cli --locked` (owner step), and the fake-wally guard test at a real terminal. CI on the final head is real and green (below) but is not the owner's gate re-run.

### Real CI state of the final head (`793b801`)

Run `47215006635` (this branch, PR #4, the CI-record commit — docs only): **all five jobs success** — Rust (ubuntu-latest), Rust (windows-latest) [the accepted red did not recur], Docs site, Catalog and extension, Zed extension. The two earlier docs-only heads were also green: `278e90a` (run `47212140425`, 5/5) and `6a74a8e` (content head, run `47208937843`, 5/5). The earlier Docs site failure (`47188215625`, run of the M5 head) is fixed by the Lune v0.11.1 install step shipped in M6 (`5b05f9d`); the fix was confirmed green on the M6 head (`47201957525`, 5/5), on the M7 head, on `278e90a` and on this head.

### Owner checks (R14-01..R14-07, plan §7 — listed, not performed)

1. `cargo install --path crates/mint-cli --locked`, then the gate with the log redirect, then the checks below.
2. In a throwaway directory with real Wally: hand-made package in `Packages/`, manual entry in `mint-packages.json`; `mint packages sync` at a terminal must warn and ask (default No); non-interactively (`< /dev/null`) it must skip the install and warn.
3. Follow the new Wally guide from scratch without AI help; note every place you got stuck.
4. Read the three warning boxes (concept, both guides, sync reference): unmissable and correct?
5. Read the install page next to `mint setup` output on your machine; try the PATH instructions for your shell.
6. Browse the keyword reference, services page and API reference; check search finds them; spot-check five API examples by running them.
7. Check the "what is verified" page against what you actually verified.

### Questions for the owner

Only genuine ones: none blocking. One judgement call to confirm at merge: the `limits.md` claim was wrong in both locales and was fixed in M7 (one sentence) — if you want that fix split out, say so.

## Round 14 owner verification (2026-11-30, owner's machine, real Wally 0.3.2, after `cargo install`)

The owner installed this branch with `cargo install` on their machine and ran the full gate plus the real-Wally `0.3.2` sync checks. The full gate passed, and all nine sync checks passed:

1. **New dependency (`knit`) in `wally.toml` with no `Packages` folder — pass.** `mint packages sync` ran `wally install` first, then wrote `mint-packages.json`; no `MINT1602`; `mint check` passed.
2. **Running `mint packages sync` again — pass.** Ran `wally install` again without asking.
3. **Unrecognised hand-made file in `Packages/` with no entry in `mint-packages.json` — pass.** Reported; `"run wally install anyway? [y/N]"` defaulted to No and the file survived; non-terminal: printed the warning, skipped the install, and the file survived.
4. **With a `manual` entry in `mint-packages.json` for that file — pass.** The same file was listed with the `"declared as a manual package"` label, sorted first.
5. **`mint packages` and `mint doctor` — pass.** Both showed the same findings without prompting.
6. **Stale link file of a removed dependency — pass.** Reported as not recognised with the explanatory wording.
7. **`--no-install` and `--check` — pass.** Behaved as specified.
8. **Clean projects and projects without `wally.toml` — pass.** Not prompted and ran nothing.
9. **Answering `y` in a throwaway project — pass.** Ran the install and the file was removed, as the warning says.

**Not yet reviewed by the owner:** the web pages (`R14-03` to `R14-07`); they are checked after the merge and fixed in later docs commits if needed. Thai mirrors stay `reviewed: false`.

# Round 13 — package support (Wally first, replaceable) and the read-only tool check (`mint setup`)

**Branch:** `arena/4281b7ae-mint` (new branch from the latest `main`; new PR at the end; do not touch `main`; never merge — the owner re-runs the gate on their machine and merges with a merge commit).
**Resume point:** Round 13 owner verification is complete (owner's machine, after `cargo install` of this branch; the gate was EXIT=0 and all eight manual checks passed — see "Round 13 owner verification" below). The owner explicitly authorized merging PR #3 on 2026-12-03 — the one exception to the earlier do-not-merge rule, valid only for PR #3, with a merge commit. This commit records the verification; the merge follows it. Round 14 does not start; `docs/ROUND14_INPUTS.md` holds its inputs.

Plan: `docs/MINT_ROUND13_PLAN.md` (on branch from `main` @ `fee3a3c` "Add Round 13 plan"). Rules: `docs/MINT_IMPLEMENTATION_PLAN.md` §0, `docs/MINT_ROUND3_PLAN.md` §0.2. Code round: Round 11 characterization tests are the compatibility guard; the accepted red CI job is `Rust (windows-latest)` / `strict_luaurc` / `watch_brings_the_file_back_on_the_next_rebuild` — do not touch that test; any other Windows failure is new.

Known sandbox facts (2026-12-01, logged honestly): crates.io unreachable (offline Git-source vendor activated via `MINT_SANDBOX_OFFLINE=1`, tools at pinned-or-fallback versions: rust 1.97.0 marked fallback, luau-lsp 1.70.1, lune 0.10.5, rojo 7.7.0); GitHub/npm/PyPI reachable; Wally binary/registry unreachable — fixtures are hand-made; real Wally is the owner's check.

## Round 13, M4 (2026-12-01)

Built after a mid-round sandbox restore that reverted the tree to the last pushed commit (`b40a19f`, then the M4 files were re-applied from a manual backup and verified; nothing was salvaged file-by-file and nothing of the pre-restore tree was assumed beyond the four M4 files). What landed (`1f1a5ee`):

- `crates/mint-cli/src/packages.rs` — `mint packages` (read-only; missing file is not an error; every strict-reader problem printed as MINT1601/MINT1602; exit 0/1/2) and `mint packages sync` (adds what the detected manager wants; keeps developer-edited and stale entries; stale removal only with `--remove-stale`, and never without a detected manifest; `--check` writes nothing and exits 1 when behind; atomic write; exit 0/1/2).
- `crates/mint-cli/src/cli.rs`, `main.rs` — the two commands in the help table (`packages sync` is a two-word entry looked up as-is), dispatch for the two-word form in the three places that name commands.
- `crates/mint-cli/tests/packages_cli.rs` — 24 cases, real binary, temp dirs, hand-made Wally link files; `crates/mint-cli/tests/cli_help.rs` — COMMANDS extended.
- `site/data/reference.json`, `site/pages/reference/cli.md` (regenerated), `scripts/site_gen.py` (two-word command-name parsing; anchor with `-`), `README.md` (command list + paragraph), `docs/DECISIONS.md` (D185; D180 table unchanged — `--check` behind is findings code 1).

**Full gate not run in this sandbox** (no network for the toolchain steps; `bash scripts/check-all.sh` has not been executed on this tree — the last green gate was Round 12). The individual checks that do run here passed: `cargo build -p mint-cli`, `cargo test -p mint-cli --test packages_cli --test cli_help --test cli_characterization` (24 + 15 + 10), and `python3 scripts/site_gen.py --only cli --check`. CI on the branch is the gate record.

Two defects fixed this milestone: the `--check` header line was missing (prints before the action lines); diagnostics and trailing notes glued onto one line (two `eprint!` → `eprintln!`). One defect fixed in the tests: the missing-`from` fixture, which the strict reader correctly rejected with MINT1601. One real code defect fixed: `--remove-stale` without a manifest now prints the refusal note (the requested flag was ANDed away before the note's reader saw it).

**Owner's checks (plan §6):** R13-03/R13-03a unchanged from M3; R13-06 (real Wally) still the owner's; nothing new.

## Round 13, M5 (2026-12-02)

Built `mint setup` (plan §3): read-only tool check, no project arguments, `--message-format human|json`. Required: `luau-lsp`, `rojo`; optional: `rustc`, `cargo`, `rokit`, `wally`, `lune` — the inventory comes from `Command::new` over `crates/` plus PACKAGES_SPIKE §P4 and the repo docs (lune is what runs `mint build --target lune` output; Mint never starts it). All install instructions are embedded from official docs fetched 2026-12-01/12-02 with sources named and a not-run-here label; routes with prerequisites (Rokit, cargo) print only when the prerequisite was found, otherwise they name it and point at its section. No new override mechanism; existing overrides (`mint.config` `analyzer`, the LSP `rojo` server option, PATH) are explained with per-shell PATH lines (bash, zsh, fish, PowerShell; bash line labelled as unlabelled-manual).

- New: `crates/mint-cli/src/tools.rs` (PATH lookup incl. PATHEXT, 5s `--version` probe, pin comparison) and `crates/mint-cli/src/setup.rs` (human + versioned JSON rendering; pure, unit-tested; golden file `tests/golden/setup-json.json`).
- `mint doctor`: reuses the module, keeps pins and exit-2 contract, gains exactly one line (pointer to `mint setup`). `mint packages`: one conditional note line in the no-manifest path.
- Exit codes: D180 table, unchanged — 0 all required found; 1 a required tool missing or unusable; 2 wrong usage; 3 internal. Version mismatch is a note, never a failure (D186).
- Help table entry, `cli_help.rs` COMMANDS extended; 9 integration tests + 5 unit tests; site CLI reference regenerated; README updated; DECISIONS D186.

**CI note for the record:** the M4 push broke only the `Format` jobs (my unformatted M4 files — `cargo fmt --all` fixed, nothing else failed; Docs site green on `b02a278`). The full gate has not been run in this sandbox; CI on the branch is the record.

## Round 13 follow-up, item 0 (2026-12-02): the gate never uses a PATH `mint`

The owner's first gate run on this branch failed with `MINT0101`/`MINT0102` at `package` and on the block form; the tree compiles — the gate had silently used a Round 11 `mint` from PATH. Fix (D187): one resolver for the shell checks (`scripts/mint-bin.sh`: explicit `MINT_BIN`/`MINT` honoured and announced, else the tree binary built first with `cargo build --bin mint`, else exit 2 naming the stale PATH `mint` with its path and version), one for the Python checks (`scripts/mint_bin.py`, same policy; `site_lib`, `zed_check`, `mint-snapshot`, `zed-sitting` all resolve through it now — before, `zed_check` preferred PATH over the tree build, `mint-snapshot` fell back to a bare `"mint"`, and `site_lib`/`zed-sitting` used PATH). New self-test `scripts/check-mint-bin.sh` plants a fake stale `mint` first on PATH and proves the resolvers ignore it, refuse a non-executable override, and name the stale binary in the missing-workspace report; it runs from `scripts/check-all.sh` before the toolchain step, and two mutation controls were run and restored (PATH-first Python resolver -> the test fails; PATH-first bash resolver -> the test fails). 36 shell scripts converted; `check-slice.sh` also loses a relative `target/` fallback latent bug. `COMPILER_REJECTS` and `compiler-rejects.json` untouched.

**Full gate (sandbox, with a stale `mint` planted on PATH present in the environment): see the gate log; CI on the branch is the record.**

## Round 13 — M6 and round closeout (2026-12-02)

**The full gate ran and passed in this sandbox** on the final tree (the M6 commit): `bash scripts/check-all.sh` → `All enabled checks passed.` Every step: `cargo fmt --check`, `clippy --workspace --all-targets -D warnings`, `cargo test --workspace` (all suites, including the new `mint-cli` bins/tests), `gen-data.py` + `gen-errors.py --check`, `check-panic-allowlist.py --check` (108 invariant sites), the docs-site check (`site_gen --check`, snippets, first-run, `site_i18n --check`, `site_check --sources`, the vitepress build, `site_check --built`, the self-test), every `check-r*` script, the examples, the session gate, and `measure-analyzer.sh`. Sandbox caveats stay exactly as recorded: Rust 1.97.0 (marked fallback in `tools/.binary-fallback.json`), lune 0.10.5 / rojo 7.7.0 (requested 0.11.1 / 7.7.1), the Git-source vendor tree, pinned luau-lsp 1.70.1, offline Wally registry. Round 13 gates to this date: last green gate was Round 12; this is the first full pass recorded for Round 13's tree.

M6 items landed:

- **Clippy blocker fixed** (`packages_cli.rs`: `mut self` no longer needed after the builder change — the M5-head CI failure at `Clippy`, all jobs).
- **Generated references**: `site/pages/reference/cli.md` documents `mint setup` and its `--message-format` flag (added in M5); `mint packages` pages regenerated in M4; `site_gen --check` green at this tree.
- **False-sentence fixes (minimal)**: `site/pages/start/index.md` (install/check section now names `mint setup`; Thai counterpart translated and re-stamped); `site/pages/guide/use-luau-or-packages.md` ("Mint has no package manager integration" → the sentence now names `mint packages` / `mint packages sync` and links the CLI reference; Thai counterpart likewise); `README.md` requirements block lists `mint setup`. No other false sentences introduced this round; no prose rewrites (Round 14 owns those).
- **D180 extended, minimally**: the per-command exit-code sentence now lists `packages` 0/1/2, `packages sync` 0/1/2, `setup` 0/1/2 (`1` = findings). The table itself (0/1/2/3) is unchanged; D185/D186 carry the details.
- **PROGRESS/DECISIONS complete**: D185 (M4), D186 (M5); D180 noted; this closeout.

**CI history of this branch (in order)**: `b40a19f` 5/5 green → M4 (`1f1a5ee`, cancelled by a superseding push; its Rust jobs showed the rustfmt failure) → `b02a278` (Docs site green; Rust jobs failed on `Format` only) → M5 (`0ef5283` + fmt follow-up `493e664`; Docs site and Catalog/Zed green; Rust jobs failed on `Clippy` only) → M6 (`e399e00`: Docs site, Catalog/extension, Zed extension green; ubuntu Clippy green; windows-latest failed on `Clippy` only — a dead-code binding in the cfg(unix)-only fake-PATH test helper, found by inspection because the job log is unreachable from the sandbox; fixed in `5afabe6`) → `5afabe6`: **all five jobs green** (Rust ubuntu and windows, Docs site, Catalog and extension, Zed extension). The full gate (`bash scripts/check-all.sh`) passed in this sandbox on the M6 tree before the `5afabe6` change, which is a no-op on unix; Clippy and the two affected test suites were re-run green after it. Windows `packages_cli`/TMPDIR cause stays unproven as reported (test-side only, labelled); the accepted red job note no longer applies to any current failure — everything currently red was fixed and is green.

## Round 13 — closeout (2026-12-02)

**Summary by milestone.**
- **M0** Spike → `docs/PACKAGES_SPIKE.md`, D183: mapping file `mint-packages.json` (never npm's `package.json`), `package` keyword (not `service`), entry model (`$path`/`source`/`from`/realm/`dev`), sync spec (adds only, never overwrites, stale kept unless `--remove-stale`, `--check` writes nothing). Wally verified by source-read only; registry/API unreachable; fixtures hand-made, labelled.
- **M1** Characterization + fixtures (`tests/fixtures/packages/`): sync scenario fixtures from the source-read manifest/install layout; `mint-packages.json` reader behaviour pinned.
- **M2** Package model in `mint-core`: mapping reader/writer (strict, located errors; atomic write; sorted keys), `wally.toml` reader (hand-written, strict, no execution), `plan_sync` scenarios 1–10 from spike §2.4. Diagnostics MINT1601/1602/1603.
- **M3** Language integration: `package` declaration (one-name and block form; empty block declares nothing), codegen to `local <Alias> = require(...)`, `MINT1604/1605/1606`, grammar + Zed + legacy VS Code syntax + LSP completion, `examples/packages/`, errors catalog 134 codes, D184.
- **M4** `mint packages` (read-only list) and `mint packages sync` (the only writer; `--check`; `--remove-stale`), D185; help via the command table; site CLI reference regenerated; 24 integration tests.
- **M5** `mint setup` (read-only tool check; required/optional grouping; official-docs install instructions with sources and not-run-here labels; per-shell PATH guidance; versioned JSON shape + golden file) + shared detection module (`crates/mint-cli/src/tools.rs`) reused by doctor and packages; doctor gained one pointer line; packages one conditional note; D186.
- **M6** Consistency (this section): gate green locally on the final tree; generated references current; D180 per-command list extended; false-sentence fixes; PROGRESS/DECISIONS complete.

**Design as built.** `mint-packages.json` at the project root; one object, alias → `{ "$path", "source": "manual"|"wally", "from"?, "realm"? ("shared"|"server"), "dev"? }`; tool-written, human-editable, no comments, atomic rename; reads only by the build and the packages commands; written only by `mint packages sync` (D183, D185). Keyword: `package` (one-name and block form); `service` output byte-identical. Wally is the first `PackageSource`; the boundary is manager-agnostic. Errors: MINT1601 (invalid mapping), MINT1602 (missing path; "possible", never a fixed cause), MINT1603 (reserved), MINT1604 (alias is a class name), MINT1605 (declared package not in mapping; fix names `mint packages sync`), MINT1606 (server-realm package from client/shared).

**Exit codes added**: none beyond the D180 table (0/1/2/3). `packages`, `packages sync`, `setup` all use findings code 1 (D185, D186); D180's per-command sentence was extended to say so.

**Compatibility evidence.** Round 11 characterization tests green throughout; `service` codegen byte-identical (M3 ran the full suite on the combined tree); doctor keeps its pins and exit-2 contract (one pointer line added); `mint lsp` untouched on stdout; NO_COLOR and the help standard hold; site CLI page regenerated from the binary, so help and docs cannot drift.

**Tool list with sources.** Required: `luau-lsp` (check/lsp/doctor; GitHub Releases via JohnnyMorganz/luau-lsp README + Releases API, fetched 2026-12-01/02; pinned 1.70.1 by doctor), `rojo` (check/lsp; rojo.space "Installation" doc, Rokit route/crates.io/GitHub Releases; pinned 7.7.1 by doctor). Optional: `rustc` + `cargo` (build Mint from source; rustup via the Rustup user guide in `rust-lang/rustup.rs`, github fetched; the blocked `www.rust-lang.org` install page is named but was not fetched), `rokit` (Roblox toolchain manager; rojo-rbx/rokit README — install scripts for macOS/Linux/Windows PowerShell, `cargo install rokit --locked` route), `wally` (install/publish; UpliftGames/wally README — Rokit preferred per the README, GitHub Releases, source route with Rust 1.98.1+), `lune` (runs `mint build --target lune` output; lune-org.github.io installation page — Rokit preferred, GitHub Releases, Homebrew/APT community routes not shown, crates.io route shown). Every embedded instruction carries its source and a not-run-here label; routes needing Rokit or cargo print only when the prerequisite is found, otherwise the base installer is named instead (D186).

**What could not be verified.** Real Wally (registry, binary, install semantics) — the sandbox could not reach `api.wally.run` or the release assets; everything Wally is from source-read and hand-made fixtures. `mint doctor`'s rojo pin (tools/ carries 7.7.0, pin 7.7.1) — pre-existing, owner-approved fallback set. Windows: the `packages_cli`/`CARGO_TARGET_TMPDIR` test failure's cause is unproven (test-side fix accepted as reported). Real luau-lsp hover/completion on packages, Zed sitting with the `package` form, Roblox Studio runs — owner's. The full gate was run in this sandbox and passed on the final tree; the owner's machine is the authoritative re-run (§6.1).

**Deviations from the plan.** M4/M5/M6 were executed autonomously after the mid-round sandbox restore deleted the working tree to the last pushed commit (M4 files were re-applied from a verified backup; nothing was salvaged blindly). Windows CI red from an accepted, unproven-cause fix remains accepted as reported. The M4/M5 Rust jobs failed twice (Format, then Clippy) and were fixed promptly; no other failures. The round does not merge; PR #3 stays open.

**Owner checks remaining (plan §6):** R13-01 (gate on your machine + `cargo install`), R13-02 (real Wally end-to-end), R13-03 (mapping edits survive re-install; hand-made package), R13-03a (block form in Zed), R13-04 (unknown package / two-source alias / missing path semantics), R13-05 (server-only realm error), R13-06 (Zed hover/completion on a package member), R13-07 (`mint setup` on your machine, `env PATH=… mint setup` without tools, `NO_COLOR=1 mint setup | cat -v`), R13-08 (Zed starts `mint lsp` and highlights the block form).

**Questions for the owner.** (1) Merge PR #3 with a merge commit after your re-run of `bash scripts/check-all.sh`. (2) `docs/ERRORS.md` states MINT1605's fix names `mint packages sync` — the prose for that fix was written by this round (allowed: docs, not a rewrite). (3) The Thai pages for `start/index.md` and `use-luau-or-packages.md` were updated and re-stamped by the agent; a native read before the site deploys is welcome (they are marked `reviewed: false` like the rest). (4) `tools/.binary-fallback.json` stays until exact-version verification happens on your machine (D003/D048). (5) Whether to keep `mint doctor`'s rojo pin at 7.7.1 or move it to the fallback 7.7.0 you have actually exercised.

## Round 13 design change (2026-12-03) — items A–D (D194–D196)

**What this is.** The owner's design change of 2026-12-03, executed on top of the 2026-12-02 follow-up: what `mint init` offers and pre-creates, what `mint packages sync` is allowed to run, and what a manual package inside a Wally-managed folder reports. The owner delegated the remaining design details to the agent (nothing may break existing behaviour or contradict a recorded decision); the choices and their reasons are D194 (item A), D195 (item B) and D196 (item C). PR #3 stays open; merge is the owner.

**Item A — only `Packages` and `ManualPackages` (D194, `2d779ad`).** `ServerPackages` and `DevPackages` are read-only help everywhere: nothing Mint offers, maps, creates or pre-creates covers them. `[dev-dependencies]` are never synced (counted, one line, dropped before the engine; a manifest with only dev dependencies writes no mapping file). The folder names live once, in `packages/folders.rs` (`PACKAGES_DIR`, `SERVER_PACKAGES_DIR`, `DEV_PACKAGES_DIR`, `MANUAL_PACKAGES_DIR`, `WALLY_MANAGED_DIRS`). `mint doctor` prints the unmapped-folder note split in two (offered folders point at the sync offer; the others print read-only snippets Mint does not offer to write); the MINT0602 remedy and `mint packages` notes do the same. ManualPackages joined the Rojo-mapping offer table (parent `ReplicatedStorage`). **CI on `2d779ad`: all five jobs green** (Docs site, Catalog and extension, Zed extension, Rust ubuntu, Rust windows).

**Item B — `mint init` flags and MINT1608 (D195, `4954f34`).** `mint init [directory] [--packages none|wally] [--manual-packages] [--no-prompt]`. `--packages` is a closed choice enforced at parse time; `--manual-packages` requires `--packages` (a usage error, exit 2, before anything is created otherwise); `--no-prompt` asks nothing and unanswered questions take their defaults; flags pre-answer only what they name; no flags and no terminal ⇒ byte-for-byte the old behaviour. In a terminal the manager question stays (registry-driven); Wally chosen ⇒ `Packages` mapped automatically with no question; `Create a ManualPackages folder?` (default No) is the only package question. **MINT1608** (category `project`, stage `compile`, default `warn`, possible certainty): a `manual` entry whose `$path`'s first component is `Packages`, `ServerPackages` or `DevPackages` — the folders `wally install` deletes and recreates on every run. Warning everywhere (the build/check project stage alongside `validate_class_clash`; `mint packages` and `mint packages sync` as stderr notes; `mint doctor` as one counting line); the mapping file still loads; the build, `mint check` and the sync proceed; no exit code changes; the remedy (move to `ManualPackages/` and update `$path`) rides `notes`, never `fix` (D124). `data/errors.json` (no `fix` key), `data/lints.json`, the catalog Possible pin (`MINT0410`, `MINT0603`, `MINT1214`, `MINT1216`, `MINT1608`), the site error/lint references and a `round3_diagnostic_matrix` fixture (code, line, column) were added/regenerated. **CI on `4954f34`: Docs site, Catalog and extension, Zed extension and Rust ubuntu green; Rust windows fails only on the accepted `strict_luaurc.rs:212` red** (verified from the check-run annotations: `watch_brings_the_file_back_on_the_next_rebuild`).

**Item C — `mint packages sync` runs `wally install` LAST (D196, `80ce3da`).** After everything else the sync does, and only when the sync itself succeeded: `wally install` runs in the project root. Conditions: a `wally.toml` exists; the shared `tools::detect` finds a working `wally` (`--version` exits 0); `--check` was not passed (read-only in every sense); the new `--no-install` flag was not passed. Live output (piped, echoed line-wise as it arrives, captured in the same pass); stdin is NOT inherited; Ctrl-C reaches the child through the shared process group. Failure is warning-only: one warning names the exit status, says the mapping file is unaffected, and replays the install's full captured output; the sync's exit code is unchanged. A missing or unanswering `wally` is one `note:` naming `mint setup`. A failed sync never starts the install (the Rojo-offer rule; keeps the unreadable-manifest stdout contract). New `packages_cli` end-to-end cases with a private fake `wally` (never the network): install runs after the mapping exists; an exit-3 install is a warning with the full output and exit 0; `--check` never installs; `--no-install` never installs; a missing wally is a note and exit 0. **CI on `80ce3da`: Docs site, Catalog and extension, Zed extension and Rust ubuntu green; Rust windows fails only on the same accepted red** (verified from the annotations).

**Item D — docs, catalog and closeout (this section; D194–D196; addenda).** `docs/PROGRESS.md` (this section; the resume point above), DECISIONS D194–D196, the supersession addenda: `docs/MINT_ROUND13_PLAN.md` ("Not in this round: running `wally install`" — superseded by the design change; addendum added), `docs/PACKAGES_SPIKE.md` ("`wally` is not started by anything this round" — addendum added), the reference prose that said the manager is never run (README, `site/data/reference.json` → regenerated `reference/cli.md`, including the `packages sync` and `init` flag tables), and the **MINT1608** row in the errors catalog (115 catalog codes; `docs/ERRORS.md`, `docs/LINTS.md`, the site references — all regenerated and green). Earlier DECISIONS entries are left as written (history); D196 carries the **Supersedes** paragraph. `README.md`'s command list and packages prose name the install and `--no-install`.

**Verified facts (with the owner, 2026-12-02/03).**
- `wally install` deletes and recreates ALL THREE Wally-managed realm folders on every run (`UpliftGames/wally`, `src/installation.rs`, `InstallationContext::clean` → `remove_dir_all` over the `[dependencies]` / `[server-dependencies]` / `[dev-dependencies]` output folders, before recreating them) — anything hand-made under those folders is lost on the next install; the premise of MINT1608.
- Rojo (the pinned 7.7.0 fallback; requested 7.7.1): a project whose `$path` names a missing folder fails with `File $path: Packages` (exit 1); a `.gitkeep` inside the folder makes `rojo build` succeed — the D189 finding stands, and it is why mapped folders are pre-created with a `.gitkeep`.
- MINT1608's `possible` certainty is honest: Mint cannot see whether or when `wally install` runs; without a `wally.toml` the message says the risk applies only if Wally is ever run there.

**What could not be verified in this sandbox.**
- Real Wally (registry and release assets unreachable): the sync's install step is covered by a private fake `wally` and hand-made fixtures; a real `wally install` end to end is the owner's check.
- Interactive flows: scripted-input in-crate tests and pseudo-terminal runs only; no human at a terminal.
- Ctrl-C against the install: by design (shared process group), not automated.
- Tool versions: rust 1.97.0 (requested 1.99.1; marked fallback in `tools/.fallback.json`), lune 0.10.5 (requested 0.11.1), rojo 7.7.0 (requested 7.7.1); luau-lsp 1.70.1 exact; crates via the Git-source vendor tree (D003); Wally registry offline. `mint doctor`'s rojo pin stays 7.7.1 against a 7.7.0 fallback on this machine (pre-existing; the owner's machine is authoritative).
- `rustdoc` is absent from the offline Rust distribution — there are no doctests; `cargo test --workspace --lib --bins --tests` is what the gate runs.
- Windows: the accepted red `strict_luaurc.rs:212 watch_brings_the_file_back_on_the_next_rebuild` (Round 11; not to be touched) is the only failing check job on the item-B and item-C heads; everything else is green.

**Workspace-state incident (recorded honestly).** The working tree was found detached at stale `185018e` ("Merge pull request #2") while the Round 13 tree lived only on `origin/arena/4281b7ae-mint`. Every tracked file was hash-compared against the ref: the tree was the ref plus the item-B edits. The four `crates/mint-core/src/build/*` files were overwritten from the ref, discarding uncommitted local diffs that predated the packages build wiring (unrecoverable; justified by the ref being the round-13 source of truth — never repeated blind). The branch was then moved to the ref with a verified snapshot/restore of the 13 item-B files, and the toolchain was reinstalled from scratch (offline fallback) before any verification. Item B and item C were each committed on top of the ref and each went through the full gate before the push.

**Gate records.** Item B: `scripts/check-all.sh` → `All enabled checks passed.` (including the docs site and the vitepress build) — after fixing `cargo fmt`, one clippy `.then` → `.then_some`, the `cli.flags.init` site-reference entries the generator demands, and regenerating `docs/ERRORS.md`. Item C: same result on its tree. Item D (`302c69b`, docs-only): `scripts/check-all.sh` → `All enabled checks passed.`, and **all five CI jobs green** (Rust ubuntu, Rust windows, Docs site, Catalog and extension, Zed extension) — the only failing job anywhere in the design-change round was the accepted windows red on the item-B and item-C heads; this head passed even it (the `strict_luaurc` watch test is timing-dependent).

**Owner checks remaining (supersedes the older list where they overlap).**
1. Merge PR #3 (merge commit; never squash/rebase — `zed/extension.toml` names the grammar by commit).
2. `bash scripts/check-all.sh` on your machine (pinned toolchain; `tools/.binary-fallback.json` stays until exact-version verification happens there).
3. Real Wally end to end: throwaway project → real package in `wally.toml` → `mint packages sync` (mapping written, install runs last) → `mint build` → Rojo → Studio.
4. Interactive `mint init` at a real terminal: both manager answers, the `ManualPackages` question and its default, the `.gitkeep`, the `wally init` timeout path.
5. MINT1608 by hand: a hand-made package under `Packages/` (warning in `mint check`, `mint packages`, `mint packages sync`, `mint doctor` — nothing fails); move it to `ManualPackages/`; the warning is gone.
6. `mint packages sync --no-install` where packages are managed externally; `--check` stays side-effect free.
7. Ctrl-C against `wally install` if you want it proven by hand.


## Round 13 owner verification (2026-12-03, owner's machine, after `cargo install`)

The owner ran `bash scripts/check-all.sh` (EXIT=0) and the manual checks against the installed binary of this branch. All eight passed. The three observations are recorded with their items; each is turned into Round 14 inputs in `docs/ROUND14_INPUTS.md` — nothing here starts Round 14.

1. **`mint init` through the prompts, choosing wally and ManualPackages — passed.** `wally init` ran; `default.project.json` maps `Packages` and `ManualPackages`; no `Packages/.gitkeep` remained after the real `wally install`; the sync wrote the mapping and ran the real `wally install` last, with live output; `mint check` and `mint build` passed with no manual Rojo edit.
2. **`--no-install` and `--check` never run `wally install` — passed.** **Observation:** after a `--no-install` run, a later plain `mint packages sync` prints an error-style notice telling the owner to run `wally install` themselves. Not a defect to fix; it must be explained clearly in the docs. → `docs/ROUND14_INPUTS.md` (a)(1).
3. **`wally` missing from PATH — passed** (warning only, as specified).
4. **MINT1608 warning shown — passed. Observation (real data loss):** the package placed by hand in `Packages/` was deleted at once, and recreated empty, by the real `wally install` that the sync ran; the warning came but the file was already gone and unrecoverable. This is a defect in sync and becomes the first Round 14 code item, to implement first. → `docs/ROUND14_INPUTS.md` (a)(2) and (b).
5. **`ManualPackages` contents survive `wally install` and sync — passed.**
6. **Server dependency — passed** (`MINT0602` printed the read-only snippet). **Observation:** `ServerPackages` is never mapped by Mint; the user must write that mapping into `default.project.json` by hand; `mint packages` already says so. → `docs/ROUND14_INPUTS.md` (a)(3).
7. **Non-terminal `mint init` unchanged — passed.**
8. **Zed** (completion in both declaration forms, hover on a package member, highlighting, `mint lsp` start) **and Studio/Rojo — passed.**


## Milestones

## Milestones
- [x] M0 spikes P1–P6 → `docs/PACKAGES_SPIKE.md` + DECISIONS entry (D183; Wally binary/registry unreachable — facts from source + runs; keyword = separate `package`; file = `mint-packages.json`)
- [x] M1 characterization + fixtures
- [x] M2 package model, mapping file, Wally reader, `sync` + scenarios
- [x] M3 language integration (declaration forms, grammar/editors, diagnostics, example)
- [x] M4 `mint packages` / `mint packages sync` (+ `--check`, stale flag)
- [x] M5 `mint setup` (+ `--message-format json`)
- [x] M6 consistency (generated references, ZED.md counts, gates, closeout)

## M3 Language integration — DONE (gate result below)
- [x] Parser: one code path for `service` and `package` (`merge_blocks`); block form (names separated by commas, trailing comma, comments and blank lines anywhere, one name per line documented); empty block accepted and declares nothing (D183's open question resolved by decide-and-test); a name declared twice in one class (across forms, across lists, across the two keywords) is one `MINT0101` naming both sites; per-name spans kept for line-preserving output.
- [x] Code generation and build: each declared package emits one `local <Alias> = require(...)` line through the same path as class imports (line-preserving); the require target is the mapping entry's `$path` resolved through the Rojo-aware resolver (`script.Parent…` under one Rojo root, `game:GetService(...)` cross-root, the client `WaitForChild` setting honoured); a declared package with no entry in `mint-packages.json` stops the build before emission (`MINT1605`, similarity hints are facts, never applied); a server-realm package used from client or shared code is `MINT1606`; an alias colliding with a file-local binding is `MINT0311` (like an explicit service); `MINT1604` (alias is a class name) wired into the build. Empty one-line blocks (`package {}`) compile; a block whose contents are not names reports each token.
- [x] Diagnostics catalog: `MINT1605`/`MINT1606` added (134 codes); `data/errors.json`, `docs/ERRORS.md`, the site's errors reference regenerated/hand-synced; `round3_diagnostic_matrix` fixtures.
- [x] Grammar and editors: `tree-sitter-mint` grammar (package keyword, block form), generated legacy VS Code syntax via `data/keywords.json`, Zed `highlights.scm`, corpus (138 cases) and highlight expectations (301 assertions); the docs table in `docs/ZED.md` carries the checked counts. Grammar committed first, then `scripts/zed_check.py set-rev` and a `zed: grammar rev` commit, per `docs/ZED.md`; merges stay merge commits.
- [x] Language server: `package` is a header keyword in completion everywhere `service` is (own description); lines inside a `service {…}`/`package {…}` block are classified as header lines so member completions are not offered there; `package` allowed in the System-eligible header list and excluded from member completion; the `complete_properties` property test extended (a `package` finish arm allowing `MINT1605`, `BEGINNINGS` 37→39, expected labels) — green. Existing LSP behaviour otherwise unchanged.
- [x] Example: `examples/packages/` — a manual package (`Greeter`, `lib/`) and Wally-style fixture packages (`Promise` shared, `FastSpawn` server) hand-made from the Wally documentation; wired into `scripts/check-examples.sh`, which builds it in both solver modes like the other examples.
- [x] Docs: `docs/LANGUAGE.md` (package header, block form), `site/pages/reference/language.md` (headers table row, block form; the Thai page is an `@include`), keywords reference regenerated.
- [x] **Gate:** `bash scripts/check-all.sh` on the combined M1+M2+M3 tree (this run is also the M2 record; M2's standalone gate was never green-recorded). Everything before the docs-site step passed: fmt, clippy, the workspace test suite (including the `complete_properties` property test), data/errors/extension-grammar regeneration checks, the panic allowlist (108 sites, 8 assertions), the Zed checks 20/20 (rev = the grammar commit), the real-luau-lsp suites, the generated-data stability check, `check-slice`, `check-snapshot` (after the manifest was regenerated — it had no `examples/plugin` entries since the plan commit and none for the Round 13 fixtures/example; the regeneration was purely additive, which doubles as compatibility evidence), the Rojo/Lune/luau-lsp probes, the arena/Studio probes, and the extension (`npm ci`, tests, package). The run then failed at the docs-site step on `site/pages/reference/language.md:59`: my new `mint` fence lacked the mode the snippet harness requires. Fixed in this commit (the block form is now a checked `fragment`; the package example is `no-check` with the reason stated). The sandbox was rebuilt after that failure and lost the Rust toolchain, so the site step and the remaining tail (`check-site.sh`, `check-examples.sh`, `check-probe-*.sh`, `check-session.sh`, `measure-analyzer.sh`) are verified by CI on this branch, not locally.
- **Skipped for now:** `mint packages` / `mint packages sync` and the help-table entries (M4); `mint setup` (M5); the Round 14 prose rewrite of the "use a Luau file or a package" guide; real-Wally and Studio verification (owner checks).

# Round 12 — plugin documentation (docs round) and an honest ease-of-use test

**Branch:** `arena/28f21da6-mint` (continuing PR #2, which also carries Round 11; never merge, the owner merges with a merge commit).
**Resume point:** Round 12 complete (M0-M5). Stop when CI is green and report. Do not merge.

Plan: `docs/MINT_ROUND12_PLAN.md`. Rules: `docs/MINT_IMPLEMENTATION_PLAN.md` §0, `docs/MINT_ROUND3_PLAN.md` §0.2. Docs-only: no compiler, CLI, runtime or built-in-plugin changes; every bug found is logged in `docs/PLUGIN_UX_FINDINGS.md`, never fixed.

## M0 spike + M1 findings/page plan
- [x] Source + temp-dir runs; `docs/PLUGIN_SPIKE.md`; task table and page plan in `docs/PLUGIN_UX_FINDINGS.md`. Committed as `3401c2f`, `0ec302c`.

## M2 English pages
- [x] New pages: `concepts/plugins.md`, `guide/write-a-plugin.md`, `guide/use-luau-or-packages.md`, `reference/plugin-config.md`, `reference/plugins-built-in.md`, `examples/plugin/` (the `audit` plugin + 2-class project), wired into nav/sidebar/glossary and `reference/plugins.md`. Commit `9300824`.

## M3 plugin gates
- [x] `scripts/check-examples.sh` builds and runs the plugin example; `site_snippets.py` gained `file=` excerpt checking and `ini plugin-parse` (parses in-page `plugin.config` blocks with the real `mint`); `site_selftest.py` mutations for both. Commit `7c6efc7`. (Not wired into any workflow — reported as such, never claimed as CI-enforced.)

## M4 Thai pages
- [x] Thai for every hand-written M2 page (+ th reference stubs, English stays for generated references); `reviewed: false`, listed in `docs/SITE_THAI_REVIEW.md`; `i18n --check` green. Commit `797a457`.

## M5 ease-of-use test
- [x] Temp-directory run following only `guide/write-a-plugin.md`. One true blocker (S1: step 1 says "ends with `plugins = audit`" but `mint init` writes an empty `plugins =` mid-file — appending yields `MINT0001: duplicate key 'plugins'` at line 43; the guide now says to *replace* the line), one environment failure with an unhelpful message (S2: `mint check` without `rojo` exits 2 with `cannot run rojo sourcemap: No such file or directory (os error 2)`), one command that cannot run outside the repo (S3: step 7's `examples/plugin` lune command, now labeled), wording stumbles (S4). Every exercised behavioural claim in the guide held (build, check, rojo build, `out/` contents, `Mint check passed.`).
- [x] Guide (English + Thai) updated for S1-S4; all gates re-run green (`check-site.sh` exit 0: 77 pages per locale, 13017 links, 2018 anchors, 62 selftest mutations).
- [x] Findings file closed with "Questions for the owner" (Wally support options 1-3; plugin-manager options 1-3; plus the open adds.field/analyzer/diagnostics questions) — listed, not chosen, not recommended.
- [x] Round 12 site build was red mid-round (`[vite:vue]` on `{{ }}` in prose); root-caused to Vue SFC parsing of inline code spans; all outside-fence interpolations removed; fence contents verified literal in `dist`; `check-site.sh` exit 0. Build fix folded into the M2/M4 commits.
      Commits `8aee0ab` (findings §5) and this commit (M5).

**CI note (2026-12-01, repeated failure — reported, not fixed).** The `Rust (windows-latest)` job fails in `mint-cli --test strict_luaurc`, `watch_brings_the_file_back_on_the_next_rebuild`, at `crates/mint-cli/tests/strict_luaurc.rs:212` — `assertion failed: !luaurc.exists()` — i.e. the deleted `out/.luaurc` reappeared within the test's 600 ms no-rebuild window (a rebuild, or a late write from the first build's persist stage). It failed identically in two consecutive runs on this branch (46611296933 was the first, after my docs push; 46613650677 was the re-triggered matrix), and it is not caused by this branch: Round 12 contains zero Rust changes versus the Round 11 closeout, where the same job was green. `Rust (ubuntu-latest)`, `Docs site`, `Zed extension` and `Catalog and extension` pass. Not retried a third time here and not fixed here (out of round scope; the likely test-side fix — observing the first build's completion, not a filename — is the owner's call). The `Zed extension` job was red on the previous run for a different reason — stale counts in `docs/ZED.md` after the example plugin was added; fixed with `zed_check.py update-docs` (`ac16aa7`) and green since.

**Stopping point:** PR #2 lists Round 11 and Round 12; both rounds pushed to `arena/28f21da6-mint`. Do not merge; CI green is the gate; the owner merges with a merge commit only.

# Round 11 — CLI help standard, `mint init` flag fix, AI-authorship notice, small backlog items

**Branch:** `arena/28f21da6-mint` (new for this round; branched from `main` @ `ab989db`, the remote tip at session start; the remote then moved to `d8f959b` "Add Round 11 plan", which is a direct child of `ab989db`, so this branch is fast-forwarded to `d8f959b`).
**Resume point:** Round 11 in progress; see the checklist below. Do not merge when done: stop when CI is green and report (this round touches code). Merge later by the owner with a merge commit only.

Plan: `docs/MINT_ROUND11_PLAN.md`. Rules: `docs/MINT_IMPLEMENTATION_PLAN.md` section 0, `docs/MINT_ROUND3_PLAN.md` section 0.2. Targeted tests between steps; one full gate (`scripts/check-all.sh`) per milestone. `vendor/` is not touched; `Cargo.lock` is not modified.

## M0 Spikes
- [x] S1: **No: crates.io is unreachable (`[35] SSL connect error ... download of config.json failed`); `clap` is not vendored (`--offline`: "the crate `clap` could not be found in registry index"). Parser written by hand, with a test per rule of section 3. Also recorded: `Cargo.lock` lacks `borsh`/`bytes`/`cfg_aliases` and CI runs without `--locked` (D134). Recorded in D180.
- [x] S2: inventory from source (`main.rs`, `check.rs`, `doctor.rs`, `explain.rs`, `lints.rs`, `scaffold.rs`, `watch.rs`, `lsp/`, `mint_core::render::use_color`) and runs in `mktemp -d`; results in `docs/CLI_BEHAVIOUR_BEFORE.md` (temporary) and the exit code table in D180.
- [x] S3: callers listed — Zed (`["lsp"]`, stdio), legacy VS Code (`schema`, `check --message-format json`, `build [--watch]`), cargo tests (`usage: mint lints`/`usage: mint lsp` pinned), `check-r9-lints.sh` (lints human/json, explain texts), `check-r9-studio.sh` (`error[...]` line shapes), site generators (`site_gen.py` requires first stderr line `usage: ` — rewritten in M3), snippets/firstrun (`init`/`build`), `zed_check.py` (`schema`), `zed-sitting.py` (`lsp`), CI (no `--locked`). Contract kept: exit codes 0/1/2/3, diagnostics line format, JSON output, lints/explain output content, `--version` exact text, `mint lsp` stdio-only, `usage: mint <cmd>` substrings.
- [x] Parser choice: hand-written, driven by one table (`cli.rs`), reason in D180; no plan assumption contradicted (`-V` already existed); exit code table in DECISIONS and (later) in the help text.

## M1 Characterization tests
- [x] `crates/mint-cli/tests/cli_characterization.rs` (15 tests): version exact; bare `mint` and unknown command (exit 2, stdout empty, `usage:` on stderr); `build --definitely-not-a-dir` ((a `-`-prefixed word is never a path); `lsp --bogus` (empty stdout, exit 2); `init` (layout files, never overwrites); `build` (exit 0, `Built ` line); `schema` (JSON, name Hello); `lints --message-format json` (rows carry code/stage/level/default; MINT2101 present); `explain MINT2101` ("A release build", "Possible causes", "category"); `explain MINT9999` (exit 2); `map` (round trip to source, bad location exit 2); the site contract (`init` + release build, exit 0).
- [x] Two marked flips for M2 (both consequences of section 3, not regressions): `mint_help_is_an_unknown_command_today` (rule 2) and `init_help_creates_a_directory_named_help_today` (rules 3 and 6 — proves the bug). All other tests must hold through the round.
- [x] One test failure while writing M1 was my own assertion (`Possible causes` is capitalised in the program; `check-r9-lints.sh` greps it case-insensitively); fixed, not the program.
- [x] Full gate for this milestone: `bash scripts/check-all.sh` finished with `GATE-EXIT=0` (`/tmp/m2-gate.log`; the same run covers M2 and the docs-only M3).

## M2 Parser and help system
- [x] Rules 1-10 of section 3, one test each; M1 tests pass except the deliberate `init` flip.
- [x] `mint lsp` start-up unchanged (lsp tests green; test that stdout carries only protocol bytes).
- [x] Exit code table in help equals the table from S2; clippy gate clean; panic allowlist unchanged.
      `bash scripts/check-all.sh` after the M2/M3 commits: `GATE-EXIT=0` (`/tmp/m2-gate.log`); committed as `429a861` and `6a0ebcd`, both pushed.

## M3 Site and docs
- [x] CLI reference regenerated from real help output; English in both locales; `--check` passes.
- [x] `scripts/check-site.sh` passes (this run used `MINT` from `tools/env.sh`; the stale-`target/debug/mint` problem in CI is M5 (b), not fixed here).
- [x] Guides/README quoting the old usage line updated (both locales; Thai pages listed, reviewed convention).
- [x] Every `.mint` code block still compiles in the harness (snippets + firstrun in `check-site.sh`, exit 0).
      Committed as `6a0ebcd`, pushed; the docs-only run of the gate is the one above (`GATE-EXIT=0`).

## M4 AI-authorship notice
- [x] English wording drafted (the plan's draft, unchanged); Thai equivalent written (AI-written, marked for the owner to read); README block under the title, as a quoted block, before any other section.
- [x] Docs site: site-wide via a `layout-top` layout slot (`site/.vitepress/theme/AiNotice.vue`). Confirmed in the installed VitePress 1.6.4 source, not from memory: `site/node_modules/vitepress/dist/client/theme-default/Layout.vue` renders `<slot name="layout-top" />` as the first child of the layout root for every layout (doc with sidebar, home, page, not-found), with no sidebar/frontmatter gate; `VPFooter` (which hides itself on sidebar pages) was not used. The notice is above the navigation, near the top, on every page of both locales, including both home pages and the first guide page. The wording sits in one place in the site source (the component); the two copies in the built HTML (one per locale) are produced from it.
- [x] Guard check in the gate: `scripts/site_check.py` fails with `S5 README.md: ...` when the README loses the notice/wording changes, and with `B9 <locale>/index.html: the AI-authorship notice is missing` when a built home page loses it (B9 checks the locale's wording in `dist/index.html` and `dist/th/index.html`). Self-test coverage added in `scripts/site_selftest.py` (`sources S5`, `built B9`; the gate now reports 59 mutations). The two `README.md:9` self-test expectations moved to `README.md:11` (the notice added two lines; line drift, not a behaviour change).
      `bash scripts/check-site.sh` after the change: exit 0 (generators current, snippets 71 check blocks, first-run 5 commands, locale check unchanged, `npm ci` + build 14 s, 71/71 built pages, 59 mutations). The full gate for M4 also passed: `scripts/check-all.sh`, every check green, `All enabled checks passed.` (run as `m4-full-gate-6b27e487`).

**Thai wording for the owner to read (AI-written):** "โค้ดทั้งหมดในโปรเจกต์นี้เขียนโดย AI coding agents ที่ทำงานภายใต้การกำกับของเจ้าของโปรเจกต์ (I3nyx) เผยแพร่ตามสภาพ ไม่มีการรับประกันการสนับสนุน" — meaning: all of the code in this project was written by AI coding agents working under the direction of the owner (I3nyx); it is published as-is, with no support promised. Also recorded in `docs/SITE_THAI_REVIEW.md`; no page's `reviewed` flag changes (it is not page content).

## M5 Small backlog items
- [x] (b) `scripts/check-site.sh` must not use a stale `target/debug/mint` (build first or fail with a clear message; choose one, log why). **Chosen: build first** — done in `2facb5d`; `check-site.sh` runs `cargo build -p mint-cli` before anything and exits 2 with the build log on failure. The mtime alternative was rejected because git never preserves mtimes (D181). Verified: `bash scripts/check-site.sh` exit 0 after the change (snippet compiler is `/tmp/mint-target/debug/mint` under the gate's `CARGO_TARGET_DIR`; the log names it).
- [x] (c) Audit the three other compiler sites sharing the replica-write panic invariant from Round 9; note for each whether user input can reach it. No refactoring.
      **Audit outcome (2026-11-30, this branch): user input cannot reach any of the four sites.** All are called only with the output of `resolve_body_with_context_edits` (or `resolve_body`, which wraps it), i.e. after the body was wrapped and parsed inside the resolver; on parse failure (`MINT0301`) codegen and the component check return diagnostics before these calls run. Evidence per site (line numbers as of this commit):

      1. `crates/mint-core/src/body/reactive.rs` `instrument_for_root` (re-parse at line ~151, invariant `resolved body already parsed`). Its own wrapper (`local function __mint_reactive()\n` … `\nend`) is the same shape the resolver already parsed. Callers: `reactive::instrument` (`reactive.rs:127`, root `self`) called at `codegen.rs:2380` (class fields) and `codegen/component.rs:334` (component body); direct calls at `codegen.rs:2430` (reactive fields, after the `bind` handling) and `codegen/system.rs:419` (System body), `:441` (System alias), `:535` (imported System root). The `body` argument is always the resolver output: `rewritten_body` (`codegen.rs` ~2278, stripped of `local function __mint_body(...)` … `\nend\n`) or the equivalent `wrapped`/`output` in `codegen/system.rs` (~402–412) and `codegen/component.rs` (~315–330). The resolver error path maps errors into `Diagnostics` and returns (`.map_err(...)?`), so a non-Luau body never reaches the re-parse.
      2. `crates/mint-core/src/body/replication.rs` `explicit_marks_for_roots` (parse at line ~254). Callers: `explicit_marks` (`replication.rs:246`) ← `codegen.rs:2473` (class `rewritten_body`); and directly `codegen/system.rs:475` (System body, same stripped resolver output).
      3. `crates/mint-core/src/body/replication.rs` `collect` (parse at line ~361). Callers: `codegen.rs:2303` (`@bind` writes check, on `rewritten_body`), `codegen.rs:2502` (replicated manifest names, on `rewritten_body`), `component.rs:607` (on `resolved.0`, the output of `resolve_body`; its `Err` path returns a diagnostic first).
      4. `collect_for_root` (the fourth site with the same text, `replication.rs:375`; `try_collect_for_root(...).invariant(...)`). Called only from `system_replication_inserts` (`codegen.rs:773`), whose `body` parameter is passed down from `codegen.rs:2450/2468` (class `rewritten_body`) and `codegen/system.rs` (System body and alias). Round 9's tolerant twin `try_collect_for_root` is what `project_loader.rs:2506` uses in the pre-check path — the fix stayed where unparsed bodies can appear.

      The bodies are not byte-equal to anything that was parsed as-is: `instrument_for_root` re-wraps and the resolver applies AST-guided textual edits before the caller strips the wrapper. Equality of those parses is not proven; what is established is that no *user input* reaches these calls unparsed (the wrapped parse already succeeded and the resolver never edits its wrapper). The residual case is a resolver/re-parse mismatch, which would be a Mint bug (report as internal compiler error, exit 3), not a user error. Converting the invariants to diagnostics was considered and rejected: it would mislabel a compiler bug as a project error and duplicate the Round 9 class of fix in a path that accepts validated input; the plan says no refactoring. Kept as `.invariant("resolved body already parsed")`, matching `data/panic-allowlist.json` (`reparse`, 10 sites) and `docs/PANIC_ALLOWLIST.md`. `has_dynamic_self_write`/`has_unsafe_replication_alias`/`has_escaped_binding_target` (`component.rs`) already fail closed (`let Ok(..) else return true`) and were not touched. `build/replication_ir.rs` `collect` is a different function (project-level manifest from the parsed index, returns `Result`). Verdict per site: **not user-reachable; unchanged; nothing to fix.**

**Next:** nothing in the round. The pull request for this round is open and CI is green (Rust ubuntu, Rust windows, Catalog and extension, Zed extension, Docs site). Do not merge; the owner merges with a merge commit. After the merge, §6 owner checks (R11-01..07) and the Thai pages listed above are the owner's to read.

# The repository recreated as I3yne/Mint (history rewrite; docs-only round)

**Branch:** `arena/41204ba4-mint` (new for this round; branched from `main` @ `bb5c586`, the remote tip. `main` was checked out and pulled first: HEAD is `bb5c586`, and the two newest commits are `690961a` "Rename repository references from Mint-Extension to Mint" (2026-11-30 02:17:31 +0700) and `bb5c586` "zed: grammar rev after history rewrite and rename" (2026-11-30 02:17:38 +0700), as `git log` shows after `git fetch --unshallow`; a fresh clone of this repository was shallow, one commit deep).
**Resume point:** Mint closed for now; docs site live; Studio sittings and real-game use pending by owner.

This round records the recreation of the repository and updates the documents that still described the old one. The facts below are the owner's statements, recorded as the owner's statements; commands the agent ran are named as such.

- The project's Git history was **rewritten on purpose**: the author e-mail address in some commits was replaced with the GitHub no-reply address, and the repository was recreated as **`I3yne/Mint`**, public, one repository only. The previous repository **I3yne/Mint-Extension is archived** (read-only) and no longer used. Dates as they appear in the recreated commit log: the carried-over merge of pull request 14 (`aa6c4b2`) is dated 2026-11-29 23:41 +0700; the rewrite and rename are dated 2026-11-30 (`690961a`, `bb5c586`). All commit hashes and pull request numbers in this file and in `docs/DECISIONS.md` (pull requests 1 to 14, hashes such as `fd21051`, `b6bbf72`) refer to that archived repository and no longer exist here. New URLs: the repository <https://github.com/I3yne/Mint>; the site <https://i3yne.github.io/Mint/>.
- **Pages is live.** GitHub Pages' source is "GitHub Actions"; the variable `MINT_PAGES` is set to `enabled`; the workflow "Deploy docs site" ran; the site opens at <https://i3yne.github.io/Mint/> (the owner opened it). Not reported by the owner: browser checks of dark mode, the mobile layout, search (English and Thai), the copy buttons, the Thai half of the site, and a custom domain. The first CI run on this repository (on push, while it was still private) was blocked by GitHub with the message "The job was not started because recent account payments have failed or your spending limit needs to be increased". After the repository became public, a Deploy docs site run succeeded; the owner re-ran CI: **Run CI (46301149604) completed with `success`**.
- The copyright holder in `LICENSE` stays **I3nyx** (D178). The GitHub account name is `I3yne`. The owner's commit identity is now the GitHub no-reply address; the e-mail address in the old history was removed by the rewrite. Forks of the old repository: 0; stars: 0 (the owner's figures); clones made while it was public cannot be checked.
- **The owner has read every Thai page of the site and found nothing to change.** Every translated page was given `reviewed: true` (this round, on the owner's statement), and `docs/SITE_THAI_REVIEW.md` was regenerated. One page then changed: `site/pages/guide/editor.md` (and its Thai counterpart) told every reader to flip the grammar to a local path because "GitHub only works if Zed's git can log in" — false with the repository public. The local-grammar step was removed from the page and the paragraph rewritten; the Thai sentence was replaced to match; because the agent changed Thai text the owner had not seen, `th/guide/editor.md` is `reviewed: false` again until the owner re-reads it (the other 42 translated pages stay `reviewed: true`). `reference/language` stays not translated, the reference pages stay English by decision.
- `docs/ZED.md`: the install no longer flips the grammar to a local path (the repository is public); `local-grammar` and `remote-grammar` are documented for what they are still good for, testing a grammar change that is not pushed yet; the checks that refuse a committed `file://` address are kept; the claim that the private repository blocks publishing to the Zed registry is gone.
- `README.md` and `docs/SITE_TODO.md`: the site is live at the address above. SITE_TODO ticks only what the owner did (visibility public, Pages source, the variable, the first deploy, the site opens, the CI re-run's outcome is recorded there and in section 1); everything nobody has reported (dark mode, mobile, search in English and Thai, copy buttons, the Thai half, a custom domain, the first-run step in Studio) stays unticked.
- Leftovers of the old name outside `docs/PROGRESS.md`, `docs/DECISIONS.md` and `docs/MINT_*_PLAN.md`: `extension/src/test/core.test.ts` (a Windows path fixture for the path normaliser, not a link; code, left on purpose). No live link to the old name remains; the two history files keep the old name on purpose as the record of what happened.
- Backlog item (d) (author e-mail in the history) is **resolved by the rewrite** (see 'After Round 10, not started (backlog)'). Items (a), (b), (c) and the Round 8 and Round 9 leftovers are unchanged. D179 records the recreation.

Checks for this step (targeted; **no full gate was run; only documents changed**): `python3 scripts/zed_check.py` — exit 0, all 20 checks passed, its `docs` check among them (the counted lines of the table match this run; the `compiler` check ran with the fresh binary: 156 files, 113 corpus cases). `python3 scripts/site_i18n.py --check` — exit 0 (43 translated, 1 not translated (`reference/language`), 42 reviewed, 1 unreviewed (`th/guide/editor.md`, changed by the agent after the owner's read), 0 stale; hash parity with node checked). `python3 scripts/site_check.py --sources` — exit 0 (142 Markdown files). `python3 scripts/gen-errors.py --check` — exit 0. `bash scripts/check-site.sh` — exit 0, run **after building `target/debug/mint` from this tree** (`cargo build -p mint-cli --locked`, Mint 0.1.0), so it did not run a stale compiler: the site generators (28 pages current), the snippet harness (71 `check` blocks, 16 excerpts; the log names `compiler target/debug/mint`), the first-run page (5 commands, 4 comparisons, nothing skipped), the locale check (1 unreviewed, 0 stale), the source rules, `npm ci`, `vitepress build` (15 s), the built-HTML rules (71 English and 71 Thai pages, 11167 internal links, 1904 anchors) and the self-test (57 mutations, each one made its check fail). Nothing under `crates/`, `runtime/` or `vendor/` changed; `Cargo.lock` is unchanged. Environment: tools rebuilt with `MINT_SANDBOX_OFFLINE=1 bash scripts/setup-tools.sh` and `scripts/setup-zed-tools.sh` (Rust 1.97.0 marked fallback for the pinned 1.99.1; luau-lsp 1.70.1 built from source, the pinned version; Lune 0.10.5 and Rojo 7.7.0 marked fallbacks; the Tree-sitter binding and `tools/tree-sitter-generate` built). The last full gate is Round 10's, on `d58fbf2`, and the owner's on `109de6e`.

**Next:** Mint closed for now; docs site live; Studio sittings and real-game use pending by owner. Anything new starts from `main` on a new branch with a new pull request; the pull request's number is in the pull request, not here.

# Round 10 — fixes found while writing the docs

**Branch:** `arena/e5520c7a-mint-extension` (new for this round; branched from `main` @ `c81a689`, the remote tip and the merge commit of pull request 13, parents `a29ecd5` and `93624b1`).
**Resume point:** Round 10 is closed. The owner verified pull request 14 on the owner's machine ('R10 owner verification' below) and asked for the merge: branch `arena/e5520c7a-mint-extension` is merged into `main` with a merge commit after the commit that holds this line; the hash is in the pull request, not here. **Merged with CI unrun** (GitHub starts no job for this account; billing). Nothing is in progress. Anything new starts from `main` on a new branch with a new pull request. Not started: 'After Round 10, not started (backlog)' below.

Plan: `docs/MINT_ROUND10_PLAN.md`. Rules: `docs/MINT_IMPLEMENTATION_PLAN.md` section 0, `docs/MINT_ROUND3_PLAN.md` section 0.2. Targeted tests between steps; one full gate (`scripts/check-all.sh`) at the end. `vendor/` and `docs/STUDIO_TODO.md` are not touched. Do not merge.

## R10 M0 Spike
- [x] M0.1 Reproduce each of the six items; exact outputs recorded.
- [x] M0.2 Code read for each item (`builtins.rs`, `Replication.luau`, `body/replication.rs`, `check.rs` with D017/D018/D021, `scaffold.rs`, `build/`).
- [x] M0.3 What `out/.luaurc` changes: fresh project with and without; each example with a strict one added.
- [x] M0.4 Every place that quotes the items; generated files and their `--check` commands.

## R10 M1 Documentation and comments (no behaviour change)
- [x] M1.1 `README.md` first example compiles as shown; checked by `site_snippets.py`; a mutation in the self-test.
- [x] M1.2 `docs/LANGUAGE.md`: built-ins sentence from `builtins.rs`; missing config keys from the config reader.
- [x] M1.3 `docs/REPLICATION_R2.md`: ready handshake from `onReady`/`sendReady`; the Studio paragraph from the records.
- [x] M1.4 `examples/combat/src/server/Enemy.mint` comment; snapshots if they change.
- [x] M1.5 Site pages and `site/data` texts that quote them; generators and checks pass; Thai pages re-translated or left stale, page by page.

## R10 M2 `mint check --deny-warnings` on a fresh project
- [x] M2.1 Decision from the code (recorded in `docs/DECISIONS.md`).
- [x] M2.2 Implementation in `crates/mint-cli/src/check.rs`.
- [x] M2.3 Fixture (fresh project exits 0) and negative control (a real warning in user code still fails).
- [x] M2.4 Documents: catalog and `docs/ERRORS.md` if touched, site pages and generated reference, README, Thai pages.

## R10 M3 `out/.luaurc`
- [x] M3.1 Decision from M0.3 and the records.
- [x] M3.2 Implementation (both targets, `--watch`).
- [x] M3.3 Test and negative controls.
- [x] M3.4 Documents: `docs/LANGUAGE.md`, README, `start/layout`, `start/first-project`, `site_firstrun.py`, Thai pages.

## R10 M4 Wrap-up
- [x] M4.1 Decisions, Deferred list, review list regenerated.
- [x] M4.2 Full gate green; pushed; new pull request; CI green or the local gate as stand-in. Do not merge.

### R10 M0 spike note

Environment: the sandbox was reset; tools rebuilt with `scripts/setup-tools.sh` (Rust 1.99.1, luau-lsp 1.70.1, Lune 0.11.1, Rojo 7.7.0 instead of the pinned 7.7.1).

**M0.1 Reproductions** (compiler of this tree, each in a fresh `mint init` project):

| # | Command | Output |
|---|---|---|
| 1 | the README example as `src/Player.mint`, `mint build` | `error[MINT0111]: class name 'Player' collides with a Luau or Roblox global` at 2:11; exit 1. (The docs-site round had reported the two errors behind it: `extends Actor` and the bare `Destroy()`.) |
| 2 | a method with `return TableUtil.clone(items)` | `error[MINT0320]: unknown name 'TableUtil'` |
| 5 | `mint check` | exit 0, `warning: 15 warnings reported`, all in `out/shared/Mint/vendor/SignalPlus.luau` (lines 69, 73, 97, 107 twice, 174, 185, 237, 284, 288, 306, 309, 323, 326, 335) |
| 5 | `mint check --deny-warnings` | exit 1. `mint build --deny-warnings`: exit 0 |
| 6 | `rm out/.luaurc; mint build` | `out/` has `client`, `server`, `shared` and no `.luaurc` |

**M0.2 Code read.**
- `crates/mint-core/src/builtins.rs`: `NAMES = ["Timer", "Spring", "TweenHelper"]` plus the modules of enabled plugins are the names imported when referenced. `TableUtil` is a reserved runtime module name (`plugins/mod.rs`, `build/emit_classes.rs` `PLUGIN_RUNTIME`) and is embedded (`runtime_assets.rs`), but nothing imports it into a class.
- `runtime/Replication.luau`: `onReady(player)` returns at once when `players[player]` exists (one snapshot per tracked player; the entry is removed on `PlayerRemoving`). There is no counter and no time window on the server. `Replication.sendReady()` (client) fires the remote `READY_ATTEMPTS = 10` times, `READY_INTERVAL = 3` seconds apart, whether or not the snapshot arrived.
- `crates/mint-core/src/body/replication.rs`: `MUTATORS` = `table.insert`, `table.remove`, `table.clear`, `table.sort`, `table.move`; `mutating_call` marks the replicated field that is their first argument. So `table.insert(loot, item)` in `Enemy.mint` is marked by the compiler and the `replicate(loot)` after it is redundant.
- `crates/mint-cli/src/check.rs` `run`: an analyzer `TypeError` at an exact known line of `out/shared/Mint/vendor/Trove.luau` (489; D017) or `SignalPlus.luau` (14 lines; D018, D021) gets severity `warning`, loses its fix, gets applicability `none` and the text "upstream ... type error (unchanged vendor source)". The exit rule already ignores them (`other_errors != 0 || known_vendor_errors == 0`); `--deny-warnings` counts every diagnostic of severity `warning`, these included. D017 and D018 have no heading of their own in `docs/DECISIONS.md` (they are named inside D021 and in the code); D021 is the text.
- `crates/mint-cli/src/scaffold.rs`: `mint init` writes `out/.luaurc` (`{"languageMode":"strict"}`) and a `.gitignore` that keeps it. `crates/mint-core/src/build/persist.rs` and `storage.rs`: a build writes its outputs and removes only paths of the previous manifest; nothing writes `.luaurc`.

**M0.3 What `out/.luaurc` changes** (`mint check`, exit code and summary line):

| Project | Without `out/.luaurc` | With a strict `out/.luaurc` |
|---|---|---|
| fresh `mint init` | exit 0, 5 warnings (SignalPlus 69, 73, 97, 107, 107) | exit 0, 15 warnings |
| `examples/basic` (has a strict `.luaurc` at its root) | exit 0, 15 warnings | exit 0, 15 warnings |
| `examples/combat` | exit 0, 5 warnings | exit 0, 15 warnings |
| `examples/shop` | exit 0, 5 warnings | exit 0, 15 warnings |
| `examples/arena` | exit 0, 6 warnings | **exit 1, 8 errors** and 16 warnings |
| `examples/explain` | exit 1, 1 error (deliberate), 5 warnings | exit 1, 1 error, 15 warnings |

So the file is not cosmetic: it is the switch that makes a `mint init` project strict, and writing it into every project on every build would turn strict mode on for projects that never asked, which D161 decided against ("the default stays `false` because turning it on reports new errors in existing code (`examples/arena` has 8)"). M3 therefore cannot be "always recreate".

**M0.4 Places that quote the items.**
- Item 1: `README.md` only (the site does not show that example).
- Item 2: `docs/LANGUAGE.md` line 213; `site/data/runtime-api.json` (`TableUtil.text`, generated into `site/pages/reference/runtime/tableutil.md`); `site/pages/guide/timers.md` line 120; `site/pages/project/limits.md` line 51.
- Item 3: `docs/REPLICATION_R2.md` lines 22 to 28 and 35; `site/pages/project/limits.md` (already correct).
- Item 4: `examples/combat/src/server/Enemy.mint` lines 59 to 61; the site excerpts lines 11 to 34 of that file, so the excerpt does not move as long as the comment keeps its line count or the lines above it do not change.
- Item 5: `site/pages/guide/lints.md` lines 15 and 75, `site/pages/project/limits.md` line 48, `site/pages/start/layout.md` line 65, `site/pages/start/first-project.md` lines 144 to 147, `site/pages/start/troubleshooting.md` line 21; `scripts/check-r9-studio.sh` line 48 (filters the vendored text out; still right when the text is absent).
- Item 6: `site/pages/start/layout.md`, `site/pages/start/first-project.md`, `docs/LANGUAGE.md` line 442, `README.md` line 92.
- Generated files and their checks: `python3 scripts/site_gen.py --check`, `python3 scripts/site_snippets.py --check`, `python3 scripts/site_firstrun.py`, `python3 scripts/site_i18n.py --check`, `python3 scripts/gen-errors.py --check`, `MINT_BLESS=1 cargo test -p mint-cli lints_document` (for `docs/LINTS.md`).

### R10 M1 note (documents and comments; no file under `crates/` or `runtime/` changed)

- **M1.1 `README.md`.** The example is now `className Hero` without a parent, with `self:Destroy()`; it builds without a warning. Its fence is ```` ```mint check ````, and `scripts/site_snippets.py` compiles the code blocks of `README.md` by the rules of the site's pages (`EXTRA` in that script): 71 `check` blocks instead of 70. Self-test: two mutations (the bare `Destroy()` again; the fence without its mode), both fail with `README.md:9`. `extends Actor` is gone because a parent needs a second file and the example is one file.
- **M1.2 `docs/LANGUAGE.md`.** Built-ins from `builtins.rs`: `Timer`, `Spring`, `TweenHelper` and plugin modules are the only importable names; `TableUtil` is not (`MINT0320`). Config keys that the document did not name: three, not six as the docs-site round said (`defaultSide`, `registryName`, `allowFakeVendor`), each from `crates/mint-core/src/config.rs`.
- **M1.3 `docs/REPLICATION_R2.md`.** The security statement now says what `onReady` does (idempotent, no counter, no window; not rate-limited by the server) and who keeps the interval (`sendReady`, client code). **Found while reading:** section 5 and the site's `concepts/replication` said the client repeats "until the first batch arrives"; `sendReady` sends all ten whether or not anything arrived. Both corrected. The "no Mint output has ever run in Roblox" paragraph is replaced by what `docs/STUDIO_TODO.md` records (session A of 2026-11-04, the Round 3 sitting of 2026-11-16, and what was never run).
- **M1.4 `examples/combat/src/server/Enemy.mint`.** The comment now says that `table.insert` on a replicated field is marked by the compiler and that the `replicate(loot)` after it is redundant. Proof, release build: `do __rmark(self, 3) end; table.insert(self.loot, item)` followed by a second `do __rmark(self, 3) end`. The code is unchanged and the comment kept its three lines, so no line moved; no snapshot contains the old text (searched the tree).
- **M1.5 Site.** `site/data/runtime-api.json` (TableUtil text; `reference/runtime/tableutil` regenerated), `guide/timers`, `concepts/replication`. Thai: `th/guide/timers` and `th/concepts/replication` were **re-translated in the changed sentence and re-stamped** (no page shows the "may be out of date" banner). `examples/combat` on the site already described the redundant call correctly and is unchanged.
- Checks: `site_gen.py --check` 28 pages current; `site_snippets.py --check` ok; `site_i18n.py --check` 43 unreviewed, 0 stale; `site_check.py --sources` ok; self-test subset "README example" 2 of 2.

### R10 M2 note (`mint check --deny-warnings` on a fresh project; D176)

- **Decision D176, variant (b):** the known type errors of the unmodified vendored Trove and SignalPlus are not diagnostics of the project. `mint check` takes them out, prints one `note:` line per library, and adds `known_vendor` to the JSON document (key absent when there is none; `schema_version` stays 2). Neither the exit code nor `--deny-warnings` sees them. A type error at another line of a vendored file is still an error.
- **Changed:** `crates/mint-cli/src/check.rs` only (`KNOWN_VENDOR`, `take_known_vendor`, `known_vendor_notes`, `json_document`, the loop of `run`). `vendor/` untouched.
- **Measured on a fresh `mint init` project:** `mint check` and `mint check --deny-warnings` → exit 0, stdout `Mint check passed.`, stderr one line `note: 15 known type errors in the unmodified vendored SignalPlus (…) are not reported; see decisions D018 and D021`. Before: exit 1 with the flag.
- **Tests.** Unit: `known_vendored_findings_are_counted_and_everything_else_stays`. Stand-in analyzer, in CI: `check_maps_analyzer_diagnostics_and_emits_json` (rewritten part: it asserted two warnings, the vendored one among them; that was the old behaviour). Real tools: new `crates/mint-cli/tests/check_fresh_real.rs`, two tests, added to `scripts/check-all.sh`. **Negative controls:** a `yield-in-init` lint and an unused local in the author's file each give exactly 1 warning and exit 1 with the flag; with `check.rs` reverted, both tests of the file fail (exit 1 instead of 0; 16 diagnostics instead of 1).
- **Other places that read the old output:** `scripts/check-r9-studio.sh` line 48 no longer filters the old sentence (no warning at all is allowed now); `scripts/site_firstrun.py`: a `firstrun-output` block after a skipped command is not compared (it was compared with the output of the command before it, which would have failed on a machine without luau-lsp).
- **Documents:** `docs/ARCHITECTURE.md`, `docs/GETTING_STARTED.md`; site: `start/first-project` (the output block now shows both lines and is replayed), `start/troubleshooting`, `start/layout`, `guide/lints`, `project/limits`, `site/data/reference.json` → `reference/cli`. Thai: the five pages were re-translated in the changed sentences and re-stamped; none is stale.
- `cargo test -p mint-cli`: all suites pass; `cargo fmt --check` and `cargo clippy --all-targets` clean.

### R10 M3 note (`out/.luaurc`; D177)

- **Decision D177:** not "always recreate" (M0.3: it would switch strict mode on for projects that never asked; `examples/arena` 0 → 8 errors; D161). `mint.config` decides: a build of a `typeStrict = true` project writes `<out>/.luaurc` when no file is there, never touches one that exists, and writes none for any other project. `mint init` now writes `typeStrict = true` into the new project's `mint.config`, so a project of `mint init` is recognised by what it says, not by guessing. Measured before choosing: with the key and without the file, `mint check` reports the same 15 as with the file; without both, 5.
- **Changed:** `crates/mint-core/src/storage.rs` (`STRICT_OUT_LUAURC`, `ensure_strict_luaurc`), `build/persist.rs` (the call, write runs only), `build/mod.rs` (`strict_luaurc` in the context and the report); `crates/mint-cli/src/main.rs` (the `note:` line), `check.rs` (prints the same note), `scaffold.rs` (`typeStrict = true`; the bytes come from the one constant). The file is outside the manifest: no build removes it.
- **What a user sees:** `rm -rf out; mint build` → `note: wrote <root>/out/.luaurc (strict mode for luau-lsp); it was missing and mint.config says typeStrict = true` on standard error; the count in "wrote N file(s)" includes it; the list of generated files and "Built N file(s)" do not.
- **Tests.** mint-core `build::persist::tests` (3 new). `crates/mint-cli/tests/strict_luaurc.rs` (4, real `mint init` and `mint build`, run in CI): the file alone deleted, the whole `out/` deleted, `--target lune`, `--watch`. **Negative controls:** three hand-written `out/.luaurc` (other JSON, empty, not JSON) stay byte for byte; a project of `mint init` set to `typeStrict = false` and a project without the key get no file; the same project with the key gets it. `check_fresh_real.rs` (real luau-lsp): after `rm -rf out`, `mint check --deny-warnings` prints the same JSON as before; key off and no file → 5 instead of 15. **With the call in `persist.rs` disabled:** 1 mint-core test and 3 of the 4 CLI tests fail.
- **Documents:** D177 (amends D161 in one sentence); `docs/LANGUAGE.md`, `docs/ARCHITECTURE.md`, `README.md`; site `start/first-project` (the table of files), `start/layout` ("writes once and a build does not write again" is gone), `start/troubleshooting` (new entry for projects of an earlier `mint init`), `guide/lints`, `site/data/reference.json` → `reference/cli`, `reference/config`. Thai: `th/start/first-project`, `th/start/layout`, `th/start/troubleshooting`, `th/guide/lints` re-translated in the changed sentences and re-stamped; none stale.
- **Limit (in D177):** a project created by an earlier `mint init` has `typeStrict = false`; it behaves as before until its owner changes the line.
- `cargo test --workspace`: 743 passed, 0 failed; `cargo fmt --check`, `cargo clippy --workspace --all-targets` clean; `site_gen.py --check`, `site_i18n.py --check`, `site_check.py --sources`, `site_firstrun.py` pass.

### R10 M4 note (wrap-up and the gate)

- **Full gate:** `bash scripts/check-all.sh` on `d58fbf2` → **exit 0**, "All enabled checks passed." (29 minutes). cargo: 763 passed, 0 failed, 12 ignored (the ignored ones with real tools are run by the gate itself, `check_fresh_real` among them). Site: 71 pages per locale, 11209 internal links; snippets 71 check, 5 fragment, 2 error, 16 excerpt; self-test 57 mutations; Thai 43 unreviewed, 0 stale; first-run 5 commands, 4 comparisons, none skipped.
- **Three gate runs failed before that one; each was a real finding:**
  1. `scripts/check-panic-allowlist.py`: a `debug_assert!` added to `scaffold.rs` in M3 is not in `data/panic-allowlist.json`. Removed; the CLI test covers what it asserted.
  2. `scripts/zed_check.py`: the Tree-sitter binding was missing after the environment reset (`bash scripts/setup-zed-tools.sh`; nothing in the repository changed).
  3. `scripts/check-snapshot.sh`: `examples/combat` `server/server/Enemy.luau`, debug and release. **Correction to the M1 note above:** it said no snapshot contains the old comment. `tests/snapshot/manifest.json` holds hashes, so the text search could not find it. Comments are copied into generated Luau; the diff of the two builds is the three comment lines and nothing else, in both modes. Manifest regenerated with `scripts/mint-snapshot.py write`: exactly those two hashes changed, so M2 and M3 changed no generated file of the 30 snapshot projects.
- **CI:** not run by GitHub (the account's billing block); the local gate stands in. Pull request #14 stays a draft and is not merged.
- **Deferred / simplified:** `docs/MINT_ROUND10_PLAN.md`, last section but one.

### R10 owner verification (the owner's machine, pull request 14, head `109de6e`)

Reported by the owner; the agent did not see the machine or the logs, apart from the lines quoted.

- `cargo install --locked`: exit 0. Clippy with `-D clippy::unwrap_used -D clippy::expect_used`: exit 0. `scripts/check-all.sh`: **exit 0**.
- `scripts/check-site.sh`, run on its own **before** `check-all.sh`: **exit 1**, "site firstrun: 1 problem(s)", with the 15 warnings of the vendored SignalPlus printed in the old format. Run again **after** `check-all.sh`: **exit 0** ("site check: ok", "site selftest: 57 mutations, each one made its check fail", "check-site: ok").
  - **Cause: a stale compiler, not a fault of the code.** The first run's log says "compiler target/debug/mint". The owner had only run `cargo install`, which puts the new binary elsewhere, so `target/debug/mint` was still the Round 9 build; `check-all.sh` rebuilt it, and the second run used the new one.
  - **The code agrees with that reading**, with one detail worth knowing. `find_mint` in `scripts/site_lib.py` takes, in this order, `MINT`, `$CARGO_TARGET_DIR/debug/mint`, `target/debug/mint`, and only then `mint` on the `PATH`; `scripts/check-env.sh` sets `CARGO_TARGET_DIR` to `target` when it is unset. `scripts/check-site.sh` builds nothing (its header says it needs a built `mint`). So an old binary in the build directory wins over a freshly installed one on the `PATH`, silently. The old binary printed what Round 9 printed, and the first-run page now shows the Round 10 output: the check did what it is for. Backlog item (b) below.
- A fresh `mint init` project (created by accident, see the next point; moved to `/tmp/mint-init-test`): `mint.config` has `typeStrict = true`; `mint build` passed; `mint check --deny-warnings` exit 0 with the note "15 known type errors in the unmodified vendored SignalPlus ... are not reported"; after `rm out/.luaurc`, `mint build` wrote `out/.luaurc` again with the note "it was missing and mint.config says typeStrict = true". **M2 (D176) and M3 (D177) behave on the owner's machine as recorded here.**
- **Found by the owner, not fixed:** `mint init --help` creates a project in a directory named `--help`. From the code (`main.rs`, the `init` arm): the first argument after `init` is taken as the path, whatever it is; a second argument gives the usage. Backlog item (a).
- `Cargo.lock` is modified locally on the owner's machine and was not committed, as agreed earlier.

Owner's statements and decisions of the same message:
- The copyright holder's name is **I3nyx**, as in `LICENSE` (D178). URLs keep the account that `git remote` reports.
- "There is no personal data in the repository." This is the owner's statement; the owner did not send a scan output. The agent's scan of the files of this commit is in the next paragraph.
- The repository is still private; GitHub Pages is not set up; the variable `MINT_PAGES` is not set. `docs/SITE_TODO.md` is unchanged in that respect.

Privacy scan by the agent (read-only, `rg --hidden`, without `vendor/`, `target/`, `site/node_modules/`, `.git/`; lines / files):
- `/home/`: 20 / 9. All are example paths (`/home/me`, `/home/u`) in `zed/src/logic.rs`, `crates/mint-cli/src/lsp/text.rs`, `crates/mint-core/src/paths.rs`, `docs/LSP.md`, `docs/ZED.md`, `site/pages/guide/editor.md` and its Thai page, or the sandbox's `/home/user` in `docs/feasibility-report.md` and `docs/DECISIONS.md`. No path of the owner's machine.
- E-mail addresses: 2 / 2. `zed/extension.toml` (`authors`: the account's GitHub no-reply address, which contains the account's numeric id) and `tree-sitter-mint/LICENSE` (the copyright line of tree-sitter-luau's author, a third party; the notice must stay).
- `token`: 2449 / 75 (lexer and parser vocabulary, `tree-sitter-mint/src/parser.c` alone 1546; `id-token: write` in `.github/workflows/site.yml`). `secret`: 81 / 26 (a field named `secret` in tests and examples, "never replicate secrets" in documents, `secretlint` in `extension/package-lock.json`, Roblox API names). `api key`: 1 / 1 and `password`: 12 / 2 (Roblox API names in `spikes/roblox/API-Dump.json` and `spikes/analyze/globalTypes.d.luau`).
- Nothing shaped like a credential (GitHub, AWS, Slack or `sk-` tokens, private-key blocks), and no `token`/`secret`/`password`/`api key` assigned a string literal outside JSON and lock files.
- **Outside what a file scan can see:** 13 commits on `main` (the owner's own, from `7cbee5f` "Initial commit" to `a29ecd5` "Add document site plan") carry a personal Gmail address as author and committer; all other commits use the GitHub no-reply address or the agent's. Commit metadata becomes public with the repository. Not changed; rewriting history is the owner's decision. Backlog item (d).

Checks for this step: documents only (`docs/PROGRESS.md`, `docs/DECISIONS.md`, `docs/SITE_TODO.md`), so **no full gate was run**. The sandbox had been reset and has no `mint` binary; nothing was rebuilt. `python3 scripts/zed_check.py`: exit 0, 16 checks passed, its `docs` check among them, 4 did not run (`compiler`, `sitting-trace`, `sitting-state`: no `mint` binary; `generated`: no tree-sitter generator). `python3 scripts/site_i18n.py --check` (43 unreviewed, 0 stale), `python3 scripts/site_check.py --sources` (142 files, ok) and `python3 scripts/gen-errors.py --check`: exit 0. The site checks that need the compiler (`site_gen.py`, `site_snippets.py`, `site_firstrun.py`, the build and the self-test) were not run; no file they read changed. The last full gate is the one above, on `d58fbf2`, and the owner's on `109de6e`.

### After Round 10, not started (backlog)

Nothing below is started. Each item starts from `main` on a new branch with a new pull request.

- (a) **`mint init` reads flags.** `mint init --help` creates a project named `--help`. `init` must refuse an argument that starts with `-`, or explain itself, and a path that really starts with `-` needs a way in (`--`, or `./--help`). Belongs with the missing `--help` of every command.
- (b) **`scripts/check-site.sh` and a stale compiler.** Either it builds `target/debug/mint` itself, or it warns (or fails) when the binary it found is older than the sources of `crates/`, and says which binary it uses when a newer `mint` is on the `PATH`.
- (c) **Deferred, Round 10** (`docs/MINT_ROUND10_PLAN.md`, "Deferred / simplified"): a project of an earlier `mint init` (`typeStrict = false`) gets no `out/.luaurc` back and no hint; the line of each vendored finding is no longer printed and `mint lsp` was not changed; `TableUtil` is not importable from `.mint`; no `--help`; `--watch` missing in the usage text; `allowFakeVendor` read by no code; `mint doctor` exits 2 with Rojo 7.7.0.
- (c) **Deferred, docs site** ('Docs site Deferred / simplified' below, `docs/SITE_TODO.md`): updated 2026-11-30. **Done since this was written:** the deployment has run (Pages, source GitHub Actions, the variable `MINT_PAGES` set to `enabled`; the site opens at <https://i3yne.github.io/Mint/>, the owner opened it); CI ran on this repository (the first run, while it was still private, was blocked by GitHub billing; after it became public, a Deploy docs site run succeeded and the owner's re-run — Run CI 46301149604 — completed with `success`); **the owner read every Thai page of the site and found nothing to change** (0 unreviewed). **Still not done:** **nobody has looked at a page in a browser** (dark mode, mobile, search in English and Thai, copy buttons, the Thai half of the site, a custom domain); `reference/language` is not translated; the **generated pages were not read through** after generation (`reference/errors`, `reference/lints`, `reference/keywords`, most of `reference/runtime/*`); Thai search in a browser is untried; snippets are compiled, not type-checked; the examples of the error catalog are compiled by nothing; the last step of the first-run page (Studio) has never been run.
- (d) **Resolved by the history rewrite (2026-11-30).** The 13 commits with a personal e-mail address in their metadata no longer exist in this repository: the history was rewritten with the GitHub no-reply address and the repository was recreated as `I3yne/Mint` (see the top entry). The owner's commit identity is now the no-reply address. Still open from the same message: whether `authors` in `zed/extension.toml` should name the account or the copyright holder (D178, Limit) — the owner's call, unchanged by the rewrite.

# Docs site round — VitePress on GitHub Pages, English and Thai

**Branch:** `arena/7338da24-mint-extension` (new for this round; branched from `main` @ `a29ecd5` "Add document site plan", the remote tip. The last merge on `main` is its parent `8f37c5e`, the merge commit of pull request 12, parents `395d9f2` and `9b81388`).
**Resume point:** Docs site round closed. The owner asked for the merge: pull request 13 (branch `arena/7338da24-mint-extension`) is merged into `main` with a merge commit after the commit that holds this line; the hash is in the pull request, not here. **Merged with CI unrun:** GitHub started no job for this account (billing; see 'DS M7 and M8 note'), so the workflows, including the job "Docs site" and `site.yml`, have still never been executed by GitHub; the full gate was green on `6d98d8c` in the sandbox. Deployment is unrun by the owner (`docs/SITE_TODO.md`). Nothing is in progress. Anything new starts from `main` on a new branch with a new pull request. Not done: 'Docs site Deferred / simplified'.

Plan: `docs/MINT_DOCS_SITE_PLAN.md`. Rules: `docs/MINT_IMPLEMENTATION_PLAN.md` section 0, `docs/MINT_ROUND3_PLAN.md` section 0.2. One full gate (`scripts/check-all.sh`) per milestone where code or generators changed. `Cargo.lock` is not touched. No compiler or runtime behaviour changes in this round: a bug or contradiction found while writing goes under "Docs site Deferred / simplified". No fact about VitePress, GitHub Pages, Mint or Roblox is written from memory: each comes from VitePress's documentation as fetched from its repository, from this repository, or from the compiler's output, and the note of each milestone says which.

## DS M0 Spike
- [x] M0.1 Toolchain: VitePress and Node versions, trivial site builds; deployment guide read (`base`, workflow shape, permissions, Pages source); owner and repository name from `git remote`.
- [x] M0.2 Inventory of `docs/`: every file classified; contradictions and stale statements listed; DECISIONS.md published or linked.
- [x] M0.3 `.mint` highlighting: the TextMate grammar of the legacy VS Code extension in VitePress's highlighter.
- [x] M0.4 Source table: the machine-readable source of every reference page, and the test for what has none.
- [x] M0.5 Snippet harness design, proved on three real snippets; how generated Luau gets into a page.
- [x] M0.6 GitHub Pages facts: can Pages serve this repository as it is; what the owner must click.
- [x] M0.7 i18n: `locales`, what a locale may override, switcher, search strings, Thai labels, fonts, one snippet for both locales; hello site in both languages. Spike note written; decisions recorded in DECISIONS.md.

### DS M0 spike note

Everything in this note was run or read in this sandbox on 2026-11-29. Sources used, and nothing else: the npm registry (`npm view`), the VitePress repository at tag `v1.6.4` (commit `1fc537b78cda287fa23c1129a815ad9455fd8106`, its own documentation under `docs/en`), the installed packages' files, the `github/docs` repository at commit `6dd875c27b0a1262bb71679e979059c80ff8de72` (GitHub's documentation source), the GitHub API for this repository, and this repository.

#### M0.1 Toolchain

| Item | Value | Where it comes from |
|---|---|---|
| Node in the sandbox | `v22.22.3`, npm `10.9.8` | `node --version`, `npm --version` |
| VitePress | `1.6.4` | npm `latest` on 2026-11-29 (`next` is `2.0.0-alpha.21`, an alpha, not chosen) |
| VitePress needs | Node 18 or higher | `docs/en/guide/getting-started.md` at the tag |
| Installed with it | vue `3.5.46`, vite `5.4.21`, shiki `2.5.0`, minisearch `7.2.0` | `node_modules/*/package.json` (vite's `engines`: `^18.0.0 || >=20.0.0`) |
| Size | 75 packages in `node_modules`, 96 MB | `ls`, `du` |
| Trivial two-locale site | builds: "build complete in 3.56s", 6 HTML files | `npx vitepress build docs` |

`npx vitepress --version` does not return in this sandbox (it ran into a 600 s limit); the version is read from the package file instead. Building is not affected.

Owner and repository: `git remote -v` prints `https://github.com/I3yne/Mint-Extension.git`, and the GitHub API reports `full_name` `I3yne/Mint-Extension`, owner type `User`. **The remote spells the owner `I3yne`.** `LICENSE` ("Copyright (c) 2026 I3nyx") and `README.md` ("Personal project by I3nyx") spell the author `I3nyx`. The site uses `I3yne` wherever a URL is built and leaves the author's name in the licence as it is.

Deployment, from `docs/en/guide/deploy.md` at the tag:
- A site served under a sub-path needs `base`. For `https://<username>.github.io/<repo>/` it is `'/<repo>/'`; here `base: '/Mint-Extension/'`, and the site would be at `https://i3yne.github.io/Mint-Extension/` (the shape the guide gives; not seen live, deployment is the owner's step).
- The guide's workflow: triggers `push` to `main` and `workflow_dispatch`; `permissions: contents: read, pages: write, id-token: write`; `concurrency: group: pages, cancel-in-progress: false`; a build job (checkout, setup-node with npm cache, configure-pages, `npm ci`, the build, upload-pages-artifact with the `dist` path) and a deploy job (`needs: build`, environment `github-pages` with `url: ${{ steps.deployment.outputs.page_url }}`, deploy-pages). `fetch-depth: 0` is needed only when `lastUpdated` is on (M1 turns it on).
- The owner's step in the guide: repository settings, "Pages", "Build and deployment > Source" = "GitHub Actions".
- The guide names the actions by major tag (`@v4`, `@v3`). Decision 5 pins by commit. Latest releases read from the GitHub API today: `actions/checkout` v7.0.1 `3d3c42e5aac5ba805825da76410c181273ba90b1`, `actions/setup-node` v7.1.0 `949feb2413d6458794dcd2491c4babbbce0c15c1`, `actions/configure-pages` v6.0.0 `45bfe0192ca1faeb007ade9deae92b16b8254a0d`, `actions/upload-pages-artifact` v5.0.0 `fc324d3547104276b827a68afc52ff2a11cc49c9`, `actions/deploy-pages` v5.0.1 `368f82528645a54fb793d4d04e342629a3f51346`, `actions/upload-artifact` v7.0.2 `cf430e030ddbb5b0abf93d22962f4752f3646cd9`. The existing `ci.yml` uses `actions/checkout@v7` and `actions/setup-node@v7` by tag; this round pins the new jobs and leaves the old ones as they are (logged under Deferred).

#### M0.2 Inventory of `docs/`

| File | Class | Use on the site |
|---|---|---|
| `LANGUAGE.md` | source for reader pages | language reference, guides (rewritten, every snippet through the harness) |
| `GETTING_STARTED.md` | source for reader pages | get started (rewritten; it is written for a checkout, the site is for a user) |
| `LSP.md`, `ZED.md` | source for reader pages | editor setup, LSP options; the sitting records (Z01 and so on) stay internal |
| `REPLICATION.md`, `REPLICATION_R2.md` | source for reader pages | remotes, replicated fields, the replication concept page |
| `ARCHITECTURE.md` | source for reader pages | "how Mint compiles", diagnostics |
| `WINDOWS.md` | source for reader pages | troubleshooting, install notes |
| `README.md`, `THIRD_PARTY_NOTICES.md`, `LICENSE` (root) | source for reader pages | home, licence page |
| `ERRORS.md` | generated (`scripts/gen-errors.py` from `data/errors.json`) | the site's catalog is generated from the same JSON |
| `LINTS.md` | generated (`MINT_BLESS=1 cargo test -p mint-cli lints_document` from `data/lints.json`) | same |
| `PANIC_ALLOWLIST.md` | generated | internal only |
| `DECISIONS.md` | internal only | **not copied.** The limits page restates selected decisions in plain words and links to the file on GitHub |
| `PROGRESS.md`, `PROGRESS_ARCHIVE.md`, `STUDIO_TODO.md` | internal only | the source of every number and Studio fact; linked on GitHub from the verification page |
| `MINT_*_PLAN.md` (14 files), `REPLICATION_NEXT.md`, `feasibility-report.md`, `parser-gaps.md`, `roblox-runservice-events.md` | internal only | not published |

Links "on GitHub" work for a reader only while the repository is public (M0.6).

Contradictions and stale statements found (code and tool output on one side, a document on the other). None is fixed in this round except where a milestone of the plan edits the same file; all are under Deferred:
1. `README.md` "Command line" lists eight forms and leaves out `mint lints` and `mint lsp`; both exist (`crates/mint-cli/src/main.rs`, the usage line of `mint --help`).
2. The usage text of `mint build` (`[--target roblox|lune] [--mode debug|release] [--deny-warnings] [--verbose]`) does not name `--watch`, which the code accepts (`main.rs` line 181) and `README.md` documents; `README.md` in turn does not name `--verbose`.
3. `docs/GETTING_STARTED.md` says the full gate takes "about 13 minutes"; the gates of Rounds 8 and 9 took about 35 minutes in the sandbox.
4. `docs/GETTING_STARTED.md` "Verification status" ends with Round 4 (Windows, Studio 0.745.0.7451137); the Round 9 sitting (Studio 0.748.0.7481526 through Vinegar on Linux) is only in `README.md`, `STUDIO_TODO.md` and `PROGRESS.md`.
5. `docs/MINT_IMPLEMENTATION_PLAN.md` section 0.4 names Node 20.20.2 and Python 3.13; the sandbox has Node 22.22.3 and Python 3.11.2 (a historical plan; nothing depends on it).
6. `mint doctor` exits 2 in this sandbox with "rojo expected 7.7.1, found Rojo 7.7.0": the sandbox has the fallback Rojo. Not a contradiction in the documents, but the get-started test (M4) cannot require `mint doctor` to pass here.
7. The owner name has two spellings (M0.1).
8. `docs/LANGUAGE.md` does not mention six keys the config parser accepts (`mode`, `defaultSide`, `registry`, `registryName`, `definitions`, `allowFakeVendor`) by name in backticks; `README.md` covers four of them. The generated `mint.config` page (M2) lists all 35 lines of `data/default.config` and is checked against the parser's 34 keys plus `lints`.
9. Code fences for Mint code are tagged `luau` in `docs/LANGUAGE.md` and `mint` in `README.md`. The site uses `mint`.

#### M0.3 Highlighting `.mint`

The TextMate grammar is `extension/syntaxes/mint.tmLanguage.json` (`scopeName` `source.mint`, 6.6 KB, generated by `scripts/gen-extension-grammar.py` from `data/keywords.json` and checked by its `--check` in the gate). It includes `source.luau`.

Result: **usable as it is.** VitePress 1.6.4 takes extra grammars in `markdown.languages` (type `LanguageInput[]` in `node_modules/vitepress/dist/node/index.d.ts`). Registered alone it fails with Shiki's error "Missing languages `luau`, required by `mint`"; registered after Shiki's bundled Luau grammar (`import luau from 'shiki/langs/luau.mjs'`, then `languages: [...luau, { ...grammar, name: 'mint', embeddedLangs: ['luau'] }]`) it builds. In the built HTML of a nine-line class, 21 non-blank tokens: none without a scope; `signal`, `var`, `func` get `keyword.control.mint`, types `support.type.luau`, numbers `constant.numeric.luau`, the method call `entity.name.function.luau`; four distinct colours in each of the light and dark themes. The site reads the grammar file from `extension/` at build time, so there is one grammar and no copy. No fallback was needed. No extra dependency: Shiki comes with VitePress.

#### M0.4 Sources of the generated pages

| Reference page | Machine-readable source today | Kept honest by |
|---|---|---|
| Error catalog | `data/errors.json` (127 entries: code, title, explanation, certainty, reason, applicability, fix, example) | generator `--check` |
| Lints | `data/lints.json` (categories and lints); the same as `mint lints --message-format json` | generator `--check` |
| Keywords and annotations | `data/keywords.json` (headers, declarations, body, order, annotations, reservedPluginAnnotations, luau) | generator `--check` |
| CLI | the real program: the usage line of `mint --help` and the usage text each command prints for a wrong argument; exit codes are constants in `crates/mint-cli/src/main.rs` (1 diagnostics, 2 usage, 3 internal error). There is no per-command `--help` | generator `--check` runs the built `mint`; a test compares the exit codes with the source |
| `mint.config` | `data/default.config` (35 lines with their comments), the parser's key list in `crates/mint-core/src/config.rs` | generator `--check`; both lists must agree |
| Plugin config keys | `plugins/*/plugin.config` (two bundled plugins) and the plugin loader | generator `--check` |
| LSP `initializationOptions` | `Options` and `from_json` in `crates/mint-cli/src/lsp/server.rs` (eight keys with defaults and doc comments) | generator `--check` reads the source |
| `mint schema` | the real output of `mint schema` on a file of `examples/` (`schemaVersion` 1) | generator `--check` runs the built `mint` |
| Runtime API | the modules in `runtime/` and `plugins/*/` (15 and 2 files). They have explanatory comments but no doc comments per function | no structured source: the page text for each symbol is hand-written in `site/data/runtime-api.json`; the generator reads the exports from the Luau source and fails in both directions (an export without an entry, an entry without an export) |
| Verification table | none today; `data/verification.json` is written in M6 from the repository's records | schema test |
| Language syntax, guides, concepts | none | hand-written; every `mint` block goes through the snippet harness |

#### M0.5 Snippet harness

`scripts/site_snippets.py` (written in this step; `scripts/site_lib.py` holds the shared Markdown parsing). Every `mint` and `luau` block of an English page must carry a mode on its fence; a block without one fails:

| Fence | Meaning |
|---|---|
| `mint check` | a complete file; `mint build` of a project made by the real `mint init` must succeed with no warning (or exactly the warning named by `warn=`) |
| `mint fragment`, `mint fragment=body` | members, or statements; wrapped in a class (and a `func`) and built |
| `mint error=MINT0102` | must fail with exactly that code |
| `mint no-check reason="..."` | not compiled; the reason is required |
| `mint file=<path> lines=a-b` | an excerpt; must equal those lines of the real file |
| `luau generated=<id>` | the Luau the compiler wrote for snippet `<id>`; `--write` fills it, `--check` compares it |
| `luau generated-file=<example>:<path under out/>` | a file of a built example project |
| `luau file=<path>`, `luau hand` | an excerpt of a real file; hand-written Luau shown for comparison |
| `text diagnostic=<id>` | what `mint build` printed for snippet `<id>` |

Generated Luau is never typed: the harness writes it into the page from the compiler's output (`--write`), the page is committed, and the gate (`--check`) rebuilds and compares. This is "produced by the real compiler", at generation time rather than inside the VitePress build, so that the Pages workflow needs only Node (D168). VitePress ignores the extra words on a fence: they do not appear in the built HTML (checked). Release mode is the default for shown output (shorter, no debug lines); `mode=debug` selects the other.

Proved on a page with three real snippets and their derived blocks (a `Counter` class with its generated Luau, a body fragment, an `error=MINT0102` snippet with its diagnostic, an excerpt of `examples/basic/src/common/Score.mint` and of its built output): `--check` exit 0 with "1 check, 1 fragment, 1 error, 1 excerpt, 2 generated, 1 diagnostic, 0 hand, 1 no-check". Four mutations, each exit 1: a syntax error in the class ("does not build"), the error snippet made valid ("expected MINT0102 but the snippet builds"), one changed character in a generated block ("the block differs from its source"), a removed reason ("no-check needs reason").

Not done by the harness: `mint check` (luau-lsp) on each snippet. It takes 2.5 s per project here; snippets are proved to compile, not to pass the type checker, and the pages say so (Deferred).

#### M0.6 GitHub Pages facts

- This repository today: `visibility: private` (GitHub API, `repos/I3yne/Mint-Extension`), `has_pages: false`, owner type `User`. The owner's plan cannot be read with the sandbox's token (`plan: null`; the Pages endpoint answers 403 "Resource not accessible by integration").
- GitHub's documentation source (`data/reusables/gated-features/pages.md`): "GitHub Pages is available in public repositories with GitHub Free and GitHub Free for organizations, and in public and private repositories with GitHub Pro, GitHub Team, GitHub Enterprise Cloud, and GitHub Enterprise Server."
- Same source (`data/reusables/pages/private_pages_are_public_warning.md`): "GitHub Pages sites are publicly available on the internet, even if the repository for the site is private (if your plan or organization allows it)."
- So: as a private repository on a Free account, Pages cannot serve it. The owner either makes the repository public or uses a paid plan; in both cases the site itself is public. Which applies is the owner's to check (`docs/SITE_TODO.md`, M8).
- Clicks: Settings, Pages, "Build and deployment", Source: "GitHub Actions" (VitePress's guide and GitHub's "Configuring a publishing source" page name the same setting).

#### M0.7 i18n

From `docs/en/guide/i18n.md`, `docs/en/reference/default-theme-search.md` and `docs/en/guide/markdown.md` at the tag, and proved on the hello site:
- `locales: { root: { label: 'English', lang: 'en' }, th: { label: 'ภาษาไทย', lang: 'th', ... } }`, the Thai pages in a `th/` directory. Built pages: `<html lang="en" dir="ltr">` and `<html lang="th" dir="ltr">`.
- A locale may override `lang`, `dir`, `title`, `titleTemplate`, `description`, `head` (merged) and `themeConfig` (merged shallowly, so each locale carries its whole nav and sidebar; shared parts stay at the top level).
- The switcher is the default theme's own: with more than one locale it appears in the navbar (the built English page links to `/Mint-Extension/th/`, the Thai page back). With English as `root` there is nothing to redirect; the guide says VitePress does not redirect `/` when every locale has its own directory.
- Search: `themeConfig.search.provider: 'local'`; the strings per locale are under `search.options.locales.<locale>.translations`. The build writes one index per locale (`@localSearchIndexroot`, `@localSearchIndexth`).
- **Thai search needs one setting.** With the default tokenizer a Thai sentence is one token (Thai has no spaces between words): a query for a word inside a sentence finds nothing. `search.options.miniSearch.options.tokenize` with `Intl.Segmenter('th', { granularity: 'word' })` for runs of Thai characters fixes it: the same index then answers `ตาราง` and `จำลอง`. VitePress serializes the function into the page for the browser (`_vp-fn_`). Tested in Node 22 against the built index with MiniSearch; in a browser it relies on `Intl.Segmenter`, which was not run in a browser here (Deferred, with the fallback: without it Thai search matches whole phrases only).
- Labels of the default theme (`outline.label`, `docFooter.prev`, `docFooter.next`, `lastUpdated.text`, `darkModeSwitchLabel`, `sidebarMenuLabel`, `returnToTopLabel`, `langMenuLabel`, the search strings, the 404 texts): VitePress 1.6.4 has no Thai among its own documentation's locales (`en`, `es`, `fa`, `ko`, `pt`, `ru`, `zh`) and no locale package is part of it. Decision: about twenty labels written by hand in the config, no dependency (D169).
- Fonts: the default theme's `--vp-font-family-base` is `"Inter", ui-sans-serif, system-ui, sans-serif, ...`; the Inter files it ships are subsets for Latin, Greek, Cyrillic and Vietnamese, served from the site itself (no external request: the built pages name no `http` URL in `src` or `href`). Inter has no Thai glyphs, so Thai text falls to `ui-sans-serif, system-ui`, the reader's system font. No font is added. How it looks on a given machine was not seen (no browser here).
- One snippet, both locales: a `<<< @/snippets/file.mint` import works from either locale. The site does not use it for page code: the Thai page repeats the block and a check compares it with the English page (Decision 3), and `scripts/site_i18n.py` copies code blocks from the English page so they are never retyped.
- A Thai page that is a note plus `<!--@include: @/reference/errors.md-->` builds, shows the English page's content with its heading anchors (`id="MINT0102"`) and its own Thai title, and the included page's front matter does not leak. This is how generated reference pages and not-yet-translated pages appear in the Thai locale.
- A path outside the source directory in `<<<` builds too, but is not used (the harness's `file=` mode does the same job and is checked in the gate).

#### Owner steps found in M0 (unrun)

1. Check the repository's visibility and plan: Pages needs a public repository, or a paid plan for a private one. The site is public either way.
2. Settings, Pages, Source: "GitHub Actions".
3. After the first deployment, open `https://i3yne.github.io/Mint-Extension/` and its `/th/` half; try the search in Thai in a browser.

## DS M1 Skeleton, theme, CI
- [x] M1.1 `site/` project: `package.json` and lockfile with exact versions, config with `base`, nav and sidebar for the site map from one file, local search, edit links, last updated, 404, favicon, theme overrides.
- [x] M1.2 `.mint` highlighting from the extension's grammar; a home page and one page per section so the map is real.
- [x] M1.3 Locales: root English and `th`, labels, search strings and tokenizer, banners from front matter, `scripts/site_i18n.py` (stubs for pages without a Thai version, code-block sync, the locale checks).
- [x] M1.4 `scripts/site_check.py` (built HTML: `lang`, viewport, no external URL, links) and `scripts/check-site.sh`; decide gate or CI only.
- [x] M1.5 Workflows: a site job on pull requests (artifact, no deploy), deploy on push to `main`; actions pinned by commit.
- [x] M1.6 `site/README.md`, `docs/GETTING_STARTED.md`; both locales build; push; CI.

### DS M1 note

- `site/`: `package.json` with `vitepress` `1.6.4` exactly (`.npmrc` `save-exact=true`), `package-lock.json` (125 packages), pages under `site/pages`, config `site/.vitepress/config.mts` (`base: '/Mint-Extension/'`, `cleanUrls`, `lastUpdated`, local search, edit links to `site/pages/:path` on `main`, a 404 text per locale, `favicon.svg`), theme = default theme plus `custom.css` (brand colour, code font size, Thai line height) and `TranslationBanner.vue`.
- The site map is `site/nav.json`, written once in English; Thai labels come from `site/glossary.json` (`navLabels`), and a label without a Thai text stops the build.
- `.mint` highlighting reads `extension/syntaxes/mint.tmLanguage.json` at build time. The home page's class is highlighted (110 keyword-coloured spans counted in the built Thai home page, which includes the same code).
- Locales: `scripts/site_i18n.py` keeps `site/pages/th` a file-for-file mirror. A page without a translation is a generated stub (front matter `translationOf`, `generated: untranslated` or `reference`, and an include of the English page). The theme draws the banner from `transformPageData`: built `th/start/index.html` carries `data-banner="untranslated"` and a link to `/Mint-Extension/start/`; the English page's switcher leads to `/Mint-Extension/th/start/`. `sourceHash` is a SHA-256 of the English page without the bodies of its code blocks (first 16 hex digits), computed by `site/.vitepress/source-hash.mjs` in the build and by `site_i18n.py` in the check; `--check` compares the two on every page.
- `scripts/site_check.py`: source checks S1 to S4 and built-HTML checks B1 to B7 (listed at the top of the file). The M6 checks (leftover markers, overclaims, sizes) are already in it; their mutations come in M6.
- **Gate or CI only: both.** `scripts/check-site.sh` took 7 s here at this size (build 4 s); it is in `scripts/check-all.sh`, and the new CI job "Docs site" runs the same script and uploads `site/.vitepress/dist` as the artifact `docs-site`.
- Deployment: `.github/workflows/site.yml`, reviewed against VitePress's guide line by line (triggers, the three permissions, concurrency group `pages` without cancelling, build job with checkout, setup-node, configure-pages, `npm ci`, build, upload-pages-artifact; deploy job with the `github-pages` environment and deploy-pages). Three deliberate differences are named in its header: the `site/` paths, actions pinned by commit, and a guard `vars.MINT_PAGES == 'enabled'` so that a push to `main` before Pages is switched on skips instead of failing. **Deployment itself is unrun: it needs the owner's Pages setting.**
- `site/README.md` and a "Documentation site" section in `docs/GETTING_STARTED.md` document the commands.

## DS M2 Generated reference
- [x] M2.1 `scripts/site_gen.py` with `--check`: error catalog, lints, keywords and annotations.
- [x] M2.2 CLI (real usage texts, exit codes), `mint.config` keys, plugin config keys, LSP `initializationOptions`, `mint schema`.
- [x] M2.3 Runtime API: one page per module from the Luau sources plus `site/data/runtime-api.json`, coverage in both directions.
- [x] M2.4 Reference pages in the nav of both locales (Thai labels from the glossary); `scripts/site_selftest.py` with one mutation per generator; full gate.

### DS M2 note

Written 2026-11-29. `scripts/site_gen.py` writes 26 pages (9 reference pages, 17 runtime API pages) and `--check` compares them with what the sources say now; it takes 7 s, most of it the probe builds described below.

| Page | Read from the code or data | Hand-written text (must match in both directions) |
|---|---|---|
| `reference/errors` | `data/errors.json` (127 codes), `data/lints.json` | none |
| `reference/lints` | `data/lints.json` (23 lints, categories), certainty from `data/errors.json` | none |
| `reference/keywords` | `data/keywords.json` | a title and one sentence per group (`site/data/reference.json`) |
| `reference/cli` | the usage line of the built `mint`, the usage text of each command (`mint <cmd> --no-such-flag extra`), flags accepted in `main.rs` but absent from the usage text, the three exit codes from `main.rs` | one text per command and per flag |
| `reference/config` | `data/default.config` (35 keys) compared with the parser's keys in `config.rs` | one text per key |
| `reference/plugins` | the key list and the built-in names in `plugins/mod.rs`, the two `plugin.config` files | one text per key and per built-in |
| `reference/lsp` | `Options`, its defaults and `from_json` in `lsp/server.rs` (8 options; the doc comments are the descriptions) | an addition per option |
| `reference/schema` | real output of `mint schema` on `examples/basic/src/server/ScoreManager.mint`, and the keys seen on every `.mint` file of `examples/` | one text per key |
| `reference/runtime/*` | exports and signatures of `runtime/*.luau` and `plugins/*/*.luau` (132 exports in 17 modules), `runtime/manifest.json`, one probe build per module | `site/data/runtime-api.json`: summary per module, a text per documented export, the rest listed as `internal` |

Findings while writing the generators (all go to the final report):

1. **`TableUtil` cannot be named in a `.mint` file.** `docs/LANGUAGE.md` says Mint imports `TableUtil` when referenced; a build of a file that names it reports `MINT0320`. The compiler's list of names it imports is `Timer`, `Spring`, `TweenHelper` (`builtins.rs`), plus the modules of the enabled plugins, plus `Mint` and `Object`. The runtime index page has a "By name" column that is not written by hand: the generator builds a probe file per module in a project made by `mint init` and records the result; `byName` in the JSON must agree. `Services`, `Replication`, `Pool`, `Signal`, `Binding`, `Scheduler`, `Explain`, `Maid` and `TableUtil` are "no".
2. `mint build` accepts `--watch`, and its usage text does not name it. The CLI page lists it with that remark (found by comparing the flags in `main.rs` with the usage text).
3. `allowFakeVendor` is parsed and no code reads it (`grep` finds it only in `config.rs`). The config page says so.
4. There is no `--help`: `mint --help` prints the usage line and exits with 2. The page says so.
5. The examples of the error catalog are not compiled by anything; the page says so (Deferred: an `error=` check per catalog example).
6. Doc comments of `Options` refer to decision numbers and file names; the generator strips `(Dnnn)` and ``(`file.rs`)``.

The snippet harness skips pages with `generatedBy` in the front matter: their content is proved by `site_gen.py --check`.

`scripts/site_selftest.py` copies what the checks read to a temporary directory and applies one mutation at a time; each must make its check exit with 1 and name the problem. 19 mutations of the generators ran and all failed their check (36 s): a title in `errors.json`; a default level in `lints.json`; a keyword added; a keyword group without text; an exit code in `main.rs`; text for a command that does not exist; a flag without text; a key only in `default.config`; a config key without text; a new plugin key in the loader; an LSP option renamed; an LSP default changed; a schema key without text; a runtime export added; one removed; a signature changed; `byName` contradicted; a new runtime module; a generated page edited by hand. The cases for the locale, the sources, the snippets and the built HTML are written and run from M6 on, when the pages they mutate exist.

**State of the tree after this commit:** `site/nav.json` already holds the whole site map (58 entries), and the generated pages link to guide and concept pages. Until M3 to M5 add those pages, `site_check.py --sources` reports S4 and the VitePress build stops at dead links. `site_gen.py --check` and `site_snippets.py --check` pass. This is the planned order, not a regression; `check-site.sh` is green again when the last linked page exists (M5).

Page names fixed by the nav (so that links can be written now): `start/{index,first-project,layout,studio,troubleshooting}`, `guide/{index,classes,systems,components,signals,tags,pooling,timers,input,remotes,replicated-fields,views,debugging,lints,editor,from-luau,from-gdscript}`, `concepts/{index,compilation,lifecycle,replication,security,performance,glossary}`, `reference/{index,language,keywords,runtime/,cli,config,plugins,lints,errors,lsp,schema}`, `examples/{index,basic,shop,combat,arena,explain,replication-measure}`, `project/{index,verification,limits,decisions,contributing,license}`.

## DS M3 Language and concept pages
- [x] M3.1 `reference/language`: every construct with a checked snippet; generated Luau for the main ones.
- [x] M3.2 Concept pages: `compilation`, `lifecycle`, `replication`, `security`, `performance` (numbers with their records).
- [x] M3.3 `concepts/glossary`.

## DS M4 Guides
- [x] M4.1 Get started pages and `scripts/site_firstrun.py` (the guide's own commands and files build in a temporary project).
- [x] M4.2 Feature guides: classes, systems, components, signals, tags, pooling, timers, input, remotes, replicated fields, views.
- [x] M4.3 `guide/debugging` and `guide/lints`.
- [x] M4.4 `guide/editor`.
- [x] M4.5 `guide/from-luau`, `guide/from-gdscript`.
- [x] M4.6 `start/troubleshooting`.

## DS M5 Examples
- [x] M5.1 One walkthrough per example project, excerpts read from the real files, generated Luau from the build.

## DS M6 Verification status, limits, quality
- [x] M6.1 `data/verification.json`, generated page, README table, schema check.
- [x] M6.2 `project/limits`, `project/decisions`, `project/contributing`, `project/license`.
- [x] M6.3 Quality checks in the gate, one mutation per check (`site_selftest.py` complete).

## DS M7 Thai translation
- [x] M7.1 Locale wiring complete (404, labels, banners).
- [x] M7.2 Translations by group: home and get started; concepts; guides; examples; project and troubleshooting.
- [x] M7.3 `docs/SITE_THAI_REVIEW.md` (generated review aid).

## DS M8 Wrap-up
- [x] M8.1 D172 and later decisions logged; `docs/SITE_TODO.md`; README link; Deferred list.
- [ ] M8.2 Full gate green; CI green on the pushed head; final report. Do not merge. **Half done:** the full gate is green (below); CI has not run and cannot until the owner's GitHub billing is fixed, so the box stays open. Merged at the owner's request in that state.

### DS M3 to M6 note (pages)

**Written.** 44 English pages exist now, and every page that `site/nav.json` names. Hand-written: `reference/language` (32 compiled snippets, 5 generated-Luau blocks), 7 concept pages, 5 get-started pages, 17 guides, 7 example pages, 5 project pages. Generated: the 26 reference pages of M2 and `project/verification` (from `data/verification.json`, 16 features, 6 Studio sittings). The README has the short verification table between two marker lines; `site_gen.py --check` fails when it is edited.

**Checks at this point** (`59802a9` plus the commits of this note): `site_gen.py --check` 27 pages current; `site_snippets.py --check` 44 pages: 70 check, 5 fragment, 2 error, 16 excerpt, 22 generated, 1 diagnostic, 2 hand, 1 no-check; `site_firstrun.py` 5 commands, 1 file written, 4 comparisons; `site_check.py --sources` ok (142 Markdown files); VitePress build 13 s; `site_check.py --built` ok: 71 English and 71 Thai pages, 11,206 internal links, 1,904 anchors, largest page 276 KB, whole site 15,286 KB. The site build is green again (it was red from M2 until the linked pages existed).

**The first-run test** (`scripts/site_firstrun.py`): the commands of `start/first-project.md` are run in a temporary directory with the compiler under test; the file the guide shows as written by `mint init` must equal the real one; the output and the file list shown must equal what the commands print and write. Blocks that need Rojo or luau-lsp are skipped and reported when the tool is not on `PATH` (the CI job "Docs site" has neither). Four mutation cases in `site_selftest.py`.

**A bug in a check, found by the new pages and fixed.** `site_check.py --built` reported 76 dead anchors that exist: a link `../reference/errors#MINT0601` gave the key `guide/../reference/errors.html`, which the table of ids does not have. The path is normalised now. The error was on the safe side (a false failure, not a missed one).

**Claims I wrote from memory and that the compiler or the records refuted** (each corrected before the commit; listed because the same mistakes are likely in older documents):
1. A bare `Destroy()` in a method does not compile (`MINT0320 unknown name 'Destroy'`); `self:Destroy()` does. `README.md` shows the bare form in its first example, and names its parent class `Actor`, which is a Roblox global and is refused as a class name (`MINT0111`). The README example does not compile as shown.
2. A host cannot handle a component's signal with `on Died()` (`MINT0101 unknown on target`); it connects in `_ready`.
3. `Input.bind`'s third argument is `touchButton`, not "fire even when the interface used the input"; there is no `Input.isDown`. `on Input.X` on the server is `MINT0902`, not `MINT0710`.
4. `use-after-destroy` (`MINT2102`) covers classes that are **not** pooled; for a pooled class only `double-destroy-pooled` exists.
5. `table.insert` and `table.remove` on a replicated field, and in-place index and member writes, are marked by the compiler; `replicate(field)` is for changes it cannot see. The comment in `examples/combat/src/server/Enemy.mint` (lines 59 to 61) says the opposite and is stale.
6. Two classes that call each other's remotes are a cycle (`MINT0601`).
7. `mint check --deny-warnings` exits 1 on a fresh `mint init` project (the 15 vendored SignalPlus warnings); `mint build --deny-warnings` exits 0.
8. D068: the metatable check is a sender-side help, not a server-side defence. D106 is about deferring Studio sessions, not a rule about records.

**Verified by a probe, as the pages say:** `.luau` files under `src/` are copied to `out/` byte for byte; `type` aliases, `require` of a plain module and string interpolation work at the top of or inside a `.mint` file; `READY_INTERVAL = 3`, `READY_ATTEMPTS = 10` in `runtime/Replication.luau`.

**Not done here:** M6.3 is ticked only when the full `site_selftest.py` runs; three of its cases need a translated Thai page, which M7 brings.

### DS M7 and M8 note (Thai, wrap-up)

**Thai locale.** 71 Thai pages: 43 translated by the agent (`reviewed: false`, banner "machine-assisted translation, not yet reviewed"), 26 generated reference pages kept in English (D167), `th/project/verification` generated with Thai labels around the English notes (D175), and one page not translated: `reference/language` (4,229 words; it shows the English text with the "not translated" notice). No Thai speaker has read any page. `docs/SITE_THAI_REVIEW.md` is the review list (`python3 scripts/site_i18n.py --review`).

**Rules added while translating, each with a mutation in the self-test.**
1. A Thai heading gets another id than the English one, so every `page#anchor` link from another page died in the Thai locale (found by the built-HTML link check on the first translated guide). `site_i18n.py --write` now appends `{#english-id}` to each Thai heading; `--check` compares order, level and anchor; built check B8 compares the ids of the built Thai and English pages.
2. The numbers of the prose of a Thai page must equal those of its English page (plan M7.5). All 43 pages passed when the rule was added.
3. The verification page is not translated by hand. Its notes quote records; both language versions are generated from `data/verification.json`.
4. The overclaim rule (S3) also reads Thai: it refused `รับประกัน` in the Thai limits page (the English "version guarantees" is in a list of things Mint does not have); reworded.

**Corrections to English pages found while translating or checking claims** (each against a measurement or a source, not memory):
- `project/limits`: "no quota on a client's ready handshake" was imprecise. `runtime/Replication.luau`: the server ignores a repeated ready message (one snapshot per player); the 3 s interval and 10 attempts are client code. `docs/REPLICATION_R2.md` line 35 says "rate-limited" and is stale.
- `project/license`: "a vendored library is only written when the project uses it" was wrong for SignalPlus, which a one-class project gets; Trove appears when a class needs a `maid`.
- `start/layout`: the output table said "the two vendored libraries"; and `out/.luaurc` is written by `mint init`, kept by the project's `.gitignore`, and not written again by `mint build` (measured: deleted it, built, it did not come back).
- `examples/combat`: a typo.

**Claims checked and found right** (this session): the `data/verification.json` notes for the sittings `studio-1`, `replication-1`, `round-3`, `round-4` against the status lines of `docs/STUDIO_TODO.md` (S01 to S25, S26 to S38, S51 to S60, the S58 figures 146.94 ops/s and 5877 bytes/s, the Windows data of Round 4); `mint build --verbose` prints the System layers; the `MINT2001` sample equals the catalog's; the inline `mint:allow` coverage rule (`crates/mint-core/src/lints.rs`); the language-server list (`docs/LSP.md`); the limits of Systems, components and views against the titles of the error catalog; "a build with an error writes nothing" (sha256 of `out/` before and after); D048, D049, D050, D083, D090, D094, D100, D150 against `project/decisions`.

**CI.** GitHub starts no job for this repository: every job of the pull request ends after about two seconds with the annotation "The job was not started because recent account payments have failed or your spending limit needs to be increased". That is the owner's account, not the workflows, and nothing in the repository can change it. So **the CI job "Docs site" and `site.yml` have never been executed by GitHub.** What was done instead: (a) both workflow files parse as YAML and every step has `uses` or `run` (PyYAML in a scratch environment); (b) `scripts/check-site.sh`, the one command of the job, was run in a fresh `git clone` of the branch with `PATH=/usr/local/bin:/usr/bin:/bin` (no Rojo, no luau-lsp, no Lune, no cargo; only Node, Python and a built `mint`): exit 0, 55 mutations, two first-run blocks skipped and reported as designed. Not simulated: `actions/setup-node`'s cache, `rustup toolchain install`, the artifact upload, anything in `site.yml`.

**Self-test.** 55 cases, all fail their check as intended (full run, in the fresh clone and in the working tree).

**Full gate of the round.** `scripts/check-all.sh` on `6d98d8c` (the tree equal to that commit), in the sandbox (Rust 1.99.1, luau-lsp 1.70.1, Lune 0.11.1, Rojo 7.7.0 instead of the pinned 7.7.1): exit 0, "All enabled checks passed."; 752 cargo tests, 0 failed; the site part: build 14 s, 71 pages per locale, 55 mutations. The owner has not run the gate on this branch.

## Docs site Deferred / simplified

Owner steps (none run): `docs/SITE_TODO.md`.

Not done, or done in a smaller way than the plan says:
1. **CI green on the pushed head (M8.2): not reached.** See the note above. M8.2 stays unticked for that half.
2. **Deployment: unrun.** Pages is not enabled; the repository is private on a user account.
3. **Thai: `reference/language` is not translated.** Every other prose page is, unreviewed.
4. **Nobody has looked at a rendered page**, in any browser, light or dark, desktop or phone. The checks read HTML.
5. **Thai search in a browser** (`Intl.Segmenter`) is untried; in Node it works.
6. **Snippets are compiled, not type-checked**, except where a block says so. A luau-lsp run per snippet would add minutes.
7. **The examples of the error catalog are not compiled** by anything.
8. **The last step of the first-run page** (open the place file in Studio) has never been run.
9. **Not checked against sources:** the generated pages `reference/errors`, `reference/lints`, `reference/keywords` and most `reference/runtime/*` pages were not read through after generation (their content is the catalogs'); the timing figures quoted in `examples/explain`; the "Verified" sections of `examples/{arena,shop,combat,replication-measure}` beyond the files they excerpt; `guide/from-gdscript` (no Godot source was consulted: it compares from general knowledge of GDScript and may be wrong about Godot); the sitting `replication-2a`, whose record is thin.
10. **The older jobs of `ci.yml`** name actions by tag; only the new jobs pin by commit.

Found and not fixed (outside this round's scope; no compiler or runtime change was allowed):
- `README.md`: the first example does not compile as shown (bare `Destroy()` is `MINT0320`; a class named `Actor` is `MINT0111`). It omits `mint lints`, `mint lsp` and `--verbose`.
- `docs/LANGUAGE.md` says `TableUtil` can be named in a `.mint` file; the compiler refuses it (`MINT0320`). Six config keys are missing there.
- `docs/REPLICATION_R2.md`: line 35 (ready "rate-limited"), and the claim that no Mint output has run in Roblox.
- `examples/combat/src/server/Enemy.mint` lines 59 to 61: the comment says a table needs `replicate(field)`; the compiler marks those writes itself.
- `mint build`'s usage text omits `--watch`. There is no `--help`. `allowFakeVendor` is read by no code.
- `mint check --deny-warnings` exits 1 on a fresh project (15 warnings of vendored SignalPlus); `mint build --deny-warnings` exits 0.
- `mint build` does not write `out/.luaurc` again when it is missing; only `mint init` writes it.
- `mint doctor` exits 2 where Rojo is 7.7.0 instead of 7.7.1.
- `docs/GETTING_STARTED.md`: the gate time and the verification status are older than this round.
- Two spellings of the owner: `I3yne` in URLs, `I3nyx` in `LICENSE` and `README.md`.

# Round 9 — honest runtime errors, nil safety, runtime lints

**Branch:** `arena/f14139ee-mint-extension` (new for this round; branched from `main` @ `395d9f2` "Add Round 9 plan", the remote tip; its parent `d70348b` is the merge commit of pull request 11, parents `8ca6ba5` and `626cd12`).
**Resume point:** Round 9 closed. The owner ran the gate on their machine (exit 0) and the Studio sitting (S65 to S72 PASS in debug and in release; "R9 M7" below). Pull request 12 (branch `arena/f14139ee-mint-extension`) is merged into `main` with a merge commit after the commit that holds this line; the hash is in the pull request, not here. Nothing is in progress. Anything new starts from `main` on a new branch with a new pull request; candidates are under "After Round 9, not started (backlog)" and "Round 9 Deferred / simplified".

Plan: `docs/MINT_ROUND9_PLAN.md`. One full gate (`scripts/check-all.sh`) per milestone. `Cargo.lock` is not touched. No Roblox or Luau error text is written from memory: Luau texts come from the real VM in Lune, Roblox-specific ones are marked unverified until the Studio sitting.

## R9 M0 Spike
- [x] M0.1 Messages from the real Luau VM in Lune for the nil and wrong-type mistakes, and how the traceback maps to `.mint` lines.
- [x] M0.2 Error entry points in generated code and the runtime: which catch, what they print, what S55 and Round 4 prove.
- [x] M0.3 Every runtime warning or error Mint emits today: text, place, debug and release behaviour.
- [x] M0.4 Static nil safety: strictness of generated Luau, `--!strict` pass-through, luau-lsp 1.70.1 on six nil sources, mapped to `.mint`.
- [x] M0.5 The questions only Studio can answer. Spike note complete.

### R9 M0 spike note

Everything in this note was run or read in this sandbox on 2026-11-25. Tools here: luau-lsp 1.70.1, Lune 0.10.5 (`_VERSION` prints `Lune 0.10.5+709`; the plan names 0.11.1, the sandbox has the older fallback), Rojo from `tools/`. Nothing in this note was seen in Studio unless a line says which sitting recorded it.

#### M0.1 Messages from the real Luau VM (Lune)

How it was produced: a Mint class with one method per mistake (now `tests/fixtures/r9-errors/src/Faulty.mint`), built with `mint build --target lune --mode debug`, each method called under `xpcall` with `debug.traceback(nil, 2)` in the handler. The second column is the text after the position prefix, copied from the VM output.

| Mistake (Mint source) | Message from the VM, after `<chunk>:<line>: ` |
|---|---|
| `target.Name`, `target` is nil | `attempt to index nil with 'Name'` |
| `items.missing.Name` (missing key, then index) | `attempt to index nil with 'Name'` |
| `target.Name = 1`, `target` is nil | `attempt to index nil with 'Name'` |
| `target:GetChildren()`, `target` is nil | `attempt to index nil with 'GetChildren'` |
| `s[1]`, `s` is nil | `attempt to index nil with number` |
| `target()` or `items.missing()` | `attempt to call a nil value` |
| `items:Missing()` | `attempt to call missing method 'Missing' of table` |
| `target + 1` | `attempt to perform arithmetic (add) on nil and number` |
| `count + items.missing` | `attempt to perform arithmetic (add) on number and nil` |
| `-nil` | `attempt to perform arithmetic (unm) on nil` |
| `target < 1` | `attempt to compare nil < number` |
| `count < items.missing` | `attempt to compare number < nil` |
| `label .. target` | `attempt to concatenate string with nil` |
| `#target` | `attempt to get length of a nil value` |
| `for _, v in target do` | `attempt to iterate over a nil value` |
| `ipairs(target)` | `invalid argument #1 to 'ipairs' (table expected, got nil)` |
| `table.insert(target, 1)` | `invalid argument #1 to 'insert' (table expected, got nil)` |
| `math.max(1, nil)` | `invalid argument #2 to 'max' (number expected, got nil)` |
| `for i = 1, nil do` | `invalid 'for' limit (number expected, got nil)` |
| `items[target] = 1`, key is nil | `table index is nil` |
| `math.floor(label)`, a string | `invalid argument #1 to 'floor' (number expected, got string)` |
| `string.rep(items, 2)`, a table | `invalid argument #1 to 'rep' (string expected, got table)` |
| `math.floor()` | `missing argument #1 to 'floor' (number expected)` |
| `count.Name`, a number | `attempt to index number with 'Name'` |
| `count()` | `attempt to call a number value` |
| `items()` | `attempt to call a table value` |
| `label + 1`, a string | `attempt to perform arithmetic (add) on string and number` |
| `count < label` | `attempt to compare number < string` |
| `error("custom failure")` | `custom failure` |
| `assert(target, "target must be set")` | `target must be set` |
| `assert(target)` | `assertion failed!` |
| `error({ code = 7 })` | no text: the error value is the table itself, with no position |
| `items.missing` read alone | no error: a missing key reads as nil; the error comes later, where the nil is used |

What else the VM showed:

- **Position prefix.** Every string error raised at level 1 arrives as `<chunk>:<line>: <text>`. In Lune the chunk name is the file path without the extension (`/tmp/r9/m01/out/shared/Faulty:8: attempt to index nil with 'Name'`). `error(text, 0)` has no prefix; `error(text, 2)` carries the caller's line; an error value that is not a string has no prefix at all.
- **`debug.info(1, "s")` inside a module returns the same chunk name the prefix uses** (checked: `/tmp/r9/m01/probe2` in both). A module can therefore record its own chunk name without knowing how the host names chunks.
- **Mapping to `.mint`.** Generated Luau keeps line numbers: line 8 of `Faulty.luau` is line 8 of `Faulty.mint` (`mint map out/shared/Faulty.luau:8` prints `src/Faulty.mint:8:1`). Lines past the end of the source are generated code; the map gives each of them a declaration line (`mint map out/shared/Faulty.luau:110` prints `src/Faulty.mint:1:1`).
- **Traceback.** `debug.traceback(nil, 2)` taken inside the `xpcall` handler lists the throw site first, one frame per line, `<chunk>:<line> function <name>`: for a method that calls another, `Faulty:8 function IndexNil` then `Faulty:104 function Nested`. A traceback taken after `pcall` has returned describes the catching function only; the stack of the throw is gone.
- **A re-raise keeps the text.** `error(message, 0)` after a `pcall` passes the first message through unchanged; `error(message)` puts a second prefix in front.
- **Lune adds its own text in one place.** An error that crosses `coroutine.resume` in Lune comes back as `runtime error: <message>` followed by `stack traceback:`. This wrapper is Lune's, not Luau's.

Unverified (Roblox only, not written from memory, to be collected in the sitting): the chunk name Studio uses in the prefix (the Round 3 record of S31 shows `ServerScriptService.ServerCode.server.Shop:15: boom`, a dotted DataModel path, and S12 and S55 record that the line numbers match the `.mint` lines); every message the engine itself raises (a missing member of an Instance, a wrong property type, a call across the client and server boundary, a destroyed Instance, an infinite yield warning); whether Studio's Luau prints the same texts as the table above (same VM family, but the version differs).

#### M0.2 Error entry points (read in `runtime/`, `plugins/` and the code generator)

"Catches" means Mint wraps the user's function in `pcall` or `xpcall`. Where it does not, the error leaves Mint's code and the host (Roblox, or Lune in tests) reports it; Mint prints nothing and hides nothing.

| Entry point | Where | Caught by | What is printed today | Traceback today |
|---|---|---|---|---|
| Scheduler tick, instance handler (`on Heartbeat` and the other RunService events), debug | `Scheduler.luau` `dispatch` | `pcall` per instance | `warn("Mint scheduler: " .. debug.traceback(message, 2))` | frames of `dispatch` only (taken after `pcall` returned); the throw site is in the message prefix |
| Scheduler tick, instance handler, release | same | one `pcall` per class batch; after a failure, per instance until a clean pass | `Mint scheduler: <message>`, then `Mint scheduler: instance skipped in <Class>: <message>` once per failing instance | none |
| Scheduler tick, System handler (static batch) | same | `pcall` | debug: as the first row; release: `Mint scheduler: <message>` | debug: frames of `dispatch` only |
| Startup phases `PreStartup`, `Startup`, `PostStartup` | `Mint.luau` `runPhases` | `pcall`, each handler in its own thread | `warn("Mint <phase> handler <Class>: <message>")`; debug also `[mint startup] <phase> handler ERROR <Class>: <message>` | none |
| System `_ready` and `on Startup` (dependency layers) | `Mint.luau` `runSystemLayers` | `pcall` | `warn("Mint System startup <Class>: <message>")` | none |
| System `on Shutdown` | `Mint.luau` `runSystemShutdown` | `pcall` | `warn("Mint System shutdown <Class>: <message>")` | none |
| Remote handler, server request, server event, client event | `Net.luau` `handleServer`, `handleClient` | `xpcall`, the handler takes `debug.traceback(nil, 2)` | debug: `warn("[mint net] <Class.Remote> handler error: <message>\n<frames>")`. **Release: nothing is printed**; the error is counted in `Net.stats()[name].errors` and a request returns nil | debug: the real frames, throw site first |
| `@bind` view constructor and view `Destroy` | `Binding.luau` | `pcall` | `warn("Mint binding constructor failed: <message>")`, `warn("Mint binding destroy failed: <message>")` | none |
| Tag-bound component constructor (plugin `component`) | `ComponentService.luau` `attach` | `pcall`, cleans up, then raises the same value again with `error(object, 0)` | nothing by Mint; the host reports the re-raised error | whatever the host prints for the re-raise |
| Reactive `Changed` handler | generated (`codegen.rs`, `component.rs`, `system.rs`) | `pcall` to clear the re-entrancy flag, then `error(__error, 0)` | nothing by Mint | host |
| System handler wrapper with cleanup | generated (`system.rs`) | `pcall`, cleanup, then `error(__mint_error, 0)` | nothing by Mint | host |
| Violation listeners (`Net.Violation`) | `Net.luau` `reportViolation` | `pcall`, result ignored | nothing: a listener that throws is silent, in both modes | none |
| `_init` and field initializers | generated `new` | not caught: runs on the caller's stack | host | host |
| `_ready`, `@ready var`, signal and service-event connections | generated `new`, in `task.spawn` | not caught | host | host |
| Signal handlers (`on Hit(...)`, `signal:Connect`) | vendored SignalPlus, one reusable thread per call | not caught | host | host |
| Service events (`on Players.PlayerAdded`) | `maid:Connect` on the engine's signal | not caught | host | host |
| Timer callbacks | `Timer.luau`, `task.spawn(entry.callback)` | not caught | host | host |
| `_destroy`, owned `Destroy`, maid cleanup | `Object.luau` `Destroy` | not caught: runs on the caller's stack | host | host |
| Pooled objects | `Pool.luau` has no callbacks; the pooled `Destroy` wrapper adds no catch | not caught | host | host |

What earlier sittings prove (from `docs/STUDIO_TODO.md`, not re-run): S12 (passed, Studio 0.745.0.7451137) an uncaught error in a compiled method shows a Studio traceback whose line is the `.mint` line, and `mint map` resolves it. S31 (passed, round 3) a throwing remote handler is contained; the server prints the `[mint net]` warning with frames in debug, the message once; release is silent. S55 (owner-verified 2026-11-16) the top frame of a component error was `ProbeMixin:14`, which `mint map` turns into `ProbeMixin.mint:14:5`.

Two things this inventory shows that the plan asks about:

1. **Release swallows remote handler errors.** This is the recorded design (`docs/REPLICATION.md`, rule 5: "Server handler errors never return to the client"; D067), not an accident, and Round 9 keeps release as it is. It is the one place where an error leaves no line in Output.
2. **`pcall` on the scheduler drops the throw stack.** Measured here in Lune, 1000 calls per round, best of 15: direct call 12 ns, `pcall` 51 ns, `xpcall` with a handler 67 ns per call. Changing the scheduler to `xpcall` to get real frames would add about 16 ns per handler call on the path where nothing fails, so it is not done; the `.mint` line comes from the message prefix instead.

#### M0.3 Runtime diagnostics Mint emits today (read in the runtime and the code generator)

None of these has a code today; the text is all there is. "Debug" means the message exists only in a debug build (a `__debug` flag on the class, `Net.setDebug(true)`, `Replication.setDebug(true)`, or code the generator only emits in debug).

Warnings about how the program uses Mint (the candidates for runtime lints in M4):

| # | Text (placeholders in `<>`) | Emitted by | Debug | Release |
|---|---|---|---|---|
| R1 | `double Destroy on pooled <Class>` | generated pooled `Destroy` | warn | silent, returns |
| R2 | `use after Destroy` + the creation traceback | `Object.luau`, proxy put on a destroyed unpooled object | error at the caller | no proxy: the fields stay readable and writable (corrected in M4, measured; this row said "reads give nil") |
| R3 | `Mint: suppressed reentrant <Field>Changed` | generated reactive write | warn | silent, suppressed |
| R4 | `desync: <Class.field> changed without instrumentation (write via alias or another class?)` | `Replication.audit`, server, once per class and field | warn | not checked |
| R5 | `Mint: reading replicated singleton <System.field> before onReady` | `Replication.singleton` facade, client, once per field | warn | not checked |
| R6 | `replica fields are read-only (server authoritative): cannot assign <key> on <Class> #<id>` and `replicated singleton fields are read-only: cannot assign <System.key>` | `Replication.luau` debug proxies | error at the caller | the write changes the local copy |
| R7 | `Mint: unknown replication class key <key>; skipping it. Known classes: <list>` | `Replication.luau` client apply, once per key | warn | skipped silently |
| R8 | `Mint: unknown replication op <op>` | `Replication.luau`, two places (server filter, client apply) | warn | batch dropped silently |
| R9 | `Mint startup phase <phase> is still running after <t>s (waiting on: <names>)` | `Mint.runPhases`, once per phase | warn | warn |
| R10 | `Mint System startup still running: <names>` | `Mint.runSystemLayers`, once per layer | warn | warn |
| R11 | `Mint System shutdown timed out before all layers started`, `Mint System shutdown timed out waiting for: <names>` | `Mint.runSystemShutdown` | warn | warn |
| R12 | `Mint bootstrap: <name> did not appear within <t>s; requires through it will fail`; in the generated client bootstrap `Mint bootstrap: waiting up to 5s for ReplicatedStorage.<root>` and `Mint bootstrap: ReplicatedStorage.<root> missing after 5s; client modules will fail to load` | `Mint.waitForRoot`; generated client bootstrap | warn | warn |
| R13 | `[mint net] <Remote> from <player>: <reason>`, reason one of `rate limit`, `invalid arguments`, `invalid arguments from server` | `Net.luau` `reportViolation`, throttled per player and remote | warn | silent (listeners of `Net.Violation` still run) |
| R14 | `[mint net] <Remote> never arrived; handler not connected` | `Net.luau` `handleClient` | warn | silent |

Reports of an error in the user's code (the subject of M3, not lints): `Mint scheduler: ...`, `Mint <phase> handler <Class>: ...`, `Mint System startup <Class>: ...`, `Mint System shutdown <Class>: ...`, `[mint net] <Remote> handler error: ...`, `Mint binding constructor failed: ...`, `Mint binding destroy failed: ...` (the table in M0.2 has the modes).

Errors that state a broken contract and are the same in both modes (not lints: lowering one would leave the runtime in a state it does not handle): `remote folder <name> is not available`, `remote <name> is not available`, `invalid arguments for <Remote>` (the calling side validates before sending), `Mint startup has already begun`, `Mint startup is already running`, `Mint lifecycle setup already running or failed; do not retry`, `System <name>._init must not yield`, the replication registration errors (`Mint replication instance id space exhausted`, `invalid singleton class key`, `singleton class must be described before registration`, `duplicate singleton class registration`, `object already registered for replication`, `replicated singleton cannot be unregistered`, `singleton class must be described before facade creation`), `component method collision: <name>`, `component scheduler slot collision`, `Mint.use expects a host and component descriptor`, and the scheduler's `instance batch required` / `cannot add an instance to a static batch` / `cannot remove an instance from a static batch`.

Trace lines, on request only (not diagnostics): `[mint startup] ...` (debug bootstrap), `[mint timer] ...`, `[mint input] ...`, `[mint replication] <class> objects=... ops/s=...` (`replicationReport`).

#### M0.4 Static nil safety today

**What the generated Luau declares.** A `--!strict` on line 1 of a `.mint` file is copied to line 1 of the generated `.luau` (the prologue goes on the line after it), so the file is checked in strict mode. A `.mint` file without it produces a `.luau` with no mode comment. The modules Mint generates itself (class registry, replica facades, remotes, schedule, bootstrap) and the runtime always start with `--!strict`. `mint init` writes `out/.luaurc` with `{"languageMode":"strict"}`; a project not made by `mint init` has none (of the examples only `examples/basic` has a `.luaurc`), and `mint build` does not write one.

**luau-lsp's real options (read in its 1.70.1 source and `--help`, then tried).** The mode of a file is its own hot comment (`--!strict`, `--!nonstrict`, `--!nocheck`), otherwise the `languageMode` of the nearest `.luaurc`, otherwise **nonstrict** (`Frontend.cpp`: `sourceModule.mode.value_or(config.mode)`; `Config.h`: `Mode mode = Mode::Nonstrict`). `luau-lsp analyze` and `luau-lsp lsp` both take `--base-luaurc PATH`, "a .luaurc file which acts as the base default configuration". Tried with `luau-lsp analyze` on files without a hot comment: `--base-luaurc` with `{"languageMode":"strict"}`, a `.luaurc` in the project root, and a `.luaurc` in `out/` each give exactly the findings of `--!strict` in every file; a file's own hot comment still wins over the base file. Other switches that exist: `--flag:NAME=VALUE` (Mint forwards it as `analyzerFlags`), `--no-strict-dm-types` for `analyze`, and the setting `diagnostics.strictDatamodelTypes` for `lsp`. There is no switch that makes a declared non-optional type optional, and none that reports a value of type `any`.

**Six nil sources, on generated output, `luau-lsp analyze --platform=roblox` with the project's definitions and sourcemap.** "old" is `--flag:LuauSolverV2=false`, "new" is `=true`. "no" means no finding at all. `mint check` maps each finding to the `.mint` line and column (for example `src/NilOptional.mint:4:12`).

| # | Nil source (Mint source) | no mode comment, old | no mode comment, new | strict, old | strict, new | Finding |
|---|---|---|---|---|---|---|
| 1 | `local e = Enemy.cast(v); return e.hp` | no | no | **caught** | **caught** | `Value of type 'Enemy?' could be nil` |
| 2 | `var target: Part? = nil`, then `target.Name` | **caught** | no | **caught** | **caught** | `Value of type 'Part?' could be nil` |
| 3 | `has bag := Inventory.new()`, then `bag:Count()` | no | no | no | no | none: the field is typed `Inventory` |
| 4a | client: `local r = Enemy.getById(id); return r.hp` | no | no | no | no | none: see below |
| 4b | client: `ScoreBoard.total + 1`, a replicated System field whose initializer is not a literal | no | no | no | no | none: the field is typed `number` |
| 5a | `part:FindFirstChild("x").Name`, `part` typed `Part` or `Instance` | no | no | **caught** | **caught** | `Value of type 'Instance?' could be nil` |
| 5b | `workspace:FindFirstChild("x").Name` (also through `game:GetService`) | no | no | no | **caught** | old solver types the result `any` |
| 6a | `signal Hit(target: Part?)`, handler uses `target.Name` | **caught** | no | **caught** | **caught** | `Value of type 'Part?' could be nil` |
| 6b | `signal Scored(points: number)`, `Scored:Fire(nil)` | **caught** | no | **caught** | **caught** | `Expected this to be 'number', but got 'nil'` |

Why the rows that are not caught are not caught:

- **No mode comment.** In nonstrict mode the old solver gives an unannotated local the type `any` (rows 1, 5), and the new solver reported nothing at all for these files. Strict mode is what catches them.
- **Row 3, `has`.** The field is set in the constructor before `_init` runs, so there is no "before initialization" inside the class. It is nil after `Destroy`: run in Lune, release gives `attempt to index nil with 'Count'`, debug gives `use after Destroy` with the creation traceback. Nothing static sees this; the type says `Inventory`.
- **Row 4a, the replica facade.** The generated client module declares `function Enemy.getById(id: number): EnemyReplica?`, but the table it lives in is `local Enemy: any = {}` and is returned as it is, so on the client `Enemy.getById(id)` has type `any` (seen with `luau-lsp analyze --annotate`: `local replica:any=Enemy.getById(id)`). This is a gap in what Mint generates, not in luau-lsp.
- **Row 4b, a replicated System field.** The client facade types `total` as `number`. `docs/LANGUAGE.md` and `Replication.singleton` agree that before readiness only literal and shared enum defaults exist on the client; any other initializer reads as nil. Mint knows this from its own declaration (the initializer); luau-lsp cannot. Debug has a runtime warning for it (R5).
- **Row 5b.** With the old solver a child lookup on `workspace` or on a service is `any`, with or without `--no-strict-dm-types`; on a value typed `Part` or `Instance` it is `Instance?` and is caught.

Candidates for M1, from this table: (1) one switch that puts every Mint file in strict mode without editing each file; (2) row 4a, give the facade a type so luau-lsp does the work; (3) row 4b, the one nil source that only Mint's declarations show.

#### M0.5 Questions only Studio can answer (each becomes a probe or a paste-back line in M5)

(After the owner's sitting: questions 1, 3 and 7 are answered, 2 for one text and 6 for the scheduler; 4, 5 and 8 are not seen in Studio. See "R9 M7 note".)

1. Which chunk name does Studio put in front of an error message, and does `debug.info(1, "s")` inside a module return the same string? The lookup from an error to a class depends on the two being equal (they are in Lune).
2. Are the message texts of Studio's Luau the ones in the M0.1 table? The patterns are built from Lune's VM.
3. How does one `warn` with several lines look in Output: one entry or several, is the indentation kept, is a long entry cut?
4. Errors Mint does not catch (`_ready` in `task.spawn`, a signal handler on a SignalPlus thread, a timer callback): does Output show each with its stack, or is any of them lost?
5. An error Mint catches and raises again with `error(value, 0)` (tag-bound component constructor, reactive handler): what does Output show, and is the line still there?
6. Release: a remote handler error prints nothing (the recorded design); the scheduler prints `Mint scheduler: <message>` unchanged. Confirm both.
7. Debug overhead when nothing fails, idle against loaded, on the same machine.
8. The texts of errors the engine itself raises (a missing member of an Instance, a wrong property type, and so on): none is in the pattern table; the sitting collects them.

## R9 M1 Static nil safety
- [x] M1.1 `typeStrict = true` in `mint.config`: `mint check` and `mint lsp` hand luau-lsp a base `.luaurc` with strict mode, so every file without its own mode comment is checked strictly. Tests with the stand-in and with the real luau-lsp.
- [x] M1.2 Row 4a: the generated replica facade gets a type, so `Enemy.getById(id)` is `EnemyReplica?` on a client and luau-lsp reports the unchecked use.
- [x] M1.3 Row 4b: a Mint lint for a replicated System field that reads as nil on a client before readiness although its type is not optional. Fixture, certainty, negative controls.
- [x] M1.4 Docs (`LINTS.md`, `LANGUAGE.md`, `LSP.md`, `ERRORS.md` through the generator), the M0.4 table with the new status, the decision.
- [x] M1.5 Full gate. Passed in two parts. `scripts/check-all.sh` on `fbbcc6e` (the M1.4 tree): formatting, clippy, every test target (722 passed, 9 ignored), the generators, the 20 Zed checks, the snippet and body tests with the real luau-lsp, and the check scripts up to `check-snapshot.sh`, which stopped: `tests/snapshot/manifest.json` held the hashes from before M1.2. The differences were exactly the generated `*Replica.luau` facades of `arena`, `combat` and `replication-measure` (debug and release; the typed return of M1.2) and the two new fixtures. After `scripts/mint-snapshot.py write` (commit `31c1696`), the rest of the script from `check-snapshot.sh` to the end ran and ended with "All enabled checks passed". The script has not passed in one run on one commit; the M2 gate is the next full run. Before this run, `out/` and `.mint/` directories that an earlier trial build had left inside `tests/fixtures/*` and `examples/*` (ignored by Git) were removed, so the gate saw what a clean checkout has.

### R9 M1 note

What M1 changed, measured in this sandbox with luau-lsp 1.70.1 (`/tmp/r9/nil-strict`, both solvers; tests named below).

1. **`typeStrict = true` in `mint.config`** (D161). `mint check` and `mint lsp` hand luau-lsp a base `.luaurc` holding `{"languageMode": "strict"}` (`--base-luaurc`), so every generated file without its own mode comment is checked in strict mode. A file's own first-line `--!strict` or `--!nonstrict` still wins. Nothing is written into the project: `mint check` uses a temporary file and removes it; `mint lsp` keeps one under the cache directory. The key changes what is reported, not what is generated, and is not part of the build cache key. Default `false`.
2. **Row 4a, the replica facade.** The generated `<Class>Replica` module is now returned with a type (`return Enemy :: EnemyReplicaClass`), so on a client `Enemy.getById(id)` is `EnemyReplica?` and luau-lsp reports the unchecked use in strict mode, with both solvers. This is a change in generated code (one type declaration and a cast on the last line; no runtime effect). The `r5-binding-golden` files hold the new ending.
3. **Row 4b, lint `MINT1216` `replicated-read-before-ready`** (category `type`, stage `compile`, default `warn`, certainty `possible`). The one nil source of the table that luau-lsp cannot see and Mint knows from its own declarations. Described below.

The M0.4 table with the status after M1. "strict" now means: the file says `--!strict`, or the project has `typeStrict = true`.

| # | Nil source | no mode comment, old | no mode comment, new | strict, old | strict, new | After M1 |
|---|---|---|---|---|---|---|
| 1 | `Enemy.cast(v).hp` | no | no | caught | caught | unchanged per mode; `typeStrict = true` moves every file into the strict columns |
| 2 | optional field, `target.Name` | caught | no | caught | caught | unchanged |
| 3 | `has` field after `Destroy` | no | no | no | no | **not caught, by anything static.** The type says `Inventory`. Debug builds report `use after Destroy` at run time (R2) |
| 4a | client `Enemy.getById(id).hp` | no | no | **caught** | **caught** | was "no" in all four: `Value of type 'EnemyReplica?' could be nil` |
| 4b | replicated System field read before readiness | **MINT1216** | **MINT1216** | **MINT1216** | **MINT1216** | was "no" in all four; reported by Mint in every mode, luau-lsp still reports nothing |
| 5a | `part:FindFirstChild("x").Name` | no | no | caught | caught | unchanged |
| 5b | `workspace:FindFirstChild("x").Name` | no | no | no (`any`) | caught | unchanged: with the old solver the result is `any` |
| 6a | optional signal parameter | caught | no | caught | caught | unchanged |
| 6b | `Scored:Fire(nil)` for `number` | caught | no | caught | caught | unchanged |

**What `typeStrict` cannot do** (read from luau-lsp's options and source, M0.4): it cannot make a declared non-optional type optional (rows 3 and 4b), it does not report a value of type `any` (row 5b with the old solver, and everything that flows from an untyped parameter), and it does not override a file's own mode comment. It is the same check the owner gets by writing `--!strict` on the first line of every `.mint` file, without editing the files.

**`MINT1216`, exactly.** Reported at a read of `<System>.<field>` in a method, handler or function body of a class that can run on a client (`@client` or shared), when all of these hold:

- `<System>` is a `@server` System with `@replicated var`, and `<field>` is one of them;
- the declared type of the field does not allow nil (`T?`, `any` and `unknown` are skipped);
- the field's initial value is not copied into the client facade: it is neither a literal (number, string, `true`, `false`, a negative number) nor a member of a shared enum. This is the same test (`codegen::constant_initializer`) that decides what the generated facade holds before readiness, so the lint and the generated code cannot disagree;
- the read is not lexically inside one of: a function passed to `<System>.onReady(...)`; the `then` block of `if <System>.isReady() then` (also joined with `and`); the `else` block of `if not <System>.isReady() then`, or the rest of the block after such an `if` whose branch ends in `return`, `break` or `continue`; the rest of the block after `while not <System>.isReady() do ... end` or `repeat ... until <System>.isReady()`.

The rule is lexical. Mint does not follow calls, so a read in a method that is only ever called after readiness is still reported; that is why the certainty is `possible`, the report lists two possible causes ("this line can run before the System is ready", "this line runs only after readiness") and carries no fix. `lints = relaxed` turns it off; `-- mint:allow(replicated-read-before-ready, "reason")` silences one line or one function. Not looked at: field initializers of the reading class, and reads through an alias (`local board = ScoreBoard`).

The fact behind it is tested at run time in `tests/runtime/replication.test.luau` on a generated facade ("Startup sees literal default", "nonconstant table default is nil"); the debug runtime twin is warning R5.

**Tests.** `crates/mint-core/tests/early_read.rs` on the fixture `tests/fixtures/r9-early-read` (three reports at exact places; each condition removed in turn removes exactly its report; each guard removed brings its report back; levels, preset, inline allow; text has possible causes and no fix). `body::spike::facade_read_tests` (every guard form, and what a guard does not cover). `crates/mint-cli/tests/type_strict_real.rs`, against the real luau-lsp: `typeStrict` on and off in `mint check` and `mint lsp`; row 4a; and that luau-lsp reports nothing on the `MINT1216` fixture in strict mode while Mint reports three. `lints_cli.rs` and `lsp_luau.rs` check the `--base-luaurc` argument with the stand-in.

**The examples under `typeStrict = true`** (copies, measured): `basic`, `combat` and `shop` report no type error. `arena` reports 8 in two files: `src/PlayerPositions.mint:8:12` (`Key 'Position' not found in external type 'Instance'`) and `src/ClientEffect.mint` lines 10 to 14 (`Expected type table, got 'nil' instead`) and 19, 20 (`Value of type 'Part?' could be nil`). No example or fixture in the repository triggers `MINT1216` apart from its own fixture. The examples keep `typeStrict` off (see Deferred).

## R9 M2 Runtime explain engine (debug builds only)
- [x] M2.1 `runtime/Explain.luau`: split a VM message into chunk, line and text; classify the text with patterns from the M0.1 table; build possible causes from facts recorded for the class; render the report. Lune test on messages the VM produces for real (`tests/runtime/explain.test.luau`), including "unknown message adds nothing" and "no cause is an order".
- [x] M2.2 Compiler: in debug builds each class module records its facts (fields that can be nil, methods with their lines, the nil sources each method contains); `Explain` joins the runtime closure in debug only. Release output unchanged.
- [x] M2.3 Fixture `tests/fixtures/r9-errors` end to end in Lune (`run.luau`, `scripts/check-r9-errors.sh`): every fault raised by built code, one class per grounded cause, negative controls.
- [x] M2.4 Goldens and snapshot for the changed debug output; proof that release output is byte-identical.
- [x] M2.5 Numbers: debug size added, happy-path cost, error-path cost.
- [x] M2.6 Docs; full gate.

### R9 M2 note

**What exists.** `runtime/Explain.luau` (debug builds only) and `crates/mint-core/src/explain_facts.rs`.

- A debug class module ends with one extra statement (after the last source line, so no `.mint` line moves): it stores a table of facts in `_G.__mintFacts` under its own chunk name (`debug.info(1, "s")`, the text the VM puts in front of an error raised in that module). No `require` is added to a class. Where `_G` is not a table the statement does nothing (added after the first M2 gate, see below).
- A fact is something in a method that can produce nil or an unchecked value, with its line. The compiler finds facts in the Luau it generated, where names are already resolved. Kinds: `<Class>.cast(...)` called; `<Class>.getById(...)` called on a replica facade; a replicated System field read that is nil on a client until ready (the M1.3 set); a `FindFirst...` method called (the type definitions declare `Instance?`); a field read whose type is optional, or `any`, or that has no initial value and no assignment in `_init`; any field read in a pooled class (the pool clears the object on Destroy); a parameter with an optional type; a parameter with no type or `any`.
- `Explain.causes(message)` takes the VM message, finds the class by chunk and the method by line, classifies the text with patterns built from the M0.1 table (`nil`, wrong type, missing method, or unknown), and returns sentences made only from that method's facts: nearest line first, a source whose class declares the indexed key first, at most six. A wrong-type message is explained only by untyped parameters and `any` fields.
- An unknown text, a class without facts, or a line in generated code gives an empty list, and the report says `hints: none; Mint has no hints for this error`.
- `Explain.render` builds the report; `Explain.report` is the same under `pcall` and returns nil when rendering fails. The module prints nothing: the caller owns the output (M3).

A report, from `tests/fixtures/r9-errors` built in debug and run in Lune 0.10.5 (code and entry-point text are placeholders here; M3 gives the real ones):

```
[MINT0000] sample entry point
  where: src/Causes.mint:37, in Causes.Several
  error: /tmp/r9/m2/errs/out/shared/Causes:37: attempt to index nil with 'partner'
  possible causes (Mint cannot tell which applies; check each):
    - `Causes.cast(...)` on line 35 returns nil when its argument is not an instance of Causes; `partner` is a member of that class
    - parameter `value` of `Several` is declared `any`, so a caller can pass nil
    - parameter `amount` of `Several` is declared `number?`
```

(The layout is the one after M3: the VM's message once, on the `error:` line. The M2 commit printed the text there and the whole message again on an `original message:` line.)

**Removed because they could not be grounded.**

- "owned (`has`) field is nil after Destroy": in a debug build a destroyed object that is not pooled raises Mint's own `use after Destroy` on any access (`Object.luau`), so the nil is never seen where Explain exists. Replaced by the pooled-class fact, which is real: `Pool.Put` clears the table.
- "remote handler with an unchecked parameter": `MINT1004` rejects `any` over a remote, and the runtime validates what arrives, so the case cannot occur.
- Mint's own `use after Destroy` text is not in the pattern table: it gets no causes.

**Tests.**

- `tests/runtime/explain.test.luau` (in `tests/runtime/run.luau`): 37 mistakes made for real under `pcall`, each classified; one cause per fact kind; unknown message; generated-code line; report layout; a word check over every cause (no imperative first word, no "should", "must", "need to", "instead", "try", "you"); a renderer that throws gives nil.
- `tests/fixtures/r9-errors` with `scripts/check-r9-errors.sh` (in the gate): 4 classes built by `mint` in debug, 32 faults of `Faulty` and one method per fact kind in `Causes` and `Pooled`, 858 assertions; negative controls (a method with no facts, an unknown message in a class full of facts, a write to an optional field, a fault outside Mint classes, `use after Destroy`); `mint check` clean; both solvers on the Roblox build.
- `crates/mint-core/tests/explain_facts.rs` (5 tests): the facts that need the replication plugin, on the Luau the compiler writes; a comment or a string that looks like a call is not a fact; a write is not a read; release has no module and no facts; switching the mode does not reuse the other mode's artifact.
- Passed only in Lune: all of the above. Unverified until the Studio sitting: that `debug.info(1, "s")` equals the chunk name in a Studio error message, and that `_G` is shared between the modules of one side.

**Release carries none of it.** `tests/snapshot/manifest.json` holds a hash of every generated file of 27 projects in both modes. After M2 no release hash changed except in `r9-errors` itself, whose sources changed. The debug changes are: `shared/Mint/Explain.luau` added, and two lines added to each class module (52 golden files, each exactly +2 lines).

**Numbers** (`scripts/bench-explain.sh --arena`, Lune 0.10.5, sandbox, 2 CPUs; not a Studio prediction).

| What | Value |
|---|---|
| Debug size, engine | `Mint/Explain.luau` 15,011 bytes, once per project |
| Debug size, facts, `examples/arena` | 8,740 bytes over 26 classes (336 bytes per class on average) |
| Debug size, `examples/arena` in total | 272,874 bytes generated Luau; release 246,150 |
| Debug size, facts, `r9-errors` | 2,723 bytes over 4 classes |
| Happy path, per method call | idle 67.5 ns, loaded 69.2 ns, idle again 67.2 ns. The method bodies of the two builds are byte-identical (the script diffs them); the difference is within the spread between runs |
| Load time, per class | 1.72 us once, when the module is required (`Causes`, 12 methods) |
| Error path, per caught error | report with 3 possible causes 13.8 us; report with no hints 8.8 us; a traceback and a concatenation, which is what a catch site does today, 0.36 us |

"Idle" is the same debug build with the two added lines removed from each class.

## R9 M3 Hook and render at Mint-managed entry points
- [x] M3.1 `Explain.caught(print, code, what, message, traceback)`; one hook line marked `-- [mint:explain-hook]` in `Scheduler`, `Mint`, `Net`, `Binding`. A debug build turns the line into a require of `Mint/Explain`; a release build keeps the inert line. The report prints the VM message once, whole.
- [x] M3.2 The catch sites of M0.2 call it: scheduler handlers (debug batches, with the traceback of the raise), start phases, System startup, System shutdown, remote handlers, binding views. Release prints what it printed before.
- [x] M3.3 Codes `MINT2001` to `MINT2006` in `data/errors.json` (stage `runtime`), `docs/ERRORS.md`, `mint explain`.
- [x] M3.4 Lune tests: one per entry-point kind; a renderer that fails does not hide the error; release text unchanged; nothing swallowed; one run through built output.
- [x] M3.5 Docs (which errors are covered and which are not); numbers (frame-handler cost in debug before and after); goldens and snapshot; full gate.

### R9 M3 note

**What exists.** A callback that Mint runs and catches is reported through `Mint/Explain` in a debug build (decision D163; user text in `docs/LANGUAGE.md`, "Errors at run time").

| Code | Catch site | Release prints (unchanged) |
|---|---|---|
| `MINT2001` | `Scheduler.dispatch`, debug batches: class handlers and static (System) handlers | `Mint scheduler: <message>`; `Mint scheduler: instance skipped in <Class>: <message>` |
| `MINT2002` | `Mint.runPhases` | `Mint <phase> handler <name>: <message>` |
| `MINT2003` | `Mint.runSystemLayers` | `Mint System startup <name>: <message>` |
| `MINT2004` | `Mint.runSystemShutdown` | `Mint System shutdown <name>: <message>` |
| `MINT2005` | `Net`: request on the server, event on the server, event on the client | nothing (D067); `Net.stats()` counts it |
| `MINT2006` | `Binding`: view constructor, view `Destroy` | `Mint binding constructor failed: <message>`; `Mint binding destroy failed: <message>` |

- Each of the four modules has one hook line. In release it is `local caught: (...) -> boolean = function() return false end -- [mint:explain-hook]`; a debug build writes `local caught = require(script.Parent.Explain).caught -- [mint:explain-hook]` there. No other line of the module differs between the modes (unit test in `runtime_assets.rs`, both targets).
- A catch site calls `caught(warn, code, what, message, traceback)`; on false it prints the text of the right-hand column. `Explain.caught` returns false when building the report fails.
- The report prints the VM's message once, on the `error:` line. The M2 layout printed it twice.
- Debug batches of the scheduler, the start phases, System startup and shutdown and binding views now call the callback under `xpcall`, so the traceback is the one of the raise. Before, the scheduler's debug traceback was the stack of `dispatch`, and the phases and Systems had none.
- Not hooked, and documented as such: `_init`, field initializers, `_ready`, signal handlers, service events, timers, `_destroy`, pool; and the three places that catch to restore state and raise again (`ComponentService.attach`, reactive `Changed` handlers, System cleanup wrappers).

**Found by the M2 gate and fixed here.** The full gate on the M2 commit (`cdf6e12`) failed in its last step, `scripts/check-r8-arena.sh`: the Studio stand-in (`tests/runtime/arena_studio_harness.luau`) gives modules no `_G`, and the statement that records the facts indexed it (`attempt to index nil with '__mintFacts'`, 6 errors, the probe never finished). Everything before that step passed (742 tests, 0 failed, 9 ignored). Two changes: the statement now does nothing where `_G` is not a table, so recording facts cannot stop a class from loading, and `Explain` keeps working without `_G`; and the stand-in gives each peer its own `_G`, as Roblox does. `tests/fixtures/r9-entry/run.luau` loads a debug class and the engine in an environment without `_G`. Whether `_G` is shared between the ModuleScripts of one peer in Studio is assumed from the documentation and is a probe of the sitting.

**Tests.**

- `tests/runtime/entry_points.test.luau` (in `tests/runtime/run.luau`): seven kinds of callback (class frame handler, System frame handler, Startup handler, System startup, System shutdown, view constructor, view Destroy), each three times: debug wiring (the whole report is compared line by line: header, `.mint` place, message whole and once, cause, traceback whose first frame is the raise), release wiring (the text equals the text printed before Round 9), and a report that fails (the plain text is printed, once). Each also checks that the callbacks after the failing one still ran. Plus an unknown error (`hints: none`) and error values that are not strings.
- `tests/runtime/net.test.luau`: four tests for the three `Net` sites, a failing report, and release.
- `tests/fixtures/r9-entry` with `scripts/check-r9-entry.sh` (in the gate): two classes built by `mint`, the runtime modules the build wrote, loaded with the requires they were written with. Debug: a frame handler and a Startup handler raise and the two reports are compared line by line (40 checks). Release: the old lines (16 checks). A direct call outside any handler raises to its caller and Mint prints nothing. The Roblox build of both modes passes both solvers for `Scheduler`, `Mint` and `Explain`.
- Nine mutations of the runtime were each caught by `entry_points.test.luau` (error swallowed; traceback of `dispatch` instead of the raise; report not printed; printed twice; wrong code; failure hidden when the report fails; message printed twice; `Explain.caught` raising; release text changed). They were run by hand and are not kept as a script.
- `catalog.rs`: the `MINT2xxx` codes in the catalog are exactly the ones the four modules print.
- Passed only in Lune. Unverified until the Studio sitting: the report in Studio's Output, the Studio traceback format inside the report, and `require(script.Parent.Explain)` in a live place.

**Numbers** (`scripts/bench-explain.sh --arena`, Lune 0.10.5, sandbox; not a Studio prediction).

| What | Value |
|---|---|
| Frame handler in a debug build, per object per frame, 1000 objects, no error | before 160 ns, after 186 ns (two alternating runs each: 159.8, 161.8 and 186.4, 185.1). The difference is `xpcall` in place of `pcall` |
| Frame handler in a release build | unchanged code; 63 ns |
| Debug size | `Mint/Explain.luau` 15,668 bytes; `examples/arena` debug 277,536 bytes in total, release 249,701; facts 9,546 bytes over 26 classes |
| Release size | the hook line and the `xpcall` capture add 3,551 bytes over `Scheduler`, `Mint`, `Net` and `Binding` together |
| Per caught error | report with 3 possible causes 13.3 us, with no hints 7.3 us (as in M2) |

**Seen once, not explained.** `lsp_session::files_outside_a_project_and_files_that_are_not_mint` failed once (line 506, the log did not yet contain "not inside a Mint project") in a workspace test run, and passed in the 7 runs after it (1 alone three times, the whole file six times). The test is from Round 7 and nothing in this round touches the server. Explained and fixed in M6 (see the R9 M6 note).

## R9 M4 Runtime lints in the registry
- [x] M4.1 Registry: the fourteen M0.3 diagnostics as lints of stage `runtime` (`MINT2101` to `MINT2114`) in `data/lints.json` and `data/errors.json`; `Stage::Runtime`; `mint lints`, `mint explain`, `docs/ERRORS.md`, `docs/LINTS.md`.
- [x] M4.2 Levels reach the debug output at build time: the table in `Mint/Explain`, one `-- [mint:lint-hook]` line in `Object`, `Replication`, `Mint`, `Net`, and the two reports in generated code. Release unchanged. Cache key.
- [x] M4.3 Tests: a fixture per level on built output (`tests/fixtures/r9-lints`, `scripts/check-r9-lints.sh`), the `forbid` conflict, `mint lints` shows stage `runtime`; module-level tests for `Replication` and `Net`.
- [x] M4.4 Docs (`docs/LANGUAGE.md` "Runtime lints", D164), goldens and snapshot, full gate. The gate also stands for M2.6 and M3.5.

### R9 M4 note

**What exists.** Decision D164; user text in `docs/LANGUAGE.md`, "Runtime lints", which has the table of the fourteen lints with what `deny` does and what a release build does. The codes follow the M0.3 inventory: R1 is `MINT2101`, R14 is `MINT2114`.

- No check was added. Twelve lints default to `warn`; `use-after-destroy` (`MINT2102`) and `replica-write` (`MINT2106`) default to `deny` because they raised an error before.
- Debug builds only. `allow` prints nothing, `warn` prints `[CODE] message`, `deny` and `forbid` raise that text. A release build ignores the levels and is byte for byte what it was, except for one inert line per module (below).
- Mechanism: one line per module marked `-- [mint:lint-hook]`. As written it prints the bare message or hands it back; a debug build replaces it by `local lint = require(script.Parent.Explain).lint`. The module that called `lint` raises what it gets back, so an error has the same top frame as before M4. The levels are one table in `Mint/Explain`, written by the build from `mint.config`.
- `MINT2101` and `MINT2103` are reported by generated code. The build rewrites those two statements in the debug text of a class according to the level; the source map offsets are carried over.
- The levels of the runtime lints are in the build cache key in debug mode. Before this, lint levels never changed generated text, and `Config.lints` is deliberately left out of the key; without the addition a level change would have been served from the cache. `scripts/check-r9-lints.sh` rebuilds one directory with a changed level to prove it is not.
- An inline `mint:allow` that names a runtime lint is `MINT0005`. Presets do not change a runtime lint.

**Corrections to M0.**

- Row R2 of the M0.3 table said that in a release build a read after `Destroy` gives nil. Measured in M4 on a release build of `tests/fixtures/r9-lints`: the read gives the value the object had (99 after `Hurt(1)` on 100), and a write is kept. The table row is corrected in place. Debug with `allow` or `warn` now behaves the same way; before M4 the debug proxy cleared the fields.
- `MINT2103` with `deny`: the error is raised in the thread of the `Changed` handler and is printed by the engine; it does not reach the code that made the first write. This follows from the M0.2 finding that signal handlers run in the signal's own thread, and is what the test expects.

**Found by the gate on the M3 commit, fixed here.** The full gate on `ba324d1` failed in `scripts/check-pool.sh`, debug mode: the loader in `tests/fixtures/pool/run.luau` has a list of runtime module names, `Explain` was not in it, and M3 made `Mint` require `Explain` in a debug build. Everything before that step passed (cargo tests, the golden scripts, `check-r9-errors`, `check-r9-entry`). The M3 check run had used twelve chosen scripts and not the whole gate, so it missed this; the fix is one name in the loader. The same gate run is the reason M3.5 was not ticked on that commit.

**Found by running every gate script on the M4 tree, fixed before the commit.** Five more scripts failed for reasons M3 or M4 introduced:

| Script | Cause | Fix |
|---|---|---|
| `check-data.sh`, `check-tags.sh` | the same loader list as the pool fixture, without `Explain` | one name in `tests/fixtures/data/run.luau` and `tests/fixtures/tags/run.luau` |
| `check-r3-singleton-runtime.sh` | copies named runtime files into a scratch directory; `Explain.luau` was not copied | copied too; the script's mutation strings follow the new call form |
| `check-r9-errors.sh` | its release check greps `out/` for the word `Explain`; M4 comments in `Object` and `Replication`, which ship in release, contained it | comments reworded |
| `check-r9-arena-probe.sh`, `check-session.sh` | the first version of `Explain.lint` called `getfenv()` for `warn`; both harnesses run modules in a sandbox without `getfenv` | `Explain` tests `getfenv ~= nil` and falls back to `print` |
| `check-session.sh`, probe S43 | the first version raised inside `Explain.lint`, so the top traceback frame was `Mint/Explain.luau` and not the user's line | `lint` hands the text back and the module raises (D164, point 2) |

**Two cargo tests failed on the M4 tree; both fixed.**

- `lints::lint_levels_do_not_change_generated_code_or_the_cache` asserted what M4 changes on purpose: `lint.network = allow` now changes the level table in `Mint/Explain.luau`. The test is now `compile_lint_levels_do_not_change_generated_code_or_the_cache` and states the new rule in four parts: compile-time levels change no output file; `lint.network = allow` changes exactly `out/shared/Mint/Explain.luau` in a debug build; a release build is identical under any runtime levels; a compile-time level change recompiles nothing and a runtime level change recompiles.
- `robustness::mutated_projects_never_panic` found a compiler panic that is older than this round. The test picks projects with a fixed seed; the new fixture `r9-lints` lengthened the project list, so the same seed picked other mutations, and round 38 repeated a `func Refresh()` line inside a client class that reads a `@replicated` System (`tests/fixtures/r9-early-read`, `Hud.mint`). `check_replica_writes` in `project_loader.rs` parsed that body before anything had checked that it is Luau, and hit `invariant violated: resolved body already parsed`. The `mint` binary reproduced it. Fix: `body::replication::try_collect_for_root` returns `None` for a body that is not Luau and the check skips it; the build then reports `MINT0301` at `Hud.mint:13:6`. Tests: a unit test with two negative controls and `robustness::a_broken_body_in_a_class_that_reads_a_replicated_system_is_an_error_not_a_panic`. The mutation test also passes with seeds 1 to 6. The other three places with the same invariant text (`reactive.rs`, two in `replication.rs`) are called from code generation, after the body has been parsed; they were not changed and were not audited further.

**Tests.**

| What | Where | Result |
|---|---|---|
| `MINT2101`, `MINT2102`, `MINT2103`, `MINT2109` at the defaults, `allow`, `warn`, `deny`, `forbid`, and in a release build, on code built by `mint` | `tests/fixtures/r9-lints`, `scripts/check-r9-lints.sh` (in the gate) | 29, 23, 29, 28, 28 and 22 checks |
| a level change is not served from the cache | same script | passes |
| `forbid` on a category, lowered for one lint: build fails with `MINT0007` at `mint.config:11`, nothing written | same script | passes |
| inline `mint:allow(use-after-destroy, ...)`: `MINT0005` at the comment | same script and a unit test | passes |
| `mint lints` (text and JSON): 14 lints with stage `runtime` and the project's levels; `mint explain` for each | same script | passes |
| debug and release Roblox builds of the fixture pass both solvers (`Object`, `Mint`, `Explain`, the four classes) | same script | passes |
| `MINT2104`, `MINT2106`, `MINT2107`, `MINT2108` at four levels | `tests/runtime/replication.test.luau` | passes |
| `MINT2113` at five levels (the default included), `MINT2114` at `allow`, `warn`, default | `tests/runtime/net.test.luau` | passes |
| `Explain.lint`: level lookup, text printed or handed back, no `error` call in the engine, output through `print` where there is no `getfenv` | `tests/runtime/explain.test.luau` | passes |
| the read-only error on a replica has its top frame in user code (S43), debug and release | `scripts/check-session.sh` (in the gate, existed before) | passes |
| every `lint("CODE", "default", ...)` call names a runtime lint with the registry default; every runtime lint has a call or is one of the two generated ones; no module prints one of the fourteen messages past the hook | `crates/mint-core/src/lints.rs` | passes |
| release and debug forms of each module differ in the hook lines only | `crates/mint-core/src/runtime_assets.rs` | passes |

- Ten mutations were each caught: four of `Explain.lint` (level ignored, default ignored, code not printed, `deny` hands nothing back), two of `Replication` (replica write not raised, wrong code), two of `Net` (violation not raised, wrong code), and, on a rebuilt `mint`, `Object` not raising use after destroy and `Mint` not raising a slow start phase (both caught by `check-r9-lints.sh`). Run by hand; not kept as a script.
- Not exercised at any level other than as written: `MINT2105`, `MINT2110`, `MINT2111`, `MINT2112`. They use the same call; their plain messages are covered by the tests that existed before.
- Lune only. Unverified until the Studio sitting: that `[CODE] message` appears in Studio's Output at `warn`, that a `deny` error surfaces there with the code, and that `getfenv().warn` is the engine's `warn` inside a ModuleScript (if it is not, the line goes to `print`).


## R9 M5 Studio probes and the one sitting
- [x] M5.1 Probe place `examples/explain` and the probe script, S65 to S72: server only, no attribute, `RESULT` lines and one `PROBE SUMMARY`, every FAIL with a reason, at most eight lines of evidence.
- [x] M5.2 The probe runs in Lune against a stand-in DataModel (`tests/runtime/explain_studio_harness.luau`) in debug and release, with three controls; `scripts/check-r9-studio.sh` is in the gate and also builds the two place files and analyzes the probe with both solvers.
- [x] M5.3 Recipe in `docs/STUDIO_TODO.md` ("Round 9 Studio sitting: UNRUN"): fish, `rojo build` to `.rbxlx`, no live sync; expected output; the table of what is assumed about Studio.
- [x] M5.4 Full gate.

### R9 M5 note

**Nothing here was run in Studio.** The sitting is written and unrun; `docs/STUDIO_TODO.md` has the steps, the expected Output for each build and the form to fill in.

**What exists.**

- `examples/explain`: six small server classes, a Rojo project and `studio/ExplainProbe.server.luau`. One place, two builds (debug, release), started with Run. `mint.config` sets two runtime lints away from their defaults (`use-after-destroy = warn`, `double-destroy-pooled = deny`) so that the sitting also shows a level from the file reaching a debug build.
- Probes S65 to S72 (numbering continues after S64). The table is in `docs/STUDIO_TODO.md`. S65 output readable and build identity; S66 facts in the shared `_G`; S67 known error; S68 unknown error with the "no hints" note; S69 nothing swallowed and nothing repeated; S70 frame-handler cost idle against loaded; S71 a lint at `warn`; S72 a lint at `deny`.
- The probe reads the Output through `LogService.MessageOut`. Around each action it prints a marker and waits for the marker to come back, so it does not depend on how late the Output delivers. If the first marker does not come back within 3 s it stops waiting for the rest: S65 fails with the reason and the probes that need the Output report SKIP.
- `tests/runtime/explain_studio_harness.luau` builds a DataModel from the Rojo project file, loads the built modules under their full names (`ServerScriptService.ServerCode.ProbeTicker`), runs the generated server bootstrap and the real probe script, and fires `Heartbeat` and `MessageOut`.

**Results in Lune** (`bash scripts/check-r9-studio.sh`, exit 0):

| Run | Debug build | Release build |
|---|---|---|
| the probe as it is | 8 PASS | 8 PASS |
| control: `MessageOut` never fires | S65 FAIL `no-MessageOut-within-3s`; S67, S68, S69, S71 SKIP; S66, S70, S72 PASS | S65 FAIL; S67, S68, S69, S71, S72 SKIP; S66, S70 PASS |
| control: the Output loses every scheduler report | S67, S68 FAIL `missing-...`; S69 FAIL `nil-error-swallowed,custom-error-swallowed` | the same three FAIL |
| control: every module has its own `_G` | S66 FAIL `no-shared-_G`; S67 FAIL `missing-where,missing-causes,missing-cause-target,unexpected-no-hints`; S68 FAIL `missing-where`; S69 PASS (the message is still printed) | 8 PASS (a release build does not use `_G`) |

- S70 in Lune on the build machine, 2000 objects, 120 frames each: debug 187 to 235 ns per object per frame, release 68 to 90 ns, over the runs made while writing the probe (other jobs were running on the machine). This agrees with the M3 figures (186 and 63 ns). It says nothing about Studio.
- The script also checks: `mint check` on the place reports exactly one error, the nil read on `ProbeTicker.mint:11` that the probe raises on purpose; both builds report no diagnostic; `rojo build` writes a place file that contains the probe, and the release file contains no `Explain` module and no facts line; the probe passes `luau-lsp analyze` with both solvers; the two line numbers in the probe are the lines in the source; the probe does not call `GetAttribute`.

**Found while writing the harness.** One run in six failed with "cyclic require" of `Mint`: `fs.readFile` yields in Lune, so the bootstrap script asked for a module that the probe script was still loading. The harness now waits for a module that is loading, as the engine does. 25 runs of the control that had failed then passed. This was a fault of the harness, not of Mint.

**Where this departs from the plan, and why.**

- No lockstep: the probes are server only, because every code path they test runs on the server and a client would add a second machine state to the sitting without testing more of Round 9. The Round 3 protocol is not used.
- "Idle against loaded" is measured inside one Heartbeat (the time between the handlers of two marker classes, with 0 and with 2000 objects between them), not as frame time. Frame time in Studio is dominated by the renderer and would hide a difference of 0.2 ms.
- Only `MINT2001` is exercised in Studio. `MINT2002` to `MINT2006` and twelve of the fourteen runtime lints stay Lune-only; the table "Not covered" in `docs/STUDIO_TODO.md` says so. Adding them would need Systems that fail to start and a client, in a sitting that was asked to be short.
- The harness stands in for Studio in exactly the points the sitting is meant to verify (shared `_G`, chunk names, `MessageOut`). A green harness therefore proves that the probe is consistent with Mint as built, and that the probe notices when those points do not hold; it does not prove that they hold.

## R9 M6 Wrap-up
- [x] M6.1 One full gate (`scripts/check-all.sh`) exits 0 on the committed tree; the panic allowlist is unchanged. Twice: on `ac9dcd3` and on `c599d28`.
- [x] M6.2 "Round 9 Deferred / simplified" below is complete; the plan's own section points to it.
- [x] M6.3 CI green on `c599d28`, the last commit of pull request 12 that changes code (all four jobs). The commit after it holds this record, one sentence in `docs/LANGUAGE.md` and one in `README.md`; its CI result is on the pull request and is not written here.
- [x] M6.4 Resume point "Round 9 closed; Studio sitting unrun by owner". The pull request is not merged.

### R9 M6 note

**The gate.** `scripts/check-all.sh` on commit `ac9dcd3` (the M5 commit, the last one that changes anything but documents), in a separate worktree with its own target directory: exit 0, "All enabled checks passed". Cargo tests in that run: 752 passed, 0 failed, 9 ignored (the 9 need the real luau-lsp or Rojo; the gate runs them in separate steps, which passed). All 20 Zed checks passed. `check-r9-errors`, `check-r9-entry`, `check-r9-lints` and `check-r9-studio` are part of it. This one run is the gate for M2.6, M3.5, M4.4 and M5.4.

**Gates before it, all on this branch:**

| Commit | Milestone | Result | Cause |
|---|---|---|---|
| `fbbcc6e`, then `31c1696` | M1 | passed in two parts: the run on `fbbcc6e` stopped at the snapshot check; after the snapshot was rewritten (`31c1696`) the rest of the script ran to the end | the snapshot held the hashes from before M1.2 |
| `cdf6e12` | M2 | exit 1, last step | `check-r8-arena.sh`: the facts statement indexed `_G`, which the arena stand-in does not provide. Fixed in M3 |
| `ba324d1` | M3 | exit 1 | `check-pool.sh`: a fixture loader did not know `Explain`. Fixed in `e554141` |
| `dd3a639` | M4 | exit 1, before the scripts | Zed document check: counts in `docs/ZED.md` stale after four new `.mint` files. Fixed in `ac9dcd3` |
| `ac9dcd3` | M2 to M5 | exit 0 | |
| `c599d28` | M6 (the two test fixes below) | exit 0 | |

Between the last two, every script of the gate was run on the working tree by hand (51 scripts and the Lune test runner, all exit 0 except the snapshot check, which was then rewritten for the new example).

**Panic allowlist.** `data/panic-allowlist.json` is unchanged against `main`: 105 invariant sites, 8 assertions. One invariant moved inside `body/replication.rs` (the fix of the panic described in the M4 note); the count per file is the same.

**CI.** All four jobs passed on `ac9dcd3` (Rust on Linux and on Windows, catalog and extension, Zed extension).

**CI failed on the next commit, `ba22d1a`, which changes documents only.** Two Rust jobs failed, each in a test that fails now and then. Neither test is from this round, and the fault is in the test both times.

| Job | Test | What happened | Cause | Fix |
|---|---|---|---|---|
| Rust (ubuntu-latest) | `lsp_session::files_outside_a_project_and_files_that_are_not_mint`, line 506 | the server's log did not yet hold "not inside a Mint project" | The test reads the server's stderr right after an answer on stdout. Two threads read the two pipes and nothing orders them. Known since Round 8 (its Deferred list) and seen once in M3 of this round | `Client::log_with(text)` in `crates/mint-cli/tests/support/mod.rs` waits up to five seconds for the line. The six places that expect a line in the log use it (four in `lsp_session.rs`, two in `lsp_trace.rs`). Assertions that a line is absent are unchanged |
| Rust (windows-latest) | `vertical_slice::dynamic_tag_calls_require_header_and_respect_shadowing` and `embedded_component_plugin_validates_tags_and_inherited_constructors` | each test saw the other's `Test.mint`: one got an error it did not expect, the other missed the error it expected | `temp()` named a directory by process id and clock. The tests of the file run in parallel in one process, and the Windows clock repeats within 100 ns (the directory name in the log ends in `00`). First time seen | A counter in the name. The same in the unit tests of `crates/mint-core/src/plugins/mod.rs`, which had the same helper |

Controls, run here:

- Log: with a 300 ms delay put into the thread that reads stderr, the old way of reading (no wait) fails three tests of `lsp_session` and `log_with` passes all 17 tests of the two files. Without the delay and under load the old test binary failed 1 run in 60 and the new one 0 in 58, which by itself shows little.
- Directory: with the clock replaced by 0, the 61 tests of `vertical_slice` pass with the counter and 46 fail without it.

No product code changed: four test files and one `#[cfg(test)]` module.

After the fix (`c599d28`): CI passed in all four jobs, and `scripts/check-all.sh` exits 0 with the same counts as on `ac9dcd3` (752 cargo tests passed, 0 failed, 9 ignored; 20 Zed checks; S70 in Lune 220 ns per object per frame in debug and 80 ns in release). One green CI run does not show that a test which failed now and then is fixed; the controls above are the evidence.

**Checked by hand in M6, no test added.**

- Source map and the facts lines. In `tests/fixtures/r9-errors`, `mint map` gives `src/Faulty.mint:83:5` for line 83 of the generated `Faulty.luau` in a debug build and in a release build, so the facts lines (which come after every line of user code) move nothing. The facts lines themselves map to line 1 of the class, like the generated lines around them.
- The `deny` column of the runtime-lints table in `docs/LANGUAGE.md` was read against `runtime/Mint.luau` and `runtime/Replication.luau` for the four lints no test runs at `deny` (`MINT2105`, `MINT2110`, `MINT2111`, `MINT2112`). The table agrees with the source and now says that these four rows are read, not tested.

**Not merged.** Pull request 12 stays open for the owner, who runs the gate and the Studio sitting first.

## R9 M7 The owner's gate and Studio sitting (documents only)
- [x] M7.1 The owner's results recorded in `docs/STUDIO_TODO.md` ("Round 9 Studio sitting") and here: S65 to S72 PASS in the debug file and in the release file; the pasted Output quoted as seen.
- [x] M7.2 The M0.5 questions the sitting asked are marked answered (1, 3, 7; 2 for one text; 6 for the scheduler). What it did not ask stays "not seen in Studio".
- [x] M7.3 The last three lines of the paste explained from the code; table, documents and behaviour compared (they agree); what the paste shows that is worth changing is under Deferred. No code changed.
- [x] M7.4 Backlog "After Round 9, not started" added. Nothing of it is started.
- [x] M7.5 Checks: `python3 scripts/zed_check.py` in the build sandbox: 16 checks pass, the `docs` check among them; 4 did not run there (see the note). **No full gate was run, because only documents changed.** CI on the pushed head and the merge (merge commit, two parents; the rev in `zed/extension.toml` an ancestor of `origin/main`) are in the pull request and in the agent's report, not here.

### R9 M7 note

**What the owner reported.** For the head `4cf37bb` on the owner's machine: install exit 0, clippy exit 0, `scripts/check-all.sh` exit 0. Then the sitting: Studio 0.748.0.7481526 (64bit), run through Vinegar on Linux, server only, Run (F8), no clients. Earlier handoffs name Windows and Studio 0.745.0.7451137; this is what the owner stated now. Recorded on 2026-11-28 by the clock of the build sandbox; the owner gave no date for the sitting.

| Probe | Debug file | Release file |
|---|---|---|
| S65 | PASS `explain_module=true output_readable=true` | PASS `explain_module=false output_readable=true` |
| S66 | PASS `modules=6 key=ServerScriptService.ServerCode.ProbeTicker` | PASS, no facts in a release build |
| S67 | PASS `lines=1 kind=MessageWarning` | PASS `lines=1 kind=MessageWarning` |
| S68 | PASS `lines=8 kind=MessageWarning` | PASS `lines=7 kind=MessageWarning` |
| S69 | PASS `nil_message=1 custom_message=1 handlers_running=true` | the same |
| S70 | PASS `objects=2000 idle_us=2.1 loaded_us=420.7 per_object_ns=209 samples=120/120` | PASS `objects=2000 idle_us=2.4 loaded_us=161.2 per_object_ns=79 samples=120/120` |
| S71 | PASS `reads=70/70 printed=1 kind=MessageWarning` | PASS `reads=70/70 printed=0 kind=none` |
| S72 | PASS, raised at the caller with `[MINT2101]` | PASS, silent in a release build |
| Totals | `PASS=8` of 8 | `PASS=8` of 8 |

The Output of the debug place, as pasted (the owner: all of it in orange, indentation kept):

```
  03:17:52.769  [MINT2001] Mint scheduler: a Heartbeat handler of ProbeTicker raised an error
  where: src/ProbeTicker.mint:11, in ProbeTicker.Heartbeat
  error: ServerScriptService.ServerCode.ProbeTicker:11: attempt to index nil with 'ticks'
  possible causes (Mint cannot tell which applies; check each):
    - field `target` is declared `ProbeTicker?` and is read on line 11; `ticks` is a member of that class
  traceback:
    ServerScriptService.ServerCode.ProbeTicker:11 function __on_Heartbeat_0
    ReplicatedStorage.SharedContent.Mint.Scheduler:83 function dispatch
    ReplicatedStorage.SharedContent.Mint.Scheduler:166  -  Server - Explain:350
  03:17:56.317  [MINT2001] Mint scheduler: a Heartbeat handler of ProbeTicker raised an error
  where: src/ProbeTicker.mint:14, in ProbeTicker.Heartbeat
  error: ServerScriptService.ServerCode.ProbeTicker:14: probe failure 4711, raised on purpose
  hints: none; Mint has no hints for this error
  traceback:
    ServerScriptService.ServerCode.ProbeTicker:14 function __on_Heartbeat_0
    ReplicatedStorage.SharedContent.Mint.Scheduler:83 function dispatch
    ReplicatedStorage.SharedContent.Mint.Scheduler:166  -  Server - Explain:350
  03:18:01.250  [MINT2102] use after Destroy
Mint instance created
ServerScriptService.ExplainProbe:419
```

The owner reads the first two reports as clear, and did not know what the last three lines are.

**The M0.5 questions after the sitting.**

| # | Question | Status |
|---|---|---|
| 1 | chunk name in front of an error, and `debug.info(1, "s")` | answered: the DataModel path of the module (`ServerScriptService.ServerCode.ProbeTicker`); the facts recorded under `debug.info(1, "s")` were found under it (S66) and the error message starts with it (paste) |
| 2 | are the VM's texts the ones from Lune | answered for one text, `attempt to index nil with 'ticks'`; the other texts of M0.1 are not seen in Studio |
| 3 | how a `warn` of several lines looks | answered: one Output entry (S67 `lines=1`), drawn in orange as one block, indentation kept; the time is in front of the first line only; a report of nine lines was not cut |
| 4 | errors Mint does not catch | not seen in Studio |
| 5 | an error Mint catches and raises again | not seen in Studio |
| 6 | release: scheduler line unchanged; a remote handler error prints nothing | scheduler answered by the probe (S67, S68 PASS in release: one plain warning, no code); the release Output was not pasted. The remote half is not seen in Studio |
| 7 | debug overhead when nothing fails | answered as asked: 209 ns per object per frame in debug, 79 ns in release, idle 2.1 and 2.4 us per frame. One run each, one machine. In Lune the last gate gave 220 and 80 |
| 8 | texts of errors the engine itself raises | not seen in Studio |

Still **not seen in Studio**, because the sitting did not ask: errors Mint does not catch; errors Mint catches and raises again; the texts of errors the engine itself raises; `MINT2002` to `MINT2004`; anything on a client (`MINT2005`, `MINT2006` and the replication lints); every runtime lint other than `MINT2101` and `MINT2102`; `MINT2101` at any level but `deny` and `MINT2102` at any level but `warn`. `typeStrict` and the facts were not tried on a real game: the owner has none yet.

**The last three lines of the paste, from the code.** They are one warning with three lines, printed by one call.

| Line in the paste | Where it comes from |
|---|---|
| `[MINT2102] use after Destroy` | `runtime/Object.luau` line 110 calls `lint("MINT2102", "deny", "use after Destroy\n" .. trace)` at the first read or write of a field of a destroyed, unpooled object of a debug class. In a debug build `lint` is `Explain.lint` (`runtime/Explain.luau` line 364), which puts `[MINT2102] ` in front |
| `Mint instance created` | the first line of `trace`. `trace` is the object's `__creationTrace` (`Object.luau` line 103). A debug build sets it in the generated constructor: `(self :: any).__creationTrace = debug.traceback("Mint instance created", 2)` (`crates/mint-core/src/codegen.rs` line 3495). The text is the heading given to `debug.traceback` |
| `ServerScriptService.ExplainProbe:419` | the one frame of that traceback: the code that called `new`. Line 419 of `examples/explain/studio/ExplainProbe.server.luau` is `local enemy = ProbeEnemy.new()`, the object S71 destroys and then reads on lines 425 and 428 |

So the entry says: an object was used after `Destroy`; it is the object created at `ExplainProbe:419`. It does not say where the object was used.

**Is `MINT2102` meant to be a warning in a debug build? Not by default; here, yes.** The default level of `MINT2102` is `deny` (`data/lints.json`; the second argument of the call above), and at `deny` `Explain.lint` returns the text and `Object.luau` line 111 raises it as an error at the reading line. That is the "error" of row R2 in the M0.3 table, which describes the behaviour before Round 9 and is the default now. `examples/explain/mint.config` sets `lint.use-after-destroy = warn` on purpose, "so that the sitting shows a level from this file reaching a debug build" (its comment). At `warn`, `Explain.lint` (lines 368 to 370) prints the text with `warn` and returns nil; `Object.luau` then lets the read through and marks the object as told, so the second read prints nothing.

**Do S71 and the table agree? Yes.** S71 expects, in debug, both reads to return the value and the text to be printed once; the owner got `reads=70/70 printed=1 kind=MessageWarning`. `docs/LANGUAGE.md` ("Runtime lints") gives `deny` as the default of `MINT2102`, says `warn` lets the read through and reports a destroyed object once, and `mint explain MINT2102` shows the three-line shape as its example. Table, documents and behaviour say the same. There is no mismatch to list. What the paste does show is listed under Deferred: the default (`deny`) was not seen in Studio; at `warn` the entry does not name the place of use; and the entry does not explain itself to someone who has not read the catalog, which is what happened here.

**Other things read from the paste.**

- `-  Server - Explain:350` after the last frame of each report is not written by Mint. Line 350 of `runtime/Explain.luau` is the call that prints a report (`print(text)` in `Explain.caught`, where `print` is the `warn` it was given). It reads as Studio naming the script and line that called `warn`. A reading, not checked.
- The traceback in Studio has a third frame, `Scheduler:166` with no function name. Line 166 of `runtime/Scheduler.luau` is the function connected to the RunService event. The Lune sample in `docs/LANGUAGE.md` has two frames.
- S68 counted `lines=8` in debug and `lines=7` in release; S67 counted 1 in both. `lines` is the number of Output entries the probe received between two of its markers. The checks passed and S69 found each message once. What the other entries were is not known: the result line does not list them and the paste does not show them.

**Checks.** `python3 scripts/zed_check.py` in the build sandbox: "16 Zed checks passed; 4 did NOT run". The `docs` check is one of the 16. The four that did not run are `generated` (needs the parser generator) and `compiler`, `sitting-trace`, `sitting-state` (need the `mint` binary): the sandbox was set up anew after M6 and has no Rust toolchain, and none of the four reads a document. The CI job "Zed extension" builds `mint`, installs the generator and runs all 20 on the pushed head. No full gate and no cargo test was run, because only documents changed (`docs/PROGRESS.md`, `docs/STUDIO_TODO.md`, `docs/LANGUAGE.md`, `docs/MINT_ROUND9_PLAN.md`, `README.md`, `examples/explain/README.md`). The last full gate is the owner's, on `4cf37bb`.

### After Round 9, not started (backlog)

Recorded at the owner's request when Round 9 closed. Nothing of it exists and nothing was started.

- **(a) Audit the three other sites with the invariant text of the replica-write panic.** M4 fixed a panic in `check_replica_writes` on a body that is not Luau. The same text, `resolved body already parsed`, is in `crates/mint-core/src/body/reactive.rs` line 151 and in `body/replication.rs` line 254 (`explicit_marks_for_roots`) and line 361 (`collect`). `collect_for_root` (line 375) also still has it, for its remaining caller in `codegen.rs`; the M4 fix gave the check a twin that returns nothing instead. The M4 note says these are reached only after the body has been parsed; that was read, and none was tested with a body that does not parse.
- **(b) Release prints nothing for two kinds of error.** An error in a `@remote` handler (counted in `Net.stats()`, recorded design, D067) and an error in a `Net.Violation` listener (dropped in both modes), M0.2. Decide later whether that stays.
- **(c) The two intermittent tests fixed in M6 rest on simulated controls only** (a delayed log reader, a clock stuck at 0). If `lsp_session` or `vertical_slice` fails again in that way, investigate; do not rerun and move on.
- **(d) Round 8 leftovers.** Z17 way 2 with `zed-sitting.py hints off` has not been run again in Zed. The memory of `mint lsp` and of luau-lsp has not been measured.
- **(e) `mint lsp` on a project of 1,000 classes is not live** (the Round 6 numbers).
- **(f) A live `rojo serve` recipe may now be possible.** Studio runs through Vinegar on the same Linux machine as the build, so a sitting could sync instead of building place files. Not verified, not written, not part of pull request 12.

## Round 9 Deferred / simplified

- **M0 had no full gate of its own.** M0 changed documents and added one fixture directory that nothing referenced yet; `python3 scripts/zed_check.py` was run (20 checks pass after `update-docs`, because the new `.mint` file changes the corpus counts in `docs/ZED.md`). The first full gate of the round is the one at the end of M1.
- **The examples are not made strict (M1).** Under `typeStrict = true`, `examples/arena` reports 8 type errors in `src/PlayerPositions.mint` and `src/ClientEffect.mint` (listed in the M1 note). They are real strict-mode findings in example code. Fixing them changes example sources that the snapshot manifest, the arena goldens and the Studio probes are built on, which is outside this round; the examples keep `typeStrict` off, and the key is documented as opt-in.
- **`MINT1216` is lexical (M1).** It does not follow calls and does not look at field initializers or aliases; a read in a method that only runs after readiness is reported. Certainty `possible` says so. A flow-sensitive version would need the call graph of the client code, which Mint does not build.
- **Row 3 of the nil table stays uncaught statically (M1).** A `has` field used after `Destroy` has a non-optional type by design; no lint was added because Mint cannot know from declarations when `Destroy` has run. The debug runtime check (R2) remains the only report.
- **Three of the gates failed, so M2 and M3 did not each have a green gate of their own.** The gate on the M2 commit (`cdf6e12`) failed in `check-r8-arena.sh` (the facts statement indexed a `_G` that the arena stand-in does not have). The gate on the M3 commit (`ba324d1`) failed in `check-pool.sh` (a fixture loader did not know the new `Explain` module). The first gate on the M4 commit (`dd3a639`) failed in the Zed document check (the counts in `docs/ZED.md` were stale after four new `.mint` files). Each cause was fixed in the next commit and is described in the note of that milestone. M2.6, M3.5 and the M4 boxes were ticked by the first gate that passed, which ran on a later commit. The plan asked for one gate per milestone; what was delivered is one green gate over M2 to M5 together.
- **Not every error is explained (M3).** A report appears only where Mint already caught the error: scheduler handlers, start phases, System startup and shutdown, `@remote` handlers, `@bind` views. `_init`, field initializers, `_ready`, signal handlers, service events, timers, `_destroy` and cleanup tasks are not caught and print what the engine prints. Wrapping them would change when and in which thread an error surfaces, which M0.2 measured and the plan did not ask for. `docs/LANGUAGE.md` lists both sets.
- **Possible causes come from a fixed set of facts (M2).** Optional fields, `cast`, `getById`, `FindFirst...`, replicated System fields, fields without an initial value, pooled classes, optional or untyped parameters. A nil that comes from anywhere else gets "no hints". Two causes from the first draft were removed because no test could make them occur (M2 note).
- **Four runtime lints are tested only as written (M4).** `MINT2105`, `MINT2110`, `MINT2111` and `MINT2112` use the same call as the ten that are tested at every level; no test sets a level for them. Reaching them needs a client that reads before readiness, a System that never finishes starting, a shutdown that times out and a missing folder under a real `WaitForChild`.
- **Runtime lint levels reach generated code by rewriting text (M4, D164).** Two reports are written by the code generator and rewritten afterwards per level. The match is exact (`then warn("<message><identifier>")`); the alternative, passing the levels through the generator, touches about a dozen call sites and was not done.
- **The mutation controls of M4 were run by hand.** Ten mutations of the runtime were each caught by a test; they are listed in the M4 note and are not kept as a script, so nothing reruns them.
- **A compiler panic older than this round was fixed, and its three sibling sites were not audited (M4).** The mutation test found a panic in the replica-write check on a body that is not Luau. That call site now reports the syntax error. The same invariant text exists in three other functions that are called after the body has been parsed; they were left as they are.
- **The Studio sitting covers a part of the round (M5).** The owner ran it after M6 and all eight probes passed in both files (R9 M7). In Studio: `MINT2001`, `MINT2101` at `deny`, `MINT2102` at `warn`, facts in `_G`, the cost of a frame handler, all on a server. Not seen in Studio: `MINT2002` to `MINT2006`, the other twelve runtime lints, the other levels of the two that ran, anything on a client. Every statement about those in Studio is still unverified.
- **Three of the eight Studio questions of M0.5 are not asked in the sitting, and two only in part (M5).** M0.5 said each would become a probe or a paste-back line. Questions 1, 3 and 7 did, and 2 and 6 in part (one message text; the scheduler but not the remote handler). Questions 4, 5 and 8 (errors Mint does not catch, errors Mint raises again, the engine's own texts) did not: they are about what the engine prints for errors that Round 9 does not touch, and each needs its own way to break the place. `docs/STUDIO_TODO.md` has the table.
- **All timings are from Lune on the build sandbox (M2, M3, M5).** 2 CPUs, other jobs running. They are given to compare debug with release on one machine, not as figures for a game. The one Studio figure is S70 of the owner's sitting (209 ns in debug, 79 ns in release, one run each).
- **A test that failed now and then is fixed, but only by reasoning and two controls.** `lsp_session::files_outside_a_project_and_files_that_are_not_mint` failed once in M3 and once in CI in M6; a second pair of tests failed once on Windows in M6. Both causes and fixes are in the R9 M6 note. Neither failure could be made to happen on demand without changing the test, so "fixed" rests on the controls described there, not on a failure rate measured before and after. The Windows fix was never run on Windows except by CI.
- **`MINT2102` at `warn` does not say where the object was used (found in the sitting, R9 M7).** Evidence: the owner's paste shows `[MINT2102] use after Destroy`, `Mint instance created`, `ServerScriptService.ExplainProbe:419`. Line 419 is where the object was created; the reads are on lines 425 and 428 and appear nowhere. At `deny` the error is raised at the reading line (`error(raised, 3)` in `runtime/Object.luau`), so the place of use is in the error; at `warn` only the creation traceback is printed. The text also does not say that the lines after the first are a creation traceback: the owner could not tell what they were. Table, documents and behaviour agree with each other (R9 M7 note), so this is a gap in the message, not a mismatch. Not changed: no code in this pull request.
- **`MINT2102` at its default, `deny`, was not seen in Studio.** The example lowers it to `warn`. The raise at `deny` was seen in Studio for `MINT2101` only (S72).
- **S68 counted 8 Output entries in debug and 7 in release, and the other entries are unknown (R9 M7).** S67 counted 1. The probe passed and each message was found once. The probe does not print what else arrived in that window, so this cannot be answered from the result.
- **The release Output of the sitting was not pasted.** The release results rest on the probe's own result lines.
- **`typeStrict`, `MINT1216` and the possible causes were not tried on a real game.** The owner has none yet. They were tried on the examples and fixtures only.

# Round 8 — snippets, completion and inlay hints (Zed and `mint lsp`)

**Branch:** `arena/bdb32ce1-mint-extension` (new for this round; branched from `main` @ `40d08c1`, which is the remote tip; its parent `370e5b8` is the Round 7.1 merge commit with parents `0ae931b` and `d4ebfed`).
**Resume point:** Round 8 closed. The owner ran the Round 8 sitting (Z11 to Z18) on Zed 1.30.2; all eight items passed, Z17 way 2 in part: one of its two starts is unexplained ("R8 M8" below). The follow-up to that sitting is under "R8 M7"; "R8 M8" corrects its record with documents only, in a pull request of its own after pull request 10. Pull request 10 is merged into `main` with a merge commit (never a squash or rebase: `zed/extension.toml` names the grammar by commit); if you read this on `main`, that merge has happened. Anything new starts from `main` on a new branch with a new pull request. Round 9 is in the backlog below ("Round 9, not started") and must not be started without the owner. What was left out is under "Round 8 Deferred / simplified".

Plan: `docs/MINT_ROUND8_PLAN.md`. One full gate (`scripts/check-all.sh`) per milestone. `Cargo.lock` is not touched.


## R8 M0 Spike
- [x] M0.1 luau-lsp 1.70.1: the raw `initialize` answer; what it offers for completion, signature help, inlay hints; the settings that control hints.
- [x] M0.2 Completion on incomplete text, measured: line complete; line ending in `.` or `:`; half-typed identifier; project broken elsewhere. Options (a), (b), (c) with evidence; the decision.
- [x] M0.3 Zed, from the pinned source and docs: snippets of an extension; completion and inlay hint requests and the settings that gate them; how `initialization_options` and `binary` reach the server. File and line references.
- [x] M0.4 Mapping for edits: a range in generated Luau back to the `.mint` buffer at column level; the ranges that map nowhere.
- [x] M0.5 Spike note here, decisions in `docs/DECISIONS.md`; gate; commit; push.

### R8 M0 spike note

#### M0.1 What luau-lsp 1.70.1 announces

Asked with `python3 scripts/luau-lsp-ask.py PROJECT capabilities` on a built copy of `examples/arena` (the script starts the real luau-lsp the way `mint lsp` does and prints the `initialize` result). Raw, keys sorted:

```json
{
  "capabilities": {
    "callHierarchyProvider": true,
    "codeActionProvider": {
      "codeActionKinds": [
        "quickfix",
        "refactor.extract",
        "refactor.inline",
        "source",
        "source.organizeImports"
      ],
      "resolveProvider": true
    },
    "colorProvider": true,
    "completionProvider": {
      "completionItem": {
        "labelDetailsSupport": true
      },
      "resolveProvider": false,
      "triggerCharacters": [
        ".",
        ":",
        "'",
        "\"",
        "/",
        "\n"
      ]
    },
    "declarationProvider": false,
    "definitionProvider": true,
    "diagnosticProvider": {
      "identifier": "luau",
      "interFileDependencies": true,
      "workspaceDiagnostics": true
    },
    "documentLinkProvider": {
      "resolveProvider": false
    },
    "documentOnTypeFormattingProvider": {
      "firstTriggerCharacter": "{"
    },
    "documentSymbolProvider": true,
    "foldingRangeProvider": true,
    "hoverProvider": true,
    "implementationProvider": false,
    "inlayHintProvider": true,
    "positionEncoding": "utf-8",
    "referencesProvider": true,
    "renameProvider": true,
    "semanticTokensProvider": {
      "full": true,
      "legend": {
        "tokenModifiers": [
          "declaration",
          "definition",
          "readonly",
          "static",
          "deprecated",
          "abstract",
          "async",
          "modification",
          "documentation",
          "defaultLibrary"
        ],
        "tokenTypes": [
          "namespace",
          "type",
          "class",
          "enum",
          "interface",
          "struct",
          "typeParameter",
          "parameter",
          "variable",
          "property",
          "enumMember",
          "event",
          "function",
          "method",
          "macro",
          "keyword",
          "modifier",
          "comment",
          "string",
          "number",
          "regexp",
          "operator",
          "decorator"
        ]
      },
      "range": false
    },
    "signatureHelpProvider": {
      "triggerCharacters": [
        "(",
        ","
      ]
    },
    "textDocumentSync": {
      "change": 2,
      "openClose": true,
      "save": {
        "includeText": false
      },
      "willSave": false,
      "willSaveWaitUntil": false
    },
    "typeDefinitionProvider": true,
    "workspace": {
      "workspaceFolders": {
        "changeNotifications": false,
        "supported": true
      }
    },
    "workspaceSymbolProvider": true
  },
  "serverInfo": {
    "name": "Luau",
    "version": "1.70.1"
  }
}
```

What matters for this round:

- **Completion:** offered; `resolveProvider` is `false`, so there is no `completionItem/resolve` to forward. Trigger characters `.`, `:`, `'`, `"`, `/` and newline (the newline is for its "autocomplete `end`" option, which is off by default: `src/include/LSP/ClientConfiguration.hpp` 183).
- **Signature help:** offered, trigger characters `(` and `,`.
- **Inlay hints:** offered (`inlayHintProvider: true`), but **every kind is off by default** in luau-lsp's settings (`ClientInlayHintsConfiguration`, same file, 84-94: `parameterNames: "none"`, `variableTypes`, `parameterTypes`, `functionReturnTypes` all `false`; `makeInsertable: true`, `typeHintMaxLength: 50`). Measured: 0 hints with the default settings, 137 for `out/server/Enemy.luau` with every kind on. So Mint has to send `inlayHints` settings in its answer to `workspace/configuration`. A type hint carries a `textEdits` entry (insert the type) unless `makeInsertable` is false, and a label part can carry a `location` in another generated file.
- luau-lsp asks for a refresh of the hints when its settings change, if the client says it supports that (`src/Client.cpp` 244-248).

#### M0.2 Completion on incomplete text

Measured with `scripts/luau-lsp-ask.py PROJECT ask STEPS.json` (real luau-lsp 1.70.1, `out/server/Enemy.luau` of the arena example, the text changed in memory) and with `mint build` on a copy of the example.

What Mint does with the text being typed, inside a function body of `src/Enemy.mint`:

| The line | `mint build` |
|---|---|
| `local x = position.` | MINT0301 "expected identifier after `.`"; nothing generated |
| `position.` (a statement) | MINT0301; nothing generated |
| `rad` (half of `radiusDistance`) | MINT0301 "unexpected expression when looking for a statement"; nothing generated |
| `rad()` or `hp = rad` | MINT0320 "unknown name 'rad'"; nothing generated |
| any line, while another file has an error | nothing generated for any file (the pipeline is all or nothing, `build/mod.rs` `run_stages`) |

So the four cases of the plan, for a server that asks luau-lsp only about compiled text (option (b)):

| Case | Text compiles? | (b) answers |
|---|---|---|
| 1. The line is complete | yes, but the request arrives with the keystroke, before the debounce and the check | only if the request waits for the check |
| 2. The line ends in `.` or `:` | no | nothing: this is the case completion exists for |
| 3. Half-typed identifier | no (an unknown name is an error in Mint) | nothing |
| 4. The project is broken elsewhere | no | nothing |

What luau-lsp does when it is given such text (generated text with one line changed):

| Generated line given to luau-lsp | Answer |
|---|---|
| `local x = self.position.X`, cursor at the end | 17 items (`X`, `Y`, `Z`, `lerp`, ...), first answer 2.1 s after start, later ones 15 to 60 ms |
| `local x = self.position.` | the same 17 items |
| `self.` alone on a line | 9 items: `hp`, `position`, `SetHp`, ..., and `Damage`, `distance` from the components |
| `self:` alone on a line | the 6 methods, written without `self` |
| `rad` alone on a line | 517 items: locals, parameters, globals, keywords; **384 of them carry `additionalTextEdits`** (automatic `require` and service imports at the top of the file); 133 with `completion.imports.enabled` false. 10 labels start with `__` (`__mint_Pool`, `__rmark`, ...): names Mint generated |
| `if self.position.` with no `then` | the 17 items |
| `local x = position.` (**the source line copied as it is**, option (a) taken literally) | **0 items**: `position` is a field, and only Mint knows it means `self.position` |
| `local x = workspace.` (the same, for a field that is named like a Roblox global) | **159 items of the global `workspace`: wrong** |
| `local m = math.min(1, ` (signature help) | the signature of `math.min`, second parameter active |
| `self:SetPosition(` (signature help) | no signature |

No item carried a `textEdit`. Function items carry a `command` (`editor.action.triggerParameterHints`, a VS Code command) and a snippet as `insertText`. luau-lsp held 143 MB.

So: **luau-lsp copes with incomplete Luau; what is missing is the generated text for the line being typed, and only the compiler can produce it** (copying the line gives nothing for a field and wrong items when a field has a global's name).

What the compiler accepts when the word at the cursor is replaced by a marker (the marker is a member, or a member of a known global, so MINT0320 does not fire):

| Line typed | Line compiled | Generated |
|---|---|---|
| `local x = position.` | `local x = position.__mint_cursor__()` | `local x = self.position.__mint_cursor__()` |
| `position:` | `position:__mint_cursor__()` | `self.position:__mint_cursor__()` |
| `rad` | `math.__mint_cursor__()` | `math.__mint_cursor__()` |
| `hp = rad` | `hp = math.__mint_cursor__()` | `do local __rold1 = self.hp; self.hp = math.__mint_cursor__(); if self.hp ~= __rold1 then __rmark(self, 0) end end` |
| `SetPosition(Vector3.new(1, ` + closers | `SetPosition(Vector3.new(1, math.__mint_cursor__()))` | `self:SetPosition(Vector3.new(1, math.__mint_cursor__()))` |
| `if position.` | `if position.__mint_cursor__() then end` | `if self.position.__mint_cursor__() then end` |

The marker appears once in the generated text, on the same line, and marks exactly where the cursor is there. Taking the marker (and what was added after it) out again leaves the line as luau-lsp wants it: what the author typed, translated by the compiler.

**Decision (D153): option (a), with the line translated by the compiler instead of copied.** For a completion request inside a function body, `mint lsp` compiles a copy of the buffer in which the word at the cursor is replaced by a marker (plus a short repair: `()`, closing brackets, `then end` or `do end`), takes the marker out of the generated text, gives that text to a **second luau-lsp process** that is used for nothing else, and asks it at the marker's position. If no repaired copy compiles (case 4, or a line the repairs do not cover) the answer is no items from luau-lsp. Option (c) (Mint's own completion, M2) answers in declarations, at once and without a compile. Option (b) alone was rejected: it answers in none of cases 2 to 4.

Why a second process: the text is not the text of any check. Given to the process that produces diagnostics, it would produce diagnostics for text nobody wrote (for this file and for the files that depend on it), and hover and definitions would lose the compiled text they answer from. The second process starts at the first completion request in a body and costs the memory of one more luau-lsp (143 MB measured on the arena example). `"bodyCompletion": false` in the options switches it off.

#### M0.4 Positions in generated code back to `.mint`, at column level

`crates/mint-cli/src/lsp/map.rs` (`Pair::to_source`, D139) already answers for one position: a generated position has a source position only when the source map gives one **and the same word stands at both, at the same offset inside the word**. What that leaves without a source position, on the arena example's `Enemy`:

| Generated range | Why it maps nowhere |
|---|---|
| Line 1 (the prologue: `require`s, the class table, replication descriptor) | generated; the map sends it to line 1 or to a declaration (`remap`) |
| Lines after the last source line (`Destroy`, `new`, `is`, `cast`, the type declarations) | generated for one declaration (`generated` ranges of the map) |
| A `func` line: `function Enemy.SetHp(self: EnemyInternal, value: number)` | rewritten; only a parameter name is found again (`parameter_to_generated`) |
| A `var`, `signal`, `on`, annotation or header line | rewritten, or blank in the output |
| Inside a body line, text Mint inserted: `self.` before a field, `self:` before a method, the wrapper of a replicated write (`do local __rold1 = self.hp; ... __rmark(self, 0) end end`) | the words do not exist in the source |
| Punctuation and blanks | `to_source` compares single punctuation characters, which is weaker than a word; a blank has no place |

Consequences for this round:

- **Completion:** the cursor is found through the marker, not through the map, so it is exact wherever the compiler puts it. An item with a `textEdit` is kept only when its range lies on the cursor's generated line and the text between the range and the cursor is the same in the source line; then the range is the same distance from the cursor in the source. An item with `additionalTextEdits` is dropped (they edit the top of the generated file, which is line 1). Items whose label starts with `__` are dropped (generated names).
- **Inlay hints:** a hint has one position. It is kept when the word character next to it (after it for a parameter name, before it for a type) maps by the word rule, or when it stands on punctuation that is tied to such a word by identical text. Hints on line 1, on generated lines, on declaration lines and next to inserted text are dropped. `textEdits` of a hint are not forwarded (`makeInsertable: false`), and `location`s in label parts are removed, because they point into generated files.

#### M0.3 Zed, read from its source at tag `v1.29.3` (the owner's version) and the docs in that tag

Nothing here was run in Zed. Paths are in `zed-industries/zed`; line numbers are those of the tag.

**Snippets of an extension**

- `docs/src/extensions/snippets.md`: `extension.toml` has a top-level `snippets` key, one path or a list, relative to `extension.toml` (`snippets = ["./snippets/rust.json"]`). `crates/extension/src/extension_manifest.rs` 67-79 (`ExtensionSnippets::Single | Multiple`), 118 (the field); 432-437: without the key, a `snippets.json` next to the manifest is used.
- The file name decides the language: `crates/snippet_provider/src/registry.rs` 44-49 takes the file stem; `crates/snippet_provider/src/lib.rs` 27-33: stem `snippets` is global, any other stem is the key. The editor asks with `language.snippet_scope_id()` (`crates/editor/src/completions.rs` 1229, 1251), which is the language name in lower case without `/` and `\` (`crates/language_core/src/language_name.rs` 61-63). Mint's language is named `Mint`, so the file is `mint.json`.
- Format: the VS Code JSON format, `{ "Name": { "prefix": ..., "body": ..., "description": ... } }` (`crates/snippet_provider/src/format.rs` 66-77). `prefix` and `description` are optional and may be a string or a list; `body` is a string or a list of lines, joined with newlines. Without `prefix` the name is the prefix (`lib.rs` 44-46). `docs/src/snippets.md`: only the first prefix of a list is used.
- Body syntax (`crates/snippet/src/snippet.rs` 45-143): `$N`, `${N}`, `${N:default}` (the default may contain tab stops), `${N|a,b|}` (choices); `\$`, `\\`, `\}` are escapes. After `$` only a number or `{number` is accepted: **a variable such as `$TM_FILENAME_BASE` makes the whole snippet invalid** ("expected an integer"), and an invalid snippet is dropped with a log line (`lib.rs` 51-61, `registry.rs` 50-52).
- **No scopes inside a language.** A snippet file is keyed by language only; the format has no `scope` field and nothing reads one. So "top level only" or "inside a function only" cannot be said in the file (plan M1.2: noted as a limit).
- Snippets are shown in the completion menu; `snippet_sort_order` (`assets/settings/default.json` 338-348, default `"inline"`, `"none"` hides them).

**Completion**

- Zed asks a server only if it announced `completionProvider` (`crates/project/src/lsp_command.rs` 3170-3175) and `completions.lsp` is true for the language (`default.json` 2435-2438, default true).
- When: `show_completions_on_input` (`default.json` 383, default true). A typed character triggers a request when it is a word character or one of the server's `triggerCharacters` (`crates/editor/src/completions.rs` 1524-1550; the characters come from `completion_trigger_characters_for_buffer`, `crates/project/src/lsp_store.rs` 15646-15656).
- What Zed says it supports (`crates/lsp/src/lsp.rs` 979-1023): snippets in items, `insertReplaceSupport`, `labelDetailsSupport`, `resolveSupport` for `additionalTextEdits`, `command`, `detail`, `documentation` (not `textEdit`), list `itemDefaults` (`commitCharacters`, `editRange`, `insertTextMode`, `insertTextFormat`, `data`), `contextSupport`.
- The answer (`lsp_command.rs` 3192-3310): an array or a list. An item with a `textEdit` whose range is not valid in the buffer is dropped, and the list is then treated as incomplete. An item without `textEdit` replaces the word around the cursor with `insertText` or `label`.
- Signature help is announced by Zed (`lsp.rs` 1080-1093).

**Inlay hints**

- Zed asks a server only if it announced `inlayHintProvider` (`lsp_command.rs` 4447-4456) and hints are on: `inlay_hints.enabled` (`default.json` 847-876, **default false**; `show_type_hints`, `show_parameter_hints`, `show_value_hints`, `show_other_hints` default true; `edit_debounce_ms` 700, `scroll_debounce_ms` 50). `editor: toggle inlay hints` switches them for the editor (`crates/editor/src/inlays/inlay_hints.rs` 389-397). The setting can also be given per language under `languages`.
- The request is `textDocument/inlayHint` with a range (`lsp_command.rs` 4473-4487). Zed announces `workspace.inlayHint.refreshSupport` (`lsp.rs` 911-913) and handles `workspace/inlayHint/refresh` from the server (`lsp_store.rs` 1188).

**How `initialization_options` and `binary` reach the server**

- The server's settings are read for the worktree of the buffer: `crates/project/src/manifest_tree/server_tree.rs` 251-296 calls `language_server_settings_for(SettingsLocation { worktree_id, path }, name)`, which is `ProjectSettings::get(Some(location), cx).lsp.get(name)` (`lsp_store.rs` 16994-17000). `lsp` is a key of the project settings (`crates/settings_content/src/project.rs` 44-60; `LspSettings` 274-294 has `binary`, `initialization_options`, `settings`).
- `initialization_options`: the extension's answer (`crates/language_extension/src/extension_lsp_adapter.rs` 306-329; our extension returns `lsp.mint-lsp.initialization_options` unchanged) and then the settings' own value merged over it (`lsp_store.rs` 529, 662-676). The extension reads the settings through `LspSettings::for_worktree`, which asks with the worktree id (`crates/extension_api/src/settings.rs` 19-21; host side `crates/extension_host/src/wasm_host/wit/since_v0_8_0.rs` 952-999).
- `binary`: with `binary.path` set, Zed starts that program with `binary.arguments` and the shell environment plus `binary.env` (`lsp_store.rs` 790-838); otherwise the extension's command, and `binary.arguments` and `binary.env` are still applied (`lsp_store.rs` 881-959).
- **A project's `.zed/settings.json` is applied only to a trusted worktree** (`crates/project/src/project_settings.rs` 1440-1462: untrusted, the file's content is kept pending). An untrusted worktree does not start language servers either (`lsp_store.rs` 540-566), so a project in which `mint lsp` runs is trusted, and by this reading its `.zed/settings.json` reaches the server. This does not explain why `zed-sitting.py trace on` produced no file on the owner's machine (Round 7.2); followed up in M5.
- A change of `binary` or `initialization_options` makes Zed start a new server (`server_tree.rs` 436-442).

## R8 M1 Snippets

- [x] M1.1 Upstream first: the compiler bug a snippet found (an empty `@bind` class generates Luau that luau-lsp rejects); fix, regression test, negative control.
- [x] M1.2 `zed/snippets/mint.json`: the legacy snippets in Zed's format, each checked against `docs/LANGUAGE.md`; `snippets` in `zed/extension.toml`.
- [x] M1.3 Test: every snippet parses by Zed's rules, expands with its defaults into a template, and the project compiles; on demand, `mint check` with the real luau-lsp.
- [x] M1.4 Manifest check in `scripts/zed_check.py` knows the snippet file; `docs/ZED.md` has the list and sitting item Z11.
- [x] M1.5 Gate; commit; push. (The gate ran once, at the end of M2; see M2.7.)

### R8 M1 note

**A compiler bug found by a snippet, fixed first.** A `@client @bind(X)` class with nothing but `func _init()` generated, in a debug build,

```
    self.target = __mint_target
    -- [mint:debug]
    (self :: any).__creationTrace = debug.traceback("Mint instance created", 2)
```

Luau reads the two statements as one call and rejects the module ("Ambiguous syntax: this looks like an argument list for a function call"). `mint build` does not see it, because Mint does not parse the Luau it writes; `mint check` with luau-lsp does. The arena example never hit it because its bind classes have a maid line in between. Fix: the assignment ends in `;` (`codegen.rs`). The unit test `binding_constructor_sets_typed_target_before_init` asserts the `;`; the two golden files `tests/fixtures/r5-binding-golden/*/View.luau` changed by that one character; `scripts/check-r5-binding.sh` passes. A scan of every generated file of the five examples and of the golden fixtures for "a line that starts with `(` after a line that ends in a name" found no second place (the other 72 hits end in a type or in `}`, which Luau does not continue into a call).
Control: with the `;` removed, the unit test fails and the on-demand snippet test fails on "Bind replica".

**Snippets.** 22 entries: the 21 prefixes of the legacy extension plus `var`. What changed from the legacy text, and why:

| Snippet | Legacy text | Why it was wrong | Now |
|---|---|---|---|
| `struct` | default name `Stats` | `MINT0111` class name collides with a Roblox global | `DamageRecord`, field `amount` |
| `match` | `case State.Idle then` | `MINT0811` invalid case list | `case State.Idle` |
| `system` | `on Startup()` and `on Shutdown()`, no side | `MINT1403` Shutdown runs on the server only | `on Startup()` only; `shutdown` is its own snippet |
| `class` and others | `${TM_FILENAME_BASE}` as the default name | Zed's parser has no variables and drops the whole snippet | a plain placeholder |
| all | tab-indented bodies | the language is configured with spaces | four spaces |

**Tests** (`crates/mint-cli/tests/zed_snippets.rs`, 5 that run everywhere, 1 that needs luau-lsp and runs in `scripts/check-all.sh`): the manifest lists the file and the file is named after the language; every body parses by Zed's snippet grammar (copied from Zed `v1.29.3` `crates/snippet/src/snippet.rs`), has a prefix of two or more characters that no other snippet has, tab stops 1..n, no tab character; every snippet has a template and compiles in it with `mint build`; controls: the three legacy bodies above fail with their codes, and `$TM_FILENAME_BASE`, `$name` and an unclosed `${1:` are rejected by the parser. With luau-lsp (`-- --ignored`, in the local gate): `mint check` on all 22, 22 pass with 1.70.1.

**Scopes (plan M1 item 2).** Zed scopes a snippet file by language only (`snippet_scope_id`, the language name); there is no key for "inside a function" or "top level". Every snippet is offered everywhere in a `.mint` file. Noted as a limit in `docs/ZED.md`.

**Not checked:** anything in Zed (Z11). Whether Zed's block auto-indent places a member snippet correctly when the cursor is already indented was read from the source, not seen.

## R8 M2 Mint-side completion

- [x] M2.1 Oracle: what the compiler accepts where, measured by compiling variants of a 15-file project (members, header lines, handlers, reference targets, `has`/`delegates`, `@bind`, `@remote`, statements).
- [x] M2.2 The engine `mint_core::complete`: position to items, from the buffer and the other files' text; no compile.
- [x] M2.3 Property test `crates/mint-core/tests/complete_properties.rs`: every offered item, accepted where it is offered, compiles; a control test for what is left out.
- [x] M2.4 Server: `textDocument/completion`, `completionProvider` announced, text from buffers, the last check, or the disk.
- [x] M2.5 Scripted sessions `crates/mint-cli/tests/lsp_completion.rs`: each context, "returns nothing" cases, a project with errors, unsaved buffers, encodings; negative controls.
- [x] M2.6 `docs/LSP.md` ("Completion"), the limit line in `docs/ZED.md`.
- [x] M2.7 Gate (also closes M1.5); commit; push. The gate passed in two parts. The first run of `scripts/check-all.sh` on `5f74b2a` passed formatting, clippy, every test target, the generators, the Zed checks, the snippet test with the real luau-lsp and `check-slice.sh`, and stopped at `check-snapshot.sh`: `tests/snapshot/manifest.json` still held the hashes from before the M1 change to the generated `@bind` constructor (`self.target = __mint_target;`). The four hashes that differed are the debug and release output of the two `@bind` views of `examples/arena` (`EnemyView`, `PlayerStateView`), the only files that change generates differently. After `scripts/mint-snapshot.py write`, the rest of the script, from `check-snapshot.sh` to the end, was run and ended with "All enabled checks passed". The script has not passed in one run on this commit; the M3 gate is the next full run.

### R8 M2 note

**Where the engine lives.** `crates/mint-core/src/complete.rs`, not the server: the acceptance test has to compile what is offered, and `build::Session` is in `mint-core`. `complete(&Request) -> Option<Answer>` takes the buffer, the cursor (1-based line, column in characters), the other files as (stem, text), `defaultSide` and the plugin set. `None` is "the context is not known"; `Some` with no items is "known, nothing fits". The server (`crates/mint-cli/src/lsp/complete.rs`) gathers the text and writes LSP; it decides nothing.

**How a position is read.** The cursor's line is blanked and the file is summarised line by line (header line, member, body; block depth from `salvage::block_delta`; open brackets; lone annotation lines waiting for a declaration). The words before the cursor on its line then pick the context. Other files are summarised the same way plus `salvage::parse_schema` for members. Nothing is compiled, so it works on text that does not compile. Answers are given only at the end of a line, outside comments and strings.

**A bug in the lenient index, found on the way.** `salvage::block_delta` did not count `match ... end` as a block, so the `end` of a `match` closed the function around it and the lines after it were read as class members (document symbols used the same function). Fixed: a line whose first word is `match` followed by a value opens a block. Test `a_match_statement_does_not_end_the_function_it_is_in`.

**What the compiler accepts (the oracle).** Measured with `mint build` on variants of one project, plugin `replication` on. These are the conditions the engine encodes.

| Declaration | Accepted in | Otherwise |
|---|---|---|
| `var`, `func`, `signal`, `private var`, `private func`, `reactive var`, `on Heartbeat`, `on Startup` | class, System, Component | |
| `has` | class | System, Component: `MINT1315` |
| `requires var`, `requires func` | Component | `MINT1305`; a new one breaks every host (`MINT1308`) |
| `static var`, `static func` | class, System | Component |
| `static reactive var` | nowhere offered | `MINT0721` in a class |
| `@ready var` | class | System, Component; never with `static`, never on a `func` |
| `@replicated var` | explicit `@server` class, System | `MINT1202`; Component `MINT1303` |
| `@remote` + `static func N(player: Player)` | `@server` class or System | shared `MINT1002`; without `player` `MINT1003`; not static `MINT1001` |
| `@remote` or `@remote(to = all)` + `static func N()` | `@client` class | `(to = ...)` on the server `MINT1009`; `player` on the client `MINT1013` |
| `on <event>` | both sides: `Heartbeat`, `PostSimulation`, `PreAnimation`, `PreSimulation`, `Stepped`, `PreStartup`, `Startup`, `PostStartup`; client: `PreRender`, `RenderStepped`; server: `Shutdown` | `MINT0710`; a second handler for one event `MINT0701` |
| `on <Signal>` | own and inherited signals | a used Component's signal `MINT0101` |
| `override func` | a public instance method of the parent | `MINT0211`; without `override` `MINT0210` |

Modifier order for `var` is `private`, `static`, `reactive`; a `func` takes one of `private`, `static`, `override`.

| Header line | Accepted in | Otherwise |
|---|---|---|
| `tags` | class, Component | System `MINT1402` |
| `dynamic tags`, `tracked tags` | class | |
| `pooled` | class without parent or children, not a bind view | System `MINT1401`, view `MINT1501` |
| `service` | everywhere; each name must exist on the class's side (`data/sides.json`) | `MINT0902`; a second `service` or `use` line `MINT0101` |
| `@server`, `@client` | a class with no side yet that nothing else refers to | `MINT0904`, `MINT0903` |
| `@replicated` (class) | explicit `@server` class or System | |
| `@bind(X)` | explicit `@client` class; X a server class that replicates | `MINT1501` |

| Reference | Target | Otherwise |
|---|---|---|
| `extends` | a plain class with no parent, from a file with no children; `System`, `Component` | has a parent `MINT0201`; Component `MINT1312`; interface, enum, struct `MINT0202`; itself `MINT0601`; member collision `MINT0210` |
| `use` | Components, from any side; not in a System or a bind view | `MINT1304`; missing `requires` member `MINT1308` |
| `implements` | interfaces | `MINT1313`; missing method `MINT1314` |
| `has x := C.new()` | classes; not a Component (`MINT1312`), not a System (`MINT1409`), no cycle (`MINT1315`) | |
| `delegates` | public instance methods of C and its parents, each once, no collision with an own member | `MINT1315`, `MINT0101` |

`use`, `implements` and `has` resolve by the name after `className`, never by the file's stem; `extends` accepts either. Sides for `extends` and `has`: a shared class sees shared only (`MINT0903`), a server class not client (`MINT0902`), a client class not server (`MINT0901`).

**The property test.** For each of the 22 files, before each line and after the last, with each of 33 line beginnings (`""`, `"@"`, `"on "`, `"private static "`, `"@ready\n"`, `"has zz9 := Inv.new() delegates Add, "`, and so on): ask; accept every item; finish the declaration the way a user would (after a modifier or keyword the test asks again and takes an item from that answer); compile with the text as an overlay. Result of the last run:

```
5891 positions asked, 1575 with a known context, 4452 projects compiled
accepted by kind: Class 395, ClassAnnotation 52, Component 86, Event 441, Interface 156,
                  Keyword 2811, MemberAnnotation 66, Method 327, Service 33670, Signal 18
0 failures
```

Every one of the ten item kinds and a list of 53 labels must have been accepted at least once, so the test cannot pass by offering nothing. Services are compiled once for each position, all on one line. It takes 2 min 54 s on this 2-CPU machine (the files are shared out to one worker per processor, at most four), 5 min 14 s on one. With the names in function bodies of M3 it is 3 min 11 s to 4 min 7 s; it stays in the default `cargo test` run and in CI.

By design two error codes are allowed after accepting an item, because they are about what the user must write next: `MINT1314` after an `implements` target (the methods), `MINT1308` after a `use` target or a `requires` line (the host's members). An annotation on a line of its own (`"@ready\n"`) is part of a beginning only at positions where the completion offers that annotation; elsewhere the file was wrong before the item was accepted.

The first run that got as far as compiling had 1,494 failing items. What they were, and what changed in the engine (never in the list of allowed codes):

| Failure | Cause | Change |
|---|---|---|
| `service` names, `MINT0902` | services were taken from `data/services.json`, which has no sides | read `data/sides.json`; filter by the class's side |
| `static reactive ` then `var`, `MINT0721` | the modifier chain was checked for order only | `static` excludes `reactive`, `@ready`, `@replicated`, and Components |
| `@bind(` in a shared class, `MINT1501` | targets were listed without asking whether this class can be a view | `bind_fits` |
| `use Mover, `, `delegates Add, ` with a name that does not fit | the names already on the line were not looked at | they must be among the names that fit, or the answer is `None` |
| a member after `@ready` above a `className` line, `MINT0102` | header lines below the cursor were found only while the header was open | every header-like line below counts |
| `local` under a lone `@...` line in a body, `MINT0301` | | no statement keyword under an attribute line |
| `@remote(to = all) ` in a server class, `MINT1009` | arguments of `@remote` were dropped | kept; `(to = ...)` needs a client class |
| a second lone `@replicated` line, `MINT0120` | | a header that says a thing twice gives `None` outside bodies |

The control test `the_compile_step_rejects_what_the_completion_leaves_out` compiles six things the engine does not offer and expects their codes (`MINT0721`, `MINT0710`, `MINT0201`, `MINT1315` twice, `MINT0101`): the compile step of the property test can fail.

**The server.** `completionProvider: {triggerCharacters: ["@"]}`. The answer is always a `CompletionList` with `isIncomplete: false`. Each item: `label`, `kind`, `detail`, `sortText` (the index, so the engine's order is kept), `filterText`, `insertTextFormat: 1`, and a `textEdit` on the cursor's line from the first letter of the typed word to the cursor. Kinds: keyword 14, annotation 10, class and service 7, Component 9, interface 8, signal and event 23, method 2. Text of the other files: open documents from their buffers; the rest from the last check that indexed the project (or the last that compiled); if there is none, because a file has not parsed since the server started, the `.mint` files under `src` on disk. The plugin set is loaded for each request from `mint.config`'s list; one that does not load gives no plugin annotations.

**Session tests** (`lsp_completion.rs`, 11): the capability; line starts (one item compared whole); annotations by class; reference targets; handlers and overrides with parameters; modifiers, services by side, statements; 14 texts and 6 requests that return nothing; a project with errors in the typed file and in another; a project that never compiled; unsaved buffers of other files, a file that exists only in the editor, a closed buffer; UTF-16 and UTF-8 columns with an emoji and CRLF. Controls, each run and restored: without the disk fallback the never-compiled test fails; without the open documents the unsaved test fails (and three others); with columns counted in characters the encoding test fails.

**Other tests.** Unit tests in `complete.rs` (7), one of which asks at every position of 16 awkward texts (non-ASCII names, unclosed brackets, repeated header lines) and at positions outside them: no panic. `lsp_fuzz.rs` now sends `textDocument/completion` with random positions.

**The `doctest failed` line of `cargo test -p mint-core`** (seen before the M1 commit) is this sandbox: `rustdoc` is not installed ("could not execute process `rustdoc`: No such file or directory"). The crate has no doctest; the gate does not run that target.

**Measured for D153:** one `Session::check` after a one-file change in the 15-file oracle project takes 47 to 49 ms in a debug build (2 classes compiled, 13 reused; `emit_classes` 36 to 38 ms of it). The first check takes 439 ms.

**Not offered, and why.** Members inside `enum`, `struct` and `interface` files (not measured). `Object` after `extends` (it compiles; nobody writes it). A replicated or bind class after `has` (it compiled from shared and client files in the oracle, which contradicts the side rule; left out until understood). `@component("Tag")` and a `@server` Component with a `className` were not measured. Types and values are M3.

**Not checked:** anything in Zed. Whether Zed's fuzzy filter keeps the list's order, and whether `(` in `remote(to = all)` or `Heartbeat(deltaTime: number)` is handled as plain text by Zed, were not seen.

## R8 M3 luau-lsp completion inside function bodies

- [x] M3.1 The probe (D153): `mint_core::complete::probe` builds the marked copies of a buffer (at most three); the project's compiler thread compiles them and puts the buffer back; the answer is the check that compiled and the cursor's place in the generated module. Unit tests for the copies; the marker oracle as a test against the compiler.
- [x] M3.2 The second luau-lsp process (`crates/mint-cli/src/lsp/body.rs`): started at the first request in a body, given the probe's modules, asked `textDocument/completion`; a crash, a late answer and a cancelled request each end with Mint's own items.
- [x] M3.3 What is kept (D154, `keep_item`): the filter, the `textEdit` range mapped to the source line, free names limited to what Mint resolves.
- [x] M3.4 Mint's own members for a bare name in a body (fields, methods, signals of the class; the property test covers them).
- [x] M3.5 The stand-in learns completion; scripted sessions: member of a field, of a local, of a project class; a free name; an item that maps nowhere; the project broken elsewhere; luau-lsp missing; `"bodyCompletion": false`; a crash; cancel; unsaved buffers.
- [x] M3.6 One run against the real luau-lsp (a test that the gate runs, as for the snippets).
- [x] M3.7 Resolve and signature help: measured. Signature help is done through the same probe (D155); luau-lsp 1.70.1 has no resolve, so there is none to proxy (D154).
- [x] M3.8 `docs/LSP.md`, `docs/ZED.md`; note here; gate; commit; push. The gate passed at the third run (see the note).

### R8 M3 note

**What was built.** `crates/mint-core/src/complete/probe.rs` (the marked copies and the cursor's place, D153), the body branch of `crates/mint-core/src/complete.rs` (Mint's own names in a body), `crates/mint-cli/src/lsp/body.rs` (the second luau-lsp process, the filter, the waiting requests), and the probe job on the project's compiler thread (`server.rs`, `Work::Probe`, `run_probe`). Completion became asynchronous: `Server::completion` returns `None` when the answer comes later.

**The probe, as tested against the compiler** (`crates/mint-core/tests/complete_probe.rs`, 9 tests: each line is typed into a function of a three-file project, the copies are compiled in order as the server does, and the generated cursor line is compared with a table).

| Typed (`|` is the cursor) | Copy that compiled | Generated line luau-lsp is asked about |
|---|---|---|
| `position.|` | `position.__mint_cursor__()` | `self.position.|` |
| `Died:|` | `Died:__mint_cursor__()` | `self.Died:|` |
| `le|` | `math.__mint_cursor__()` | `le|` |
| `hp = |` | `hp = math.__mint_cursor__()` | `self.hp = |` |
| `Heal(|` | `Heal(math.__mint_cursor__())` | `self:Heal(|)` |
| `if position.|` | `if position.__mint_cursor__() then end` | `if self.position.| then end` |
| `return position.|` | `do return position.__mint_cursor__ end` | `do return self.position.| end` |
| `Enemy.|`, `Clock.|`, `self.|`, a local, a parameter | the same with the marker | unchanged |

Repairs, at most three copies (`COPIES`): open brackets are closed; an `if`, `elseif`, `while` or `for` without `then` or `do` gets it, tried with ` end` first (not for `elseif`); a line that ends in `then` or `do` is tried as it stands, then with ` end`; `return x` is tried as it stands, then as `do return x end` (a `return` must end its block), and is never called; anything else is tried with `()` after the marker first (a bare name is not a statement), then without. A string that is still open is closed.

No probe: the buffer already holds `__mint_cursor__`; the cursor is in a comment, a string or a number; a name is being declared (`local na`, `for i`, `function f`); the file is an enum, struct or interface; the line is not in a function body; a bracket closes what is not open. In a `static func` a field gives `MINT0313` in every copy and luau-lsp is not asked.

**The marker of a free name needs a holder.** A bare `__mint_cursor__` is an unknown name (`MINT0320`), so the copy says `math.__mint_cursor__()`. In a class with a member named `math` that is `self.math.__mint_cursor__()`, which is another place. The holder is therefore the first of `math`, `table`, `string`, `os`, `bit32` that is not a word of the buffer, and `place` gives nothing unless the generated text has the holder as written (a parent's member of that name is not in the buffer).

**luau-lsp's fragment autocomplete is switched off for the second process** (`completion.enableFragmentAutocomplete: false`). With it on, luau-lsp 1.70.1 gave 0 items for `Enemy.` when the `require` of `Enemy` arrived in the same `didChange` as the line: the generated module requires a project class only when the file uses it, so the probe's copy is the first text that has the `require`. A second ask, a `triggerKind`, waiting for diagnostics and opening `Enemy.luau` did not help; a `hover` before the completion did, and so does the setting. Measured in `/tmp/r8/m3a`, `/tmp/r8/m3b` (not kept).

**Mint's own names in a body (M3.4), by the oracle.** A name is offered where a name is used: at the start of a statement, and after `= ( , + - * / % ^ < > { [ #`, `..`, `return if elseif while until and or not in`. Offered: the class's fields, `has` fields, methods and signals; from parents (up to 8) the non-private, non-static fields, the signals, and the public, override and static methods; in a `static func` (not in a System) only static members; outside one, what `use`d components provide and require; and the project's declared names (class, component, interface, enum, struct) that the file's side can see. Measured: every declared name compiles as a value when its file is shared or on the user's side; another side gives `MINT0903`, `MINT0902` or `MINT0901`.

**A project name that closes an import cycle is not offered.** Using a class in a body makes the file require it. If that class's file already leads back to the edited file (it extends it, owns it or uses it in a body), the compiler answers `MINT0601` (cyclic class imports). The property test found it (108 items in run 3: `Child` in `Plain.mint`, `Health`, `Inv`); `World::leads_back` now leaves such names out.

**The property test covers the bodies.** 37 line beginnings (33 in M2), 6,031 positions, 1,715 with a known context, 4,662 compiles, 191 to 197 s here. Accepted by kind in the last run: `Class in a body` 1,626, `Component in a body` 420, `Interface in a body` 420, `Method in a body` 396, `Field in a body` 216, `Enum in a body` 210, `Struct in a body` 210, `Signal in a body` 90; each of these kinds must have been accepted at least once. Two earlier runs failed and were fixed in the engine: names after declaration beginnings inside a body (1,444 items), and the import cycle above.

**The second luau-lsp process** (`body.rs`). States `Idle, Starting, Ready, Missing, GaveUp, Stopped`. It is started at the first probe that compiles, gets the modules of that compile (`didOpen` / `didChange`, the same sync as the first process, with its own record of what it has seen), and is asked at the place the probe found. Patience: 5 s for an answer (`ASK_PATIENCE`), 30 s for a start; three exits within 60 s and it is left alone (`GaveUp`). One request of each kind (completion, signature help) waits per project; a newer one of the same kind answers the older with Mint's items or `null`.

**The first request waits for the start.** The process takes about 2 s to start and read the project. The request that started it is asked as soon as luau-lsp is ready and answered then. If that takes more than 5 s it is answered with Mint's items and `isIncomplete: true`, so the editor asks again; the request is sent to luau-lsp all the same, so that the project is read before the next one.

**Every request is answered once** (Zed waits without limit). Timeout, exit, cancel (`-32800`), a newer request, no compiling copy, `sync.blocked` (no `out/`, no Rojo), and stop: Mint's items, or `null` for signature help. At `shutdown` and when a project is let go, `Body::stop` returns the answers of the requests that were waiting and the server sends them before the `shutdown` response. The second process is killed, not asked to shut down: it holds nothing worth saving (D156). A session of 300 random steps (edits, requests of both kinds that are not waited for, cancellations) checks that each request gets exactly one answer.

**What is kept of an item** (`keep_item`, D154, 8 unit tests): see `docs/LSP.md`, "Inside function bodies". Added in M3: a `textEdit` whose position is past the end of the generated line or inside a character is dropped; for a free name only a word of the buffer, `self` or a global the compiler knows (`known_global`) is kept, and of the keywords only `true false nil not and or function`.

**Signature help (M3.7, D155).** `probe_in_call` is the same probe with three differences: there must be a `(` still open before the cursor on its line; the cursor may be in a number (`1.5` is one word) or in a string, where the marker is put into the string as it is, because the compiler does not change a string; nothing is asked where no call is open. The answer of luau-lsp has no position of the generated module in it and is passed on unchanged; `signatures: []` becomes `null`. `signatureHelpProvider` (`(` and `,`) is announced only when luau-lsp may be asked. The M0 finding (`self:SetPosition(` gave no signature) was not seen again: `self:Heal(|)` answers, with and without the closing bracket. One form does not answer in luau-lsp 1.70.1: `Hero.Heal(self, |)`.

**Measured through `mint lsp` with the real luau-lsp 1.70.1** (`crates/mint-cli/tests/lsp_body_real.rs`, in the gate; typed into `Hero.Damage` of a two-class project):

| Typed | Items | Among them |
|---|---|---|
| `position.` | 17 | `X Y Z Magnitude Unit Dot Cross Lerp` |
| `point.` (a local table) | 2 | `across down` |
| `Enemy.` | 7 | `new is cast Count` |
| `Enemy.new():` | 3 | `Chase Destroy HasTag` |
| `local other = Enemy.new(); other.` | 4 | `speed Chase` |
| `self.` / `self:` | 7 / 4 | `position hp Died Damage Heal`; no `__signals` |
| `print(math.` | 44 | `floor pi clamp` |
| `le` | 116 | `local if position hp Damage Died Hero Enemy left amount point print math task Vector3 self`; no `__mint_Object`, `HeroInternal`, `do`, `end`, `_G` |
| `print(` | 115 | the same names, `true nil not function`; no `local`, `if` |

| Typed | Signature | Active parameter |
|---|---|---|
| `Heal(|`, `Heal(|)`, `Heal(amo|)`, `Heal(12|)`, `Heal(1.5|)` | `function self:Heal(self: Hero, amount: number): ()` | `amount: number` |
| `Died:Fire("fel|` | `function Signal:Fire(signal: __mint_Signal.Signal<string>, string): ()` | `string` |
| `local low = math.clamp(hp, |)` | `function math.clamp(n: number, min: number, max: number): number` | `min: number` |
| `Enemy.new():Chase(|)` | `function Enemy:Chase(self: Enemy.Enemy, target: Vector3): ()` | `target: Vector3` |
| `print(position:Dot(|))` | `function Vector3:Dot(other: Vector3): number` | `other: Vector3` |

The first answer came 2.2 s after the request (the process starts); the others took 17 to 85 ms for completion (about 20 ms for the members of a value, 53 to 85 ms for the 115 names at the start of a word; two runs) and 9 to 32 ms for signature help. The second process held 143 MB.

**Tests.** `complete_probe.rs` 9 (the compiler); `probe.rs` 3 unit tests; `body.rs` 8 unit tests; `lsp_body.rs` 26 sessions against the stand-in (a member of a field, of a local, of a project class; a half-typed member; UTF-16; items that map nowhere; a free name; outside a body; another file broken; unsaved text of another file; nothing reaches the diagnostics; `bodyCompletion: false`; luau-lsp missing; no build yet; exits; no answer; cancel; a newer request; shutdown; six for signature help; the random session); `lsp_body_real.rs` 1 (real luau-lsp, gate only). The stand-in (`crates/fake-luau-lsp`) answers completion and signature help, and its second process writes its own log (`<FAKE_LUAU_LOG>.completion`).

**A race in the tests, fixed.** Two sessions read the stand-in's log for the `$/cancelRequest` right after the server's answer; the stand-in writes it later. They passed alone and failed when 25 tests ran together. They now wait for the line (`Stage::sent_soon`).

**Decisions.**
- **D155: signature help is part of M3**, through the probe, because it was cheap: the answer needs no mapping. The label is Luau's (a method shows `self` as its first parameter); rewriting it into Mint's words would need a parser for luau-lsp's text and is not done.
- **D156: the second luau-lsp process is killed when the server stops**, without `shutdown` and `exit`, and a request that waits is answered first.

**Gate.** `scripts/check-all.sh` exit 0 at the third run (21 min 16 s with a warm build; the result lines in its log add up to 696 tests passed and 4 ignored). The first two runs failed, each on one test that M3 had made out of date, and each was fixed before the next run:
1. `zed_extension`: the new option key `bodyCompletion` was not in the extension's list of keys (`zed/src/logic.rs`). Added there and in the extension's two tests.
2. A unit test in `crates/mint-core/src/complete.rs` still expected only the five statement keywords at the start of a statement. Since M3.4 the names of the class and of the project are offered there too. The test was changed to say so; the engine was not changed.

After the second failure the whole test suite was run once without the gate (`cargo test --workspace --lib --bins --tests --no-fail-fast`, 9 minutes) so that every failing test would show in one run. It showed none.

**Not checked.** Anything in Zed (sitting items for completion in a body and signature help are written in M5). Completion on a large project: each request compiles the project one to three times, and a check of 1,000 classes takes 1.7 s (Round 6). The memory of the second process on a large project.

## R8 M4 Inlay hints

- [x] M4.1 Measure luau-lsp 1.70.1 (`scripts/luau-lsp-ask.py`, an `inlayHint` step with a range): which kinds, which settings, what a hint looks like, whether the range is honoured.
- [x] M4.2 `crates/mint-cli/src/lsp/hints.rs`: the place of a hint in the source, the range, the answer.
- [x] M4.3 Wiring: `Kind::Hints`, `Proxy::ask`, the settings for luau-lsp, the capability, the option `inlayHints`, `workspace/inlayHint/refresh`, counters in `mint/debug/state`.
- [x] M4.4 The stand-in answers `textDocument/inlayHint`; `crates/mint-cli/tests/lsp_hints.rs` (7 sessions).
- [x] M4.5 One run against the real luau-lsp (`lsp_hints_real.rs`, run by the gate); `lsp_fuzz` sends the request.
- [x] M4.6 Faults put in on purpose: each must make a test fail.
- [x] M4.7 The Zed extension's list of option keys (eight); `docs/LSP.md`, `docs/ZED.md`.
- [x] M4.8 Note here; gate; commit; push. The gate passed at the first run.

### R8 M4 note

**What luau-lsp 1.70.1 does** (measured on a project of two classes, `python3 scripts/luau-lsp-ask.py PROJECT ask SCRIPT.json`).
- Every kind of hint is off until the client's answer to `workspace/configuration` switches it on. Mint sends `inlayHints: {parameterNames: "all", variableTypes: true, parameterTypes: true, functionReturnTypes: true, hideHintsForErrorTypes: true, makeInsertable: false}`.
- A type hint has `kind: 1`, a label in parts (`": "`, then the type, which can carry a `location`), and stands right after the name. A parameter hint has `kind: 2`, the label `amount:`, `paddingRight: true`, and stands where the argument begins.
- **The range of the request is ignored.** Asked for lines 9 to 14, it gave the 39 hints of the whole file. Mint cuts the answer itself.
- `Heal(hp)` is `self:Heal(self.hp)` in the Luau, and the hint stands before the `self.` that Mint put there.

**What was built.** `hints.rs`: `place` (a generated position to a source position), `translate` (luau-lsp's list to the editor's), `Server::inlay_hints`, `hints_answer`, `hints_refresh`. A request goes to the project's first luau-lsp process (the one that holds the checked text), not to the second one of M3.

**The rule for a place.**
- A type hint stands after a name, or after up to four punctuation characters behind one (the `)` of `function(value)`). The last character of the name must map to a source column (`Place::Exact`: the compiler's column map, and the same word on both sides), and the characters between must stand behind the name in the source too.
- A parameter hint stands before an argument. The innermost open bracket, looked for up to 40 lines above, must be `name(` with a name that maps. The first word of the argument must map, with the same characters before it; when the word is a `self` that Mint inserted, the word after `self.` or `self:` is taken.
- A hint without `kind` 1 or 2 is dropped: nothing says which side its text belongs to.

**A draft rule that was removed.** The first draft also dropped every hint outside a function body, with a new function in `mint-core` that marked body lines. A fault put in on purpose (the check taken out) made no test fail, which showed the check decided nothing that the mapping had not decided already: on a `var`, `func` or `signal` line the map gives the declaration as a whole and never a column, so nothing there maps. The one case where the check did decide was wrong: a `local` at the top level of a file is plain Luau, is copied, and its hints are right. The check and the `mint-core` function were deleted; top-level locals keep their hints (tested against the stand-in and the real luau-lsp). A second check, that the source line equals the generated line, was removed for the same reason: `SourceMap::lookup` cannot give another line for a position that maps to a column.

**Faults put in on purpose** (`hints.rs`, one at a time; each made at least one test fail):

| Fault | Test that failed |
|---|---|
| the range is not applied | `only_the_asked_range_is_answered`; unit `hints_are_translated_and_cut_to_the_asked_range` |
| the option is not read | `the_option_switches_hints_off` |
| the refresh is never sent | `the_editor_is_told_to_ask_again_when_luau_lsp_has_caught_up` |
| a declaration counts as a place | all 7 sessions |
| a hint without a kind is kept | unit `hints_are_translated_and_cut_to_the_asked_range` |
| the text behind the name is not compared | unit `text_mint_put_next_to_a_name_gets_no_hint` |
| the text before the argument is not compared | the same |
| the called name is not checked | the same |

The last three had no failing test at first. The unit test that now catches them changes the generated text by hand behind the words the map knows; the real case it stands for is a write to a replicated field, which Mint wraps on its line (`do local ...; self.hp = left; if ... end end`) and which needs a plugin to compile. That real case is not tested.

**When the server has no hints.** The hints are luau-lsp's for the text of the last check. If the buffer is other text (a keystroke the check has not caught up with, or text that does not compile), the answer is `[]` and the file is noted; when luau-lsp has been given the module for the buffer's text, the server sends `workspace/inlayHint/refresh` once (only to an editor that announces `refreshSupport`). A request that waits when luau-lsp exits is answered `[]` and noted in the same way. Zed asks 700 ms after an edit (`inlay_hints.edit_debounce_ms`), and the server checks after 150 ms, so the empty answer should be the rare case; that has not been seen in Zed.

**Measured against the real luau-lsp** (`lsp_hints_real.rs`, a 51-line file with a second class): luau-lsp gives 43 hints, 29 are shown, 14 stand on generated lines. The answer took 8 to 13 ms (four runs). The test compares the whole list, a range of five lines, and the hints after an unsaved edit.

**Tests.** `hints.rs` 8 unit tests; `lsp_hints.rs` 7 sessions against the stand-in; `lsp_hints_real.rs` 1 (ignored by default, run by the gate); `lsp_fuzz` sends `textDocument/inlayHint` with a random range and with random parameters (the 40 seeds of the suite, and 80 more run by hand).

**A race in an older test, fixed.** The whole suite failed once in `lsp_luau` (`flags_and_settings_from_mint_config_reach_luau_lsp`): the stand-in reads the answer to its configuration request after the first document, so its log could lack that line when the test read it. It passed six times alone. The test now waits for the line; the new option test in `lsp_hints.rs` reads it after a later request for the same reason. The server was not changed.

**Gate.** `scripts/check-all.sh` exit 0 on `0ef79cf`, first run (21 min 32 s; the result lines in its log add up to 712 tests passed and 5 ignored, and `lsp_hints_real` ran against luau-lsp 1.70.1 in it).

**Decision.**
- **D157: inlay hints are luau-lsp's, placed by the map, and on by default.** Option `inlayHints` (a boolean; anything else is ignored), default `true`; `inlayHintProvider` is announced when `luauLsp` and `inlayHints` are both on, and with the option off the request is answered `null`. The answer carries `position`, `label` as one string, `kind` and the padding; `textEdits`, `data`, `tooltip` and the `location` of a label part are not passed on, because they point into the generated file and there is no resolve. On by default because the editor has its own switch (off by default in Zed) and a server that announces nothing cannot be switched on from there.

**Not checked.** Anything in Zed (M5 writes the sitting items). The 10-second limit for a hint request that luau-lsp never answers: the code is the one hover uses and hover has the test. A replicated write on a real project. Hints on a large file: luau-lsp sends the whole file's hints for every range Zed asks for, and Zed asks per chunk of rows, so a long file costs one whole answer per chunk.

## R8 M5 Extension, docs and the Zed sitting

- [x] M5.1 Snippets in the extension, the manifest check and the documents: done in M1 to M4 (`zed/snippets/mint.json`, `zed_check.py` `manifest`, `zed_snippets.rs`; `docs/ZED.md` Settings, Snippets, Signature help, Inlay hints, Limits; `docs/LSP.md` Completion, Signature help, Inlay hints). Checked again here: `zed_check.py` passes all 19 checks, `docs` among them.
- [x] M5.2 Sitting items Z12 to Z18 in `docs/ZED.md`, each with action, expected observation and what to paste back; setup, report format and a results table in which every item is "not run in Zed".
- [x] M5.3 `zed-sitting.py expect` prints what the server answers for Z12 to Z17; three sitting files (`Trainee`, `Mentor`, `Stamina`); `add Round8` / `remove Round8`.
- [x] M5.4 Trace follow-up: the cause is not established; the server now says in the editor's log which options it got and where its trace goes; `prepare` keeps the trace on; two ways documented; sitting item Z18.
- [x] M5.5 Checks, commit, push. `scripts/check-all.sh` exit 0 on `c0cb7e1`, first run (22 min 13 s; the result lines in its log add up to 714 tests passed, 0 failed, 5 ignored).

### R8 M5 note

**The sitting items.** Z11 (snippets, from M1) and Z12 to Z18 are in `docs/ZED.md` under "The Round 8 sitting". Z12 `@`; Z13 `extends` and `use`; Z14 members in a body and a free name; Z15 a half-typed member, an `if` without `then`, and another file broken (the outcome is "nothing", the limit decided in M0 and M3, and the item says so); Z16 signature help; Z17 inlay hints on, after an edit, and off in two ways; Z18 the trace. **None was run in Zed.** The expected lines are what `mint lsp` answered here to `zed-sitting.py expect` with luau-lsp 1.70.1:

```
Z12  2 items: client, server
Z13  extends: Component, Mentor, System        use: Stamina
Z14  where.  17 items: Abs, Angle, Ceil, Cross, Dot, Floor, FuzzyEq, Lerp, Magnitude, Max, Min, Sign, Unit, X, Y, Z, lerp
     He      119 items, Heal among them; accepting `Heal` writes `Heal`
Z15  `local reach = where.Mag` 17 items; `if where.` 17 items;
     `where.` while BrokenOne.mint is in the project: 0 items; after it is removed: 17 items
Z16  function self:Heal(self: Trainee, amount: number): ()   parameter at the cursor: amount: number
     (the same with and without the closing bracket)
Z17  local left[: number] = hp - amount / local far[: number] = where.Magnitude / Heal([amount: ]left)
     after typing `local twice = far * 2`: a fourth hint `: number`
     with "inlayHints": false: not announced, answer null
```

What the items say about Zed's side (the menu opens after a letter or a trigger character and may not after a space; Zed filters the list and adds snippets; `completions.words` is `fallback`; `auto_signature_help` is off, the key is `ctrl-i`; inlay hints are off until toggled) was read in Zed's `default.json` and source, not seen.

**The trace (plan M5.3).** The question was whether Zed passes `initialization_options` from the project's `.zed/settings.json`. Read in Zed v1.29.3:

- `zed_extension_api` 0.7.0 `LspSettings::for_worktree` asks the host for `lsp.<name>` with the worktree's id and an empty path (`crates/extension_api/src/settings.rs`).
- The host answers from `ProjectSettings::get(location)` (`extension_host/src/wasm_host/wit/since_v0_8_0.rs`, `get_settings`), which is the settings as they apply at that worktree.
- A project's settings file is applied to its worktree by `update_settings` (`project/src/project_settings.rs`) only if the worktree can be trusted; otherwise it is kept in `pending_local_settings` until it is.
- A changed `initialization_options` makes Zed start a new server (`server_tree.rs`).

So by the source the answer is yes, for a trusted worktree. **Why the owner's machine had no file is not established**, and it cannot be here without a Zed. Candidates, none confirmed: `prepare` run after `trace on` (it deleted `.zed/settings.json`; fixed, see below); a `mint` on PATH from before Round 7.2, which ignores the option silently; the worktree not trusted.

What was changed so that the next sitting gives the answer:

- **A start line in the editor's log.** After `initialized` the server sends one `window/logMessage` (Info): `mint lsp 0.1.0 started, pid N. initializationOptions: {...}. Trace: off | written to F (switch) | not started: cannot open the trace file F (switch): reason`. Zed keeps a server's log lines from its start (`log_store.rs`, the last 2,000) and shows them under `dev: open language server logs`, view `Server Logs`. A table in `docs/ZED.md` (Logs) says what each form of the line means. A trace file that cannot be opened was reported on stderr only; it is in this line now.
- **`zed-sitting.py prepare` keeps the trace on** when it was on, and prints `trace: on, as before (file)` or `trace: off`.
- **`trace on` prints both checks and the second way**, `env MINT_LSP_TRACE=... zeditor DIR`. That a language server gets Zed's environment was read, not tried.
- Zed's `RPC Messages` view is documented as a way to see the traffic without the server's trace; it records only from the moment it is opened (`rpc_state` in `log_store.rs`).

**Decision.** D158 (the start line), in `docs/DECISIONS.md`, where D155 to D157 of M3 and M4 now stand as well; until M6 they were in this file only.

**Tests.** `lsp_trace.rs` 7 (two new: the start line with the option, with no options, with a file that cannot be opened; and with the variable). `zed_check.py` `sitting-trace` now also reads the start line from the server's output and runs `prepare` after `trace on`. `zed-sitting.py expect` ran whole here (exit 0, 2 min 19 s); its Round 8 part is not run by the gate, because it needs the real luau-lsp and takes 35 s; the same requests are covered by `lsp_completion`, `lsp_body`, `lsp_body_real`, `lsp_hints` and `lsp_hints_real`.

**Also settled.** The editor's answer to `workspace/inlayHint/refresh` is ignored without a log line: `server.rs` `frame`, `Message::Response { .. } => {}` (an open point of M4; the comment there now names both requests). `lsp_hints` answers the refresh with `null` in every session.

**Not checked.** Everything in Zed: Z11 to Z18. That the start line shows in `Server Logs` at Zed's default log level. The `MINT_LSP_TRACE` way through Zed's environment.

## R8 M6 Wrap-up

- [x] M6.1 Gate green: `scripts/check-all.sh` exit 0 on `c0cb7e1`, first run (22 min 13 s; the result lines in its log add up to 714 tests passed, 0 failed, 5 ignored). The panic allowlist is unchanged (105 invariant sites, 8 assertions): Round 8 added no `unwrap`, `expect` or `panic!` outside tests that needed an entry.
- [x] M6.2 This resume point; Round 9 recorded in the backlog and not started.
- [x] M6.3 The Deferred list below read again against the plan; three entries added (M5, and two that were in notes only).
- [x] M6.4 CI on the last pushed head: green on `37e0d0f` (run 46013101393, all four jobs), and again on the head of the follow-up (M7). Earlier: seen green on `5ab1575` (M4: Rust ubuntu, Rust windows, Zed extension, Catalog and extension). The run for the head that holds this line is in pull request 10; it cannot be written here, because this file is part of the commit CI runs on.

## R8 M7 The owner's Round 8 sitting, and its follow-up

The owner ran Z11 to Z18 on **Zed 1.30.2** (the sittings of Rounds 7, 7.1 and 7.2 were on Zed 1.29.3), Arch-based Linux (CachyOS, kernel 7.3.5-2-cachyos), `mint` 0.1.0 at `37e0d0f`, luau-lsp 1.70.1, dev extension rebuilt.

| Item | Result in Zed 1.30.2 |
|---|---|
| Z11 snippets | pass |
| Z12 completion after `@` | pass: `client`, `server` |
| Z13 `extends`, `use` | pass: `Component`, `Mentor`, `System`; `Stamina`. `ctrl-space` is needed after the space |
| Z14 members in a function | pass: 17 `Vector3` members; `He` shows `Heal` plus Zed's fuzzy matches |
| Z15 half-typed line, another file broken | pass: `Magnitude` after `if where.`; no members while `BrokenOne` is in the project, back after its removal |
| Z16 signature help | pass: `function self:Heal(self: Trainee, amount: number): ()` |
| Z17 inlay hints | way 1 (toggle) pass. Way 2 partial: one start (pid 253332) got `{"trace":...}` only and the hints stayed; a later start (pid 253471) got `{"inlayHints":false,"trace":...}` and there were none. The server was right both times. The record of both starts is Zed's log; the cause of the first is unexplained (M8) |
| Z18 the trace | pass: the file was written and the start line was in Zed's log. **The trace gap of Rounds 7.1 and 7.2 is closed for Zed 1.30.2**; why 1.29.3 gave no file is not established and was not looked for again |

Not measured: memory of the luau-lsp processes (`ps` rss), time to the first completion menu. The owner's impression, not a measurement: completion stayed fast and the machine felt normal.

- [x] M7.1 **Z17 way 2, from Zed's source at v1.30.2** (tag commit `610ea4b8de1c`; the version the owner ran). `initialization_options` for one server id from Zed's own settings and from the project's `.zed/settings.json` are **merged key by key**, the project winning for a key in both (`crates/settings_content/src/merge_from.rs` lines 3 to 13, 89 to 103 and 159 to 174; `crates/settings/src/settings_store.rs` lines 1465 to 1500; `crates/settings_content/src/project.rs` lines 22 and 272 to 294). A change takes effect when the settings file is saved, **without a restart by hand**: Zed compares the merged options of a running server with the new ones and starts a new server when they differ (`crates/project/src/manifest_tree/server_tree.rs` lines 430 to 450; `crates/project/src/lsp_store.rs` lines 6414, 6599 to 6601). `editor: restart language server` reads the settings of that moment (`lsp_store.rs` lines 13265 to 13312). All of this is read, not seen in Zed. **Does it explain the two starts?** No; corrected in M8. (As merged with pull request 10 this entry said that the second start showed the merge, "one key from each file", and that `trace on` was not the cause because the merge keeps the user's key. Both sentences assumed that the setting was in Zed's own settings file, which is not known.) With `hints off` both keys live in the project's file, and `trace on`, `trace off`, `hints off|on` and `prepare` each keep the other's key.
- [x] M7.2 **`zed-sitting.py expect`.** It now works on a private copy that it removes afterwards, so the sitting project is never changed, interrupted or not (D159). A wait has a limit: 90 s for the server to fall silent, 60 s for an answer; the message names the step, the last message sent and the last ones received, and the exit code is 3. Steps are printed to the terminal while the answers go to a file. `prepare`, `add`, `remove`, `analyzer`, `trace`, `hints` and `expect` end with the state of the project (analyzer, files in `src/shared`, trace, hints option) and a `NOTE` line with the undoing command for a broken file, a missing analyzer or a hidden `mint`; `status` prints it alone. Tried by hand: a full run (2 min 18 s, every file of the sitting project identical before and after), Ctrl-C at 45 s during Z09 (exit 130), `SIGTERM` at 75 s (exit 143), a server that never falls silent (exit 3 after the limit); after each, no file changed, no copy left, no process left. The new check `sitting-state` repeats the interrupt and the never-silent server on every run. **Confirm or refute, from the script at `37e0d0f`:** an interrupt at line 579 left nothing behind (refuted for that run: nothing had been copied in yet); but every `expect` run did put `BrokenOne.mint` and `BrokenTwo.mint` (Z09, lines 337 to 356) and `analyzer = /nonexistent/luau-lsp` (Z08, line 640) into the sitting project itself for seconds at a time, and a run interrupted during Z09 left the files there, so what the owner's Zed showed is what `expect` did to a project that was open (confirmed as the mechanism; which run it was cannot be told). Why the run waited at line 579 is not established: there was no limit, and there was also no output for two minutes, so it may not have been stuck. Details in `docs/ZED.md`, "Round 8 results".
- [x] M7.3 **Two lines from luau-lsp in Zed's log.** *"No documentation file given. Documentation will not be provided"*, once per start of the luau-lsp that checks types (a log message of luau-lsp that Mint passes on): luau-lsp was started without `--docs` (`src/DocumentationParser.cpp` lines 19 to 25, `src/main.cpp` lines 89 and 137 of the source of 1.70.1 that the setup builds). Hover and completion then show a Roblox API name with its type and no description (`src/operations/Hover.cpp` lines 352 to 362); measured: hover on `Magnitude` answers `number`, on `print` `function print(number): ()`. Comments in the project's own code are not affected. Deferred below. *"terminate called without an active exception"*: luau-lsp aborts when its input closes without a `shutdown` (`main.cpp` 151 to 162, `LanguageServer.cpp` 35 and 616 to 671). Measured with the real luau-lsp: input closed, exit by signal 6 with the line; killed, no line; `shutdown` and `exit`, exit 0. Measured with `mint lsp`: stopped by `shutdown` and `exit` or by end of input, no line (old and new binary); killed by `SIGTERM` or `SIGKILL`, one line from each of the two luau-lsp processes, every time, and both processes gone afterwards. **Does Mint's way of stopping luau-lsp cause it?** By the code it could: `kill()` in `luau.rs` and `body.rs` closed the pipe and then killed, and in between luau-lsp could read the end of its input. By measurement it did not: 0 lines in 65 restarts through a changed flag in `mint.config` (25 idle, 40 with six busy processes on two CPUs). The order is now kill, wait, close (D160), which removes the window. The certain cause, `mint lsp` itself being killed, is Zed's side (`crates/lsp/src/lsp.rs` at v1.30.2, `kill_on_drop` line 548 and the kill at line 1264) and is documented, not fixed. Tests: the stand-in logs a line when it reads the end of its input without a `shutdown`; `lsp_luau` restarts it 12 times and `lsp_body` checks it at the end of each of its tests. Mutation tried: a stop that closes the pipe without killing is caught (12 of 13 starts; 17 of 26 tests in `lsp_body`). The old order itself is **not** caught by any test: the stand-in is dead before it can write.
- [x] M7.4 Checks, and the merge: see "R8 M7 results".

### R8 M7 results

- Targeted: `python3 scripts/zed_check.py` → all 20 checks pass, none skipped (the new one is `sitting-state`); `lsp_luau` 14, `lsp_body` 26, `lsp_hints` 7, `lsp_completion` 11, `lsp_trace` 7 pass; the new test in `lsp_luau` 20 times in a row, 0 failures.
- By hand, with the real luau-lsp 1.70.1: `zed-sitting.py expect` in full, interrupted, terminated and with a never-silent server (M7.2); the three ways of ending luau-lsp, the four ways of ending `mint lsp`, and 65 restarts with the old order of `kill()` (M7.3).
- One full gate, because server code, the stand-in and two scripts changed: `scripts/check-all.sh` on the tree of this commit (before these result lines were written) → exit 0, 21 min 56 s; the result lines add up to 715 tests passed, 0 failed, 5 ignored (one more than on `c0cb7e1`: the new test in `lsp_luau`).
- CI on the pushed head and the merge of pull request 10 (merge commit, two parents; the rev in `zed/extension.toml`, `b6bbf728ba27`, an ancestor of `origin/main`) are verified after the push and are in the pull request and the report to the owner; they cannot be written here, because this file is part of the commit they are about.

## R8 M8 Correction to the record of the Round 8 sitting (documents only)

Facts from the owner after pull request 10 was merged (`8ca6ba5`), and what they change. No code and no script changed; pull request 10 is not touched.

- [x] M8.1 **The only record of the two Z17 way 2 starts is Zed's log.** The trace file the owner has holds two starts, pid 253687 and pid 253900, both made in Z18 and both with `{"trace":...}`; pid 253332 and pid 253471 are not in it. Nothing in the documents may cite the trace for them. (That a later `trace on` deletes the trace file is in the script, line 803 at `37e0d0f`; whether that is why they are missing is not known.)
- [x] M8.2 **What `trace off` and `trace on` did, from the script at `37e0d0f` (the one the owner ran).** `trace off` deleted `.zed/settings.json` as a whole, or refused with "left alone" when the file's text was not exactly what `trace on` had written (lines 787 to 799). `trace on` wrote the whole file with `trace` only, under the same condition (line 801). Neither wrote or removed `inlayHints`. **Can that explain one start with `trace` only and one with both keys? No.** It only bounds how pid 253471 came to have `trace`: `trace off` not run before it, or run and refused, or `trace on` run again, or the key also in Zed's own settings. Which one is not known.
- [x] M8.3 **Not known, and not filled in:** in which file `inlayHints: false` was put, whether it was saved before `editor: restart language server`, whether `trace off` was run. The owner removed the setting afterwards and says the JSON was valid. With these unknown, Zed's source (a start gets the settings applied at that moment; a file is applied when saved) says only that the settings did not hold the key when pid 253332 started, not why. **The cause of the first start is recorded as unexplained** in `docs/ZED.md`. The claim that the second start showed the merge of two files is withdrawn; the key-by-key merge and Zed's own restart on a settings change stay as read in the source, not seen.
- [x] M8.4 **The Z17 way 2 step** in `docs/ZED.md` names one place (the project's `.zed/settings.json`, written and saved by `zed-sitting.py hints off`), puts `editor: restart language server` after the save, and asks for every start line with its pid. The by-hand way through Zed's own settings is removed from the step. Not run in Zed.
  Left as it is, because this change is documents only: `hints off` and `hints on` still print "Zed starts the language server again when this file changes", which is the reading of the source and not something seen; the step in `docs/ZED.md` is the one to follow.
- [x] M8.5 **Memory and the time to the first completion menu: not measured.** The owner's impression (completion stayed fast, the machine felt normal) is recorded as an impression.
- [x] M8.6 Checks: `python3 scripts/zed_check.py` (it includes the `docs` check) → all 20 pass. **No full gate was run, because only documents changed.** CI on the pushed head and the merge (merge commit, two parents; the rev in `zed/extension.toml` an ancestor of `origin/main`) are in the pull request and the report to the owner.

### Round 9, not started (backlog)

Recorded from the Round 8 plan. Nothing of it exists, and no hook was added for it.

- **Runtime errors with possible causes.** A Luau runtime error in generated code, shown at the `.mint` line with the likely reasons, as `mint check` does for type errors.
- **`--!strict` forwarding for nil.** What strict mode says about a value that may be `nil`, brought to the `.mint` source.
- **A Studio sitting.** The owner runs the examples in Roblox Studio with a written list, as for Zed.

Also open and not part of any round yet: way 2 of Z17 as rewritten in M8 (`zed-sitting.py hints off`, then a restart, every start line copied) has not been run in Zed, and it is the run that can explain or repeat the unexplained first start; the test in `lsp_session` that failed once in an earlier round and has not failed since.

## Round 8 Deferred / simplified

- **M1: no snippet scope smaller than the language.** Zed has none; every snippet is offered everywhere in a `.mint` file (`docs/ZED.md`, "Snippets").
- **M2: positions the oracle did not measure.** Members inside `enum`, `struct` and `interface` files; `@component("Tag")`; a `@server` Component with a `className`; a replicated or bind class after `has`. Nothing is offered there.
- **M3: completion of types** (`var a: `, `local b: `). Not started.
- **M3: a call or a bracket opened on an earlier line.** The probe repairs the cursor's line only; no signature help and no luau-lsp items there.
- **M3: luau-lsp's items while the project does not compile elsewhere.** The probe needs a compile. Asking about the last text that compiled was rejected in M0 (option (b)): the cursor's line is not in it.
- **M3: resolve.** luau-lsp 1.70.1 has none.
- **M3: the signature label is Luau's**, with `self` as the first parameter of a method (D155).
- **M3: cost on a large project.** One to three compiles per request, and a second luau-lsp process; neither was measured beyond the test project. `Config::load` and `PluginSet::load` run on every completion request.
- **M4: hints on declaration lines.** The initial value of a `var` (`var hp: number = math.max(1, 2)`) and the parameters of a `func` get no hints: the map knows these lines only as a whole.
- **M4: inserting a hint.** luau-lsp's text edits are for the generated file and are dropped; so are tooltips and the link from a type to its definition.
- **M4: an empty answer while the check is behind.** The request could instead wait for the check and be answered late, which would keep the hints on screen while typing. Not done: a request for text that never compiles would need its own end.
- **M4: one whole-file answer per range.** luau-lsp ignores the range, and Mint does not keep the answer for the next chunk.
- **M4: the hints of the real luau-lsp were not read one by one.** `lsp_hints_real` checks that each of the 29 hints stands where the same word is in the generated file; it does not judge the types luau-lsp infers (several are `: any`).
- **M5: seen in Zed 1.30.2 only.** Z11 to Z18 passed in the owner's sitting ("R8 M7"). Not seen: the rewritten way 2 of Z17 (`hints off`), the `MINT_LSP_TRACE` way of Z18, any other Zed version, macOS, Windows.
- **M5: the cause of the missing trace file on Zed 1.29.3.** Not established, and not looked for again: on Zed 1.30.2 the file was written (Z18).
- **M5: the Round 8 part of `zed-sitting.py expect` is not in the gate.** It needs the real luau-lsp and 35 s; it was run by hand.
- **M7: a documentation file for luau-lsp.** Mint could pass `--docs=<file>` (a new `mint.config` key next to `definitions`), and hover and completion would then describe Roblox API names. Not done: the file is a download of several megabytes that the luau-lsp editor extensions fetch for the user (`editors/README.md` of luau-lsp names the address), Mint downloads nothing, and no such file was available here to test with.
- **M7: luau-lsp's abort message when `mint lsp` is killed.** Mint cannot stop its luau-lsp processes when it is killed itself; doing so needs a signal handler or a parent-death signal, both outside the standard library (D135: no new dependency). The message is harmless and documented (`docs/ZED.md`, "Logs").
- **M7 and M8: why Z17's first start lacked `inlayHints`: unexplained.** Where the setting was, whether it was saved before the restart and whether `trace off` was run are not known ("R8 M8"). **Why `expect` waited:** not established ("R8 M7").
- **M8: memory of the luau-lsp processes and the time to the first completion menu in Zed.** Not measured.
- **M7: no test catches the order inside `kill()`** (pipe closed a moment before the kill). The window was never hit in a run here.

# Round 7.2 — the owner's second and third Zed sittings: Z09 step 3

**Branch:** `arena/3fbe49a5-mint-extension` (the Round 7.1 branch, pull request 9).
**Resume point:** Round 7.2 closed. The owner saw Z09 pass in Zed in all four steps (reported 2026-11-27) and approved merging pull request 9 with a merge commit (never a squash or rebase: `zed/extension.toml` names the grammar by commit). If you read this on `main`, that merge has happened. Open: "Round 7.2 Deferred" below (the trace in a real Zed); it did not block the merge. Anything new starts from `main` on a new branch with a new pull request. After an environment reset: `git fetch origin`, reset to the branch you work on, `git checkout -- crates/mint-core/src/build` (directories named `build` are not kept in workspace snapshots), then `MINT_SANDBOX_OFFLINE=1 bash scripts/setup-tools.sh` and `MINT_SANDBOX_OFFLINE=1 bash scripts/setup-zed-tools.sh`.

The owner ran the Round 7.1 server (`af99bfc`) in Zed 1.29.3 on Linux, `mint` 0.1.0, luau-lsp 1.70.1:

| Step | What the owner did | Result |
|---|---|---|
| 1 | `TypeMismatch.mint` open, project good | type error on line 8: pass |
| 2 | add `BrokenOne` and `BrokenTwo`, tabs not touched | type error stays: pass |
| 3 | remove both, close the `TypeMismatch` tab, add both, open `TypeMismatch` | **only the `type checking is paused` entry: fail** |
| 4 | remove both, quit Zed, add both, start Zed | only the entry: intended |

Hover (three places) and Z07 pass.

- [x] (a) A test that replays step 3 as the owner ran it; one variation at a time.
- [x] (b) What is kept for a file, and when it is dropped.
- [x] (c) An opt-in trace, and the steps to capture one in Zed.
- [x] Fix (D152), regression test, negative control.
- [x] `docs/LSP.md`, `docs/ZED.md` (Z09 as steps 1 to 4), the re-run list.
- [x] One gate; CI; pull request 9. Results under "R7.2 the fix".
- [x] The owner's re-run in Zed: Z09 steps 1 to 4 pass. "R7.2 the owner's third sitting".
- [ ] The trace seen in a real Zed. Deferred.

## R7.2 (a) Step 3 replayed

*Sections (a), (b) and (c) describe the server before the fix (`af99bfc` to `3a2adcf`). What changed is under "R7.2 the fix".*

`crates/mint-cli/tests/lsp_step3.rs`. `replay` does what the sitting's script does on disk (copy or delete the file, then `mint build`, which fails while a broken file is there) and sends what Zed 1.29.3 sends. The message order is read from Zed's source at tag `v1.29.3` (`crates/project/src/lsp_store.rs`, `buffer_store.rs`, `crates/lsp/src/lsp.rs`, `assets/settings/default.json`); **it has not been seen in a trace of a real Zed**:

- Closing a tab sends `textDocument/didClose` (the last handle of the buffer is released in `register_buffer_with_language_servers`, which calls `unregister_buffer`).
- A file created or deleted by another program sends `workspace/didChangeWatchedFiles` to every running server of the worktree that registered a matching watcher (`update_local_worktree_language_servers`). Zed announces `didChangeWatchedFiles.dynamicRegistration`, and `mint lsp` registers `**/*.mint`.
- A file deleted on disk while its tab is open keeps the tab (`close_on_file_delete` is `false`) and sends no `didClose` (`local_worktree_entry_changed`: same path, so no `BufferChangedFilePath`).
- Closing the last buffer does not stop the server: the release of the last handle sends `didClose` and stops nothing. Zed does stop a server that no open buffer uses in `refresh_server_tree`, which runs when the settings change, a toolchain is activated, or a manifest file of some language changes in the worktree. The sitting's steps do none of these, so the replay keeps one server through step 3. (Read after (a) was first written; the first text said nothing stops the server, which was too strong.)

Results on the Round 7.1 server (`af99bfc`). "Loaded" is the number of projects the server holds while the tab is closed; "checks" is how many checks ran between closing the tab and opening it again, while the two files were added.

| Test | Changed against the owner's run | Loaded | Checks | Step 3 shows |
|---|---|---|---|---|
| `step_3_as_the_owner_ran_it` | nothing | 0 | 0 | **the entry only (the owner's fail)** |
| `step_3_with_another_mint_file_open` | a second Mint file is open in a tab (this is scene F of `lsp_paused.rs`) | 1 | 2 | the type error |
| `step_3_without_watched_file_notifications` | the editor does not report the script's files | 0 | 0 | the entry only |
| `step_3_without_the_scripts_build` | the script does not run `mint build` | 0 | 0 | the entry only |
| `step_3_with_the_tab_closed_before_the_files_are_removed` | close, then remove | 0 | 0 | the entry only |
| `step_3_with_the_broken_tabs_opened_and_closed` | the two broken files were opened and closed in step 2 | 0 | 0 | the entry only |
| `step_3_with_the_broken_tabs_left_open` | the two broken tabs are still open when the files are deleted | 1 | 2 | the type error; and both `MINT0320` stay after the files are deleted |
| `step_4_the_editor_is_restarted_while_the_project_is_broken` | step 4 | | | the entry only (intended) |

Steps 1 and 2 show the type error in every run, as in Zed.

**The step that differs** from the Round 7.1 sequences is *closing the last open Mint document of the project*. Every scene of `lsp_paused.rs` opens `Other.mint` first and never closes it, so the project stayed loaded; the owner had one Mint tab. The server lets a project go when its last document closes (`did_close` in `lsp/server.rs`: the project, its compiler thread, its luau-lsp process and the last check that compiled are dropped). When the tab opens again the project is new, its first check fails, and it has no compiled text: the same state as step 4. The watched-file notification, the script's build, the order of close and remove, and tabs of the broken files that were closed again do not change the result.

**Answers to the questions about the sequence.**

- *The broken tabs open, then deleted from disk.* The server sees the watched-file notification and no `didClose` (`buffer_store.rs`, `local_worktree_entry_changed`: the buffer's file becomes `DiskState::Deleted` with the same path, and `BufferChangedFilePath`, the event that sends `didClose`, is emitted only when the path changes). It does not read the file: the tab's text stands in for it, so the deleted file is still compiled, the project does not become good, and its `MINT0320` stays until the tab is closed (`step_3_with_the_broken_tabs_left_open`).
- *Closing the last open Mint document.* The project is let go (above).
- *The check after the files are removed.* A check starts on `didOpen`, `didChange`, `didSave`, `didClose` (when another document of the project stays open) and `workspace/didChangeWatchedFiles`. The last one checks loaded projects only. With no Mint document open there was no loaded project, so nothing was checked when the files came back (0 checks in the table).

## R7.2 (b) What is kept, and when it is dropped

`what_is_kept_for_luau_lsp_and_when_it_is_dropped` in the same file, through the debug state (`luau.compiled`: the `.mint` files of the check luau-lsp is given text from; `luau.held`: the generated modules luau-lsp holds as open documents).

| What | Kept per | Dropped when |
|---|---|---|
| The compiled text: the whole last check that compiled and could be given to luau-lsp (every file's generated Luau and source map) | project | replaced by the next check that compiles; **gone with the project when its last document closes**; gone when the server stops |
| A generated module as an open document in luau-lsp (its findings) | open `.mint` file | its tab closes; the file leaves the project; luau-lsp restarts (sent again after the restart) |

- *After a check that fails:* nothing is dropped. The compiled text stays that of the last check that compiled.
- *After a tab closes while another stays open:* luau-lsp lets the module go; the project's compiled text still has the file.
- *After a file disappears from disk:* it leaves the compiled text with the next check that compiles (if its tab is open, see above: it is still compiled).
- *After the last document closes:* everything, at once. This is the owner's step 3.

## R7.2 (c) The trace

The message order in (a) comes from reading Zed's source, not from Zed. `mint lsp` can now write it down: `crates/mint-cli/src/lsp/trace.rs`, off by default, switched on by `trace` in `initializationOptions` or by the environment variable `MINT_LSP_TRACE` (a file path, or `stderr`); described in `docs/LSP.md`, "Trace". It logs each document event with the number of open documents of the project, each watched-file notification and whether any project was checked because of it, `check start` and `check end` with the number of errors, a `state` line after every check (which files have compiled text, and from which check; what luau-lsp holds; what each open document shows), what luau-lsp is given, and every `publish`.

`crates/mint-cli/tests/lsp_trace.rs` (5 tests) plays step 3 and reads the story back from the trace. Before the fix the lines were: `didClose ...: 0 document(s) still open`, `project let go`, `loaded projects checked again: none (no project is loaded)`, `didOpen ... loaded now (nothing has compiled yet)`, `compiled text: none`, `the paused entry`.

To capture step 3 in Zed (`scripts/zed-sitting.py trace on|off` writes and removes the project's `.zed/settings.json`; Zed check `sitting-trace` starts `mint lsp` with exactly those settings and reads the trace):

```fish
python3 scripts/zed-sitting.py prepare; and python3 scripts/zed-sitting.py add TypeMismatch
python3 scripts/zed-sitting.py trace on          # with Zed quit
zeditor ~/mint-zed-sitting                       # open src/shared/TypeMismatch.mint, then run step 3
cat /tmp/mint-lsp-trace.log                      # paste this
python3 scripts/zed-sitting.py trace off
```

## R7.2 the fix

**D152: a project stays loaded when its last document closes.** It keeps its compiler thread, its luau-lsp process and the last check that compiled; it shows nothing while no document is open; it is still checked on `workspace/didChangeWatchedFiles`. At most two projects are kept that way (`KEPT_WITHOUT_DOCUMENTS` in `lsp/server.rs`); a third pushes out the one closed longest ago. The `type checking is paused` entry is unchanged.

The table of (a) on the fixed server (`lsp_step3.rs`, 11 tests):

| Test | Loaded while the tab is closed | Step 3 shows |
|---|---|---|
| `step_3_as_the_owner_ran_it` | 1 | **the type error** |
| `step_3_with_another_mint_file_open` | 1 | the type error |
| `step_3_without_watched_file_notifications` | 1 (0 checks while closed; the text is from the check at the close) | the type error |
| `step_3_without_the_scripts_build` | 1 | the type error |
| `step_3_with_the_tab_closed_before_the_files_are_removed` | 1 | the type error |
| `step_3_with_the_broken_tabs_opened_and_closed` | 1 | the type error |
| `step_3_with_the_broken_tabs_left_open` | 1 | the type error; both `MINT0320` stay |
| `step_4_the_editor_is_restarted_while_the_project_is_broken` | | the entry only (intended, unchanged) |
| `a_project_without_an_open_document_shows_nothing_and_keeps_luau_lsp` | 1 | nothing while closed; one luau-lsp process for the whole session |
| `the_third_project_without_a_document_lets_the_first_go` | 2 of 3 | the first project, reopened while broken, shows the entry |
| `what_is_kept_for_luau_lsp_and_when_it_is_dropped` | | the compiled text is still there after the last close |

The table of (b) after the fix: the compiled text is dropped when the next check that compiles replaces it, when the project is pushed out by two others, and when the server stops. Not when the last document closes.

**Negative control.** With `KEPT_WITHOUT_DOCUMENTS = 0` (a project is let go at its last close, as before): `lsp_step3` 8 failed, 3 passed; and `python3 scripts/zed-sitting.py expect`, which uses luau-lsp 1.70.1, prints the entry for step 3 in place of the type error (one line of its output differs).

**The trace of step 3 now** (`lsp_trace.rs`, `step_3_in_the_trace`): `didClose ...: 0 document(s) still open`, `the project stays loaded with no document open: ROOT (its compiled text is kept)`, `loaded projects checked again: [ROOT]`, `check end ... does not compile`, `didOpen ... already loaded`, `luau-lsp is given out/shared/TypeMismatch.luau`, `compiled text: from generation 4` (the check at the close), `luau-lsp reports on ...: 1 finding(s)`, `publish src/TypeMismatch.mint: Luau.TypeError line 6`. A project pushed out writes `project let go: ROOT (...)`.

**`scripts/zed-sitting.py expect`** runs Z09 in servers of its own with `TypeMismatch.mint` as the one Mint tab, and prints steps 1 to 4. Before, it kept `Combatant.mint` open through Z09, which is why its output showed the type error while Zed did not.

**Read in Zed's source after the fix** (tag `v1.29.3`, `crates/project/src/lsp_store.rs`): `refresh_server_tree` rebuilds the set of servers from the buffers that are open and stops the others. It runs on a settings change, a toolchain activation, and a change to a manifest file. If one of these happens while no Mint tab is open, Zed stops `mint lsp`, and the next tab starts a new one: step 3 is then step 4 and shows the entry. The server cannot prevent that. The trace shows it as a second `trace started by` line.

**Results**

- Gate (`scripts/check-all.sh`), once, on `87dfeec`: exit 0 (622 Rust tests, 2 ignored; all 19 Zed checks, none skipped).
- CI on `87dfeec` (pull request 9): "Rust (ubuntu-latest)", "Rust (windows-latest)", "Catalog and extension" and "Zed extension" pass.
- With luau-lsp 1.70.1 (`zed-sitting.py expect`): step 1 type error; step 2 type error and both `MINT0320`; step 3 nothing while the tab is closed, then the type error and both `MINT0320`; step 4 the entry; after removing both, the type error.

**Not verified in Zed** (as of `60e78fd`, before the owner's third sitting; what that sitting changed is in the next section)

- Step 3 with this server. Nothing can be run in Zed here.
- The order of Zed's messages in step 3. It is read from Zed's source. No trace of a real Zed has been recorded.
- Whether Zed applies `lsp.mint-lsp.initialization_options` from a project's `.zed/settings.json`, which `zed-sitting.py trace on` writes. If not, the trace file does not appear; the fallback is in `docs/ZED.md`, "Logs".
- Whether anything in the owner's Zed stops the server while no Mint tab is open.

**For the owner to run again in Zed** (`docs/ZED.md`, Z09 and "To run again in Zed"):

1. Step 1: the type error on `TypeMismatch.mint` line 8.
2. Step 2: add both broken files; the type error stays.
3. Step 3: remove both, close the tab, add both, open the tab; the type error is shown. With the trace on, so that a failure comes with its recording.
4. Step 4, the control: the entry, in a Zed started on the broken project.

## R7.2 the owner's third sitting

Reported by the owner on 2026-11-27: pull request 9 at `60e78fd`, Zed 1.29.3, Arch-based Linux (CachyOS, kernel 7.3.5-2-cachyos), `mint` 0.1.0, luau-lsp 1.70.1, dev extension installed.

On the owner's machine: `cargo install --locked` exit 0; clippy with `-D clippy::unwrap_used -D clippy::expect_used` exit 0; `scripts/check-all.sh` exit 0.

| Step | What the owner did | Result |
|---|---|---|
| 1 | project good, one Mint tab open | type error on `TypeMismatch.mint` line 8: pass |
| 2 | add `BrokenOne` and `BrokenTwo`, tabs not touched | the type error stays: pass |
| 3 | remove both, close the `TypeMismatch` tab, add both, reopen the tab | **the type error shows: pass** (the fail before the fix) |
| 4 | remove both, quit Zed, add both, start Zed | only the `type checking is paused` entry, as designed: pass |

Also passed: hover on `if`, on `record` and on a parameter in the `func` line; Z07 with `zed-sitting.py mint off` and `mint on`; the paused entry reads clearly and goes away when the project compiles again.

**Not seen: the trace.** After `zed-sitting.py trace on` the owner found no `/tmp/mint-lsp-trace.log` and no other trace or log file. So the order of Zed's messages in step 3 is still unrecorded: it is read from Zed's source, and step 3 passing in Zed agrees with that reading but does not show the messages.

After this report only documents changed (`docs/ZED.md`, `docs/PROGRESS.md`, one line of D152 in `docs/DECISIONS.md`). No full gate was run for that commit; `python3 scripts/zed_check.py` (19 checks, with the `docs` check) and CI were.

## Round 7.2 Deferred

- **Make the trace work in a real Zed, or document the way that works.** Find out whether Zed passes `lsp.mint-lsp.initialization_options` from a project's `.zed/settings.json` to the server, or where the file went. Things to look at, none of them tried on the owner's machine: the same block in Zed's own settings file; the environment variable `MINT_LSP_TRACE`, through `lsp.mint-lsp.binary.env` or the shell Zed is started from; `"trace": "stderr"`, read in `dev: open language server logs`; whether Zed asks to trust a project before it applies its settings. This did not block the merge of pull request 9.
- **A test that fails now and then: `files_outside_a_project_and_files_that_are_not_mint` in `crates/mint-cli/tests/lsp_session.rs`.** It failed in CI on `d8d332e`, a commit that changed documents only (job "Rust (ubuntu-latest)"), and here in 1 of about 25 runs of the suite; alone it passed 60 of 60. The assertion at line 506 reads the server's stderr (`client.log()`) for "not inside a Mint project" right after `settle`, which waits for the server's answer on stdout. The test's stderr is collected by another thread, so the line can arrive after the assertion; in the failing runs the log was empty, and the server's trace shows it did say the line. The fault is in the test, since Round 6 (`8db5040`); the server is not involved, and nothing in pull request 9 touches that test. Not fixed here: the owner asked for no code change. The fix is to wait for the line (poll `client.log()` with a deadline) before asserting. `client.log()` is read in 16 places in four test files; only this one has been seen to fail.
- **Still not seen in Zed:** a broken file deleted while its tab is open (its error should stay until the tab closes); two unknown names in one file; the paused entry in Z10; whether Zed ever stops `mint lsp` while no Mint tab is open; indentation while typing; other themes, other Zed versions, macOS, Windows.

# Round 7.1 — results of the first Zed sitting

**Branch:** `arena/3fbe49a5-mint-extension` (new for this round; branched from `main` @ 0ae931b, verified == `origin/main` on 2026-11-26; 0ae931b is a merge commit with parents d0c131a and 2e3342c, and the grammar commit b6bbf72 named in `zed/extension.toml` is reachable from it).
**Resume point:** Round 7.1 closed. Open: the owner's re-run in Zed (the list under "Round 7.1 results"). After an environment reset run `git fetch origin && git reset --mixed origin/arena/3fbe49a5-mint-extension && git checkout -- crates/mint-core/src/build` (directories named `build` are not kept in workspace snapshots), then `MINT_SANDBOX_OFFLINE=1 bash scripts/setup-tools.sh` and `MINT_SANDBOX_OFFLINE=1 bash scripts/setup-zed-tools.sh`.

Plan: `docs/MINT_ROUND7_1_PLAN.md`. One full gate (`scripts/check-all.sh`) per milestone.

## R7.1 M1 Z09 root cause
- [x] M1.1 Read the rule: how luau-lsp findings are kept, cleared or withheld while the project does not compile (start from `while_mint_reports_an_error_the_last_findings_do_not_point_at_moved_lines`).
- [x] M1.2 A test that reproduces Zed's likely sequence; vary one thing at a time (file created while the server runs, `didClose` from a preview tab, `didChangeWatchedFiles`, stale `out/`).
- [x] M1.3 Write down what is true, with the test as evidence; decide (intended or bug); DECISIONS.
- [x] M1.4 Implement: no silent disappearance of type errors. Regression test and negative control.
- [x] M1.5 `scripts/zed-sitting.py expect` and `docs/ZED.md` agree with the server.
- [x] M1.6 Gate; commit; push.

### M1 result

**What is true (D150).** The server gives generated Luau to luau-lsp only after a check that compiles. `crates/mint-cli/tests/lsp_paused.rs` plays one editor sequence per test; every scene ends with `Typed.mint` unchanged and another file broken. Run against the server as it was before this round (the test file as committed, `crates/mint-cli/src/lsp/luau.rs` from `main`):

| Scene | Sequence | Before | Now |
|---|---|---|---|
| A | `Typed.mint` open, then a broken file added, reported by the editor and opened (this is `zed-sitting.py expect`) | type error shown | same |
| B | as A, without the watched-file notification | shown | same |
| C | as A, the broken file never opened | shown | same |
| D | as A, and `out/` removed while broken | shown | same |
| E | as A, then `Typed.mint` closed and opened again | shown after reopening, and also while closed | shown after reopening; nothing while closed (a closed file is not type checked) |
| F | `Typed.mint` closed while the project is good, project breaks, `Typed.mint` opened | **nothing, no word** | type error shown |
| G | `Typed.mint` opened for the first time after the project broke | **nothing, no word** | type error shown |
| H | server started while the project is broken | **nothing, no word** | note `type-checking-paused` on every open file; type error after the broken file is removed |
| I | `Typed.mint` itself edited while the project is broken | **nothing, no word** | note; type error back when the text is the compiled text again |
| J | project compiles but a new file is not in `out/` yet | nothing for files opened since, one `window/showMessage` | files luau-lsp has keep their errors; the new file carries the note with the reason |

Before: 5 of 11 tests pass (A to D and the switched-off control). Now: 11 of 11. The same was seen end to end with luau-lsp 1.70.1 through `python3 scripts/zed-sitting.py expect`, whose Z09 part now also closes `TypeMismatch.mint` and opens it again while the project is broken.

**Why the scripted run kept the finding and Zed did not.** The script is scene A: it opens `TypeMismatch.mint` before the broken files exist and never closes it. In Zed the file was, most likely, not open at the moment the project broke, or was closed and reopened afterwards (a single click opens a preview tab that the next click replaces), or the language server had been restarted in Z07/Z08 and the file was first opened after the broken files were added: scenes F, G or H. The report does not say which; all three lost the type error before, none does now without the note.

**Verdict.** Part bug, part intended. Bug (fixed): a file opened while the project was broken was never given to luau-lsp, although the last compiled check had its generated code. Intended (now said): no type errors where there is no compiled text to check; the file then carries the information diagnostic.

## R7.1 M2 Docs and scripts
- [x] M2.1 `docs/ZED.md`: Z01..Z10 results; remove the false "never run" claims; keep what is unverified; `zed` and `zeditor`.
- [x] M2.2 Z07 safe to repeat (no `mv` of the real program).
- [x] M2.3 Prerequisites: python-pip, `scripts/setup-zed-tools.sh`; the script says plainly when pip is missing (tested).
- [x] M2.4 `check-all.sh` prints the setup hint when the Python binding is missing (prove it).
- [x] M2.5 Counts in the docs generated from the check; a test fails when they differ.
- [x] M2.6 Gate; commit; push.

## R7.1 M3 Server findings from Round 7
- [x] M3.1 Hover on a keyword answers nothing (test, negative control).
- [x] M3.2 Hover on a parameter in the `func` line: map it, or document why not.
- [x] M3.3 Two unknown names in one file: report all independent ones, or document why not.
- [x] M3.4 Docs (`docs/LSP.md`, `docs/ZED.md`), Deferred list.
- [x] M3.5 Gate; CI; commit; push.

## Round 7.1 results

- Gate (`scripts/check-all.sh`): M1 exit 0 on `981e8d4` (600 Rust tests, 2 ignored, 15 Zed checks); M2 and M3 together exit 0 on `b0bc0ee` (606 Rust tests, 2 ignored, 18 Zed checks).
- CI on `b0bc0ee` (pull request 9): "Rust (ubuntu-latest)", "Rust (windows-latest)", "Catalog and extension" and "Zed extension" pass.
- With luau-lsp 1.70.1, through `python3 scripts/zed-sitting.py expect`: Z09 keeps the type error with the tab open, shows nothing with the tab closed, and shows the type error again when the file is reopened while the project is broken; hover on the parameter `record` in the `func` line gives the same box as in the body; hover on `if`, `then` and `end` gives nothing.
- New tests: `crates/mint-cli/tests/lsp_paused.rs` (11); in `lsp_navigation.rs` the keyword and the parameter hover (2); in `lsp_diagnostics.rs` two unknown names in one file (1); in `lsp/map.rs` the parameter mapping (2); in `codegen.rs` every function reports its errors (1); Zed checks `setup-hints`, `sitting-mint`, `docs`. Each fix was run once with the fix taken out, and its test failed.

**For the owner to run again in Zed** (nothing below has been seen in Zed):

1. Z09 with the fixed server: `TypeMismatch.mint` open in a tab, add the two broken files, open them, go back to `TypeMismatch.mint`. Expected: its type error on line 8 is shown throughout, and each broken file has the `type checking is paused` information entry on line 1.
2. Z07 with the new steps (`zed-sitting.py mint off`, then `mint on`).
3. Hover on `if` in `Combatant.mint` (nothing) and on `record` in line 12 (the box of Z05).

## Round 7.1 Deferred / simplified

**Simplified**

- **One gate for M2 and M3.** M2 changed documents and scripts, M3 changed Rust; the gate takes about 22 minutes on this machine. M1 had its own gate (exit 0). M2's checks (`python3 scripts/zed_check.py`, 18 checks) were run by themselves before M3 started.
- **Z07 keeps a rename, done by a script.** The plan offered a `binary.path` setting that names a missing file. That does not show the message under test: with `binary.path` set the extension does not look at `PATH`, and Zed reports its own "cannot start" error. `zed-sitting.py mint off|on` writes the path down before renaming, prints it, and refuses every case that could lose the program (`sitting-mint` check).
- **pip is a prerequisite of the checks only.** `local-grammar` and `remote-grammar` now work without the Tree-sitter binding, so installing the extension needs no pip. The prerequisites table says what needs it.
- **Counts: the table of checks only.** `update-docs` writes the ten result lines with counts into `docs/ZED.md`, and the `docs` check compares them. Counts in `docs/PROGRESS.md` are a record of earlier rounds and are not rewritten.

**Deferred, with the reason**

- **Which sequence the owner's Z09 was** (scene F, G or H in the M1 table) is not known; the report does not say which tabs were open when. All three are covered.
- **The fix for Z09, the `type-checking-paused` entry, the new Z07 steps, hover on a keyword and on a parameter, and two unknown names in one file have not been seen in Zed.** They are tested against the server with scripted sessions (the stand-in luau-lsp in the gate, luau-lsp 1.70.1 through `zed-sitting.py expect`). The owner's re-run is the list in the final report.
- **A closed file is not type checked** (Round 6, unchanged). In Zed a preview tab closes a file when the next one is clicked; its type errors then leave the diagnostics list until it is opened again. No entry says so, because a closed file has nowhere to show one.
- **No paused note when luau-lsp is missing or switched off.** That case is said once with a message (Z08), as before.
- **Hover on a parameter with a default value** answers nothing: the generated signature names it `__mint_arg_N`. So do the function's name and the types on a `func` line.
- **Errors in declarations stop at the first in a file** (misspelled keyword, duplicate member, malformed parameter): the later steps need the complete member list (D151).
- **An unknown name in a field's default value** is reported by luau-lsp, not by Mint, so it shows only when the project compiles.
- Still open from Round 7, untouched here: indentation while typing and theme colours unverified in detail; the wasm build runs only in CI; Zed's packaging tool not run; the grammar accepts more than the compiler (D145); the outline loses the next `func` after some broken lines; `interface` members indented; the private repository needs `local-grammar` and blocks registry publishing; no completion.

---

# Round 7 — Zed extension for Mint

**Branch:** `arena/8b0a8b36-mint-extension` (branched from `main` @ f3e8bc6, fast-forwarded to `origin/main` @ d0c131a on 2026-11-26). Pull request 8.
**Resume point:** Round 7 closed; Zed sitting unrun by owner. The sitting is Z01..Z10 in `docs/ZED.md`. Runtime strictness, which was planned as Round 7, is Round 8; the reserved lint stage `runtime` is unchanged (D149).
After an environment reset run `git fetch origin && git reset --mixed origin/arena/8b0a8b36-mint-extension && git checkout -- crates/mint-core/src/build` (directories named `build` are not kept in workspace snapshots), then `MINT_SANDBOX_OFFLINE=1 bash scripts/setup-tools.sh` and `MINT_SANDBOX_OFFLINE=1 bash scripts/setup-zed-tools.sh`.

Plan: `docs/MINT_ROUND7_PLAN.md`. Each milestone below has at most 7 steps, upstream first.

**Nothing in this round ran inside Zed.** Every result below comes from `python3 scripts/zed_check.py` (Tree-sitter library plus Zed's rules as read from its source), from Rust tests on the host, or from `mint lsp` driven by a script. What that leaves open is listed under "Round 7 Deferred".

## R7 M0 Spike
- [x] M0.1 Toolchain reachability, each tested: `wasm32-wasip2`, wasi-sdk, a `tree-sitter` CLI, `zed_extension_api`, Zed's docs and source. Decide what is built here, what in CI, what by the owner.
- [x] M0.2 Read the fetched Zed docs and source; record what a grammar must contain, where it can live, how `file://` plus a commit works.
- [x] M0.3 `zed_extension_api` signatures for the server command and for settings, copied from the fetched source.
- [x] M0.4 A parser generator that runs in the sandbox (the official CLI cannot be downloaded here).
- [x] M0.5 Grammar approach decided with evidence: prototype, count of `.mint` files that parse without ERROR nodes; decision and license in DECISIONS. → D141.
- [x] M0.6 Spike note below; commit; push. (The prototype became the M1 grammar, so M0 to M6 share the gate run at the end of the round.)

### M0 spike note (probed 2026-11-26)

**1. Reachability from the sandbox.**

| Item | Result |
|---|---|
| `wasm32-wasip2` Rust target | not available (`static.rust-lang.org` unreachable; the fallback toolchain has only the host and `wasm32-unknown-unknown`) |
| wasi-sdk, clang | not available (GitHub release assets do not download; clang is not installed; gcc is) |
| prebuilt `tree-sitter` CLI (npm, cargo, PyPI) | not available (the npm package only downloads a release asset) |
| parser generator from source (tree-sitter 0.25.10 generator crate) | **works**; built offline by `scripts/setup-zed-tools.sh`; needs Node |
| test runtime | **works**: gcc compiles `parser.c` and `scanner.c`; the PyPI `tree-sitter` 0.27.0 binding loads the result and runs queries |
| `zed_extension_api` 0.7.0 from crates.io | not available (crates.io unreachable) |
| `zed_extension_api` 0.7.0 from pinned Git sources, host `cargo check` and `cargo test` | **works** (89 packages) |
| Zed's docs (`zed.dev`) | not available; read from the `zed-industries/zed` repository at commit `a3ce8d5e` instead |
| Zed's packaging tool (`zed-extension`) | not available |
| wasm build of the extension | cannot run here → CI job "Zed extension" |
| Zed itself | not available → the owner's sitting |

Decided: grammar generation, every query check and the host tests of the Rust part run here and in the gate; the wasm build runs in CI; installing and using the extension is the owner's sitting.

**2. Grammar approach: a grammar written for Mint (D141),** with Lua and Luau rules taken from two MIT grammars and credited in `tree-sitter-mint/LICENSE`. Prototype result: 133 of 133 `.mint` files parsed with no ERROR node.

**3. `zed_extension_api` 0.7.0, from the fetched source** (`crates/extension_api` at Zed commit `c4d75ea6`):
- `trait Extension: Send + Sync` with `fn new() -> Self where Self: Sized`; `register_extension!(Type)`; `type Result<T, E = String>`.
- `fn language_server_command(&mut self, _language_server_id: &LanguageServerId, _worktree: &Worktree) -> Result<Command>`
- `fn language_server_initialization_options(&mut self, _language_server_id: &LanguageServerId, _worktree: &Worktree) -> Result<Option<serde_json::Value>>`
- `fn language_server_workspace_configuration(&mut self, _language_server_id: &LanguageServerId, _worktree: &Worktree) -> Result<Option<serde_json::Value>>`
- `struct Command { command: String, args: Vec<String>, env: EnvVars }` (`EnvVars` is a list of name and value pairs).
- `Worktree`: `id()`, `root_path()`, `read_text_file(path)`, `which(binary_name) -> Option<String>`, `shell_env() -> EnvVars`.
- `settings::LspSettings::for_worktree(language_server_name: &str, worktree: &Worktree) -> Result<LspSettings>`; `LspSettings { binary: Option<CommandSettings>, initialization_options: Option<serde_json::Value>, settings: Option<serde_json::Value> }`; `CommandSettings { path: Option<String>, arguments: Option<Vec<String>>, env: Option<map of String to String> }`.
The crate in `zed/` compiles against these (host target).

**4. Where the grammar lives:** in this repository, `tree-sitter-mint/`. `[grammars.mint]` takes `repository`, `rev` and `path` (a subdirectory). Zed runs `git init`, `git remote add origin <repository>`, `git fetch --depth 1 origin <rev>`, `git checkout <rev>` and compiles `<path>/src/parser.c` and `scanner.c`; it does not run the generator, so the generated parser is committed (D142). `repository` may be a `file://` address of a local clone; `rev` must then be a commit of that clone. The repository is private, so the owner's install uses that (D148).

## R7 M1 Grammar and corpus
- [x] M1.1 `tree-sitter-mint/grammar.js` and `src/scanner.c`, from `docs/LANGUAGE.md` and the compiler's lexer and parser.
- [x] M1.2 Corpus: 128 cases in 12 files (`tree-sitter-mint/test/corpus/`).
- [x] M1.3 Differential check with the file list in the script (`git ls-files '*.mint'`): **139 of 139 files parse with 0 ERROR and 0 MISSING nodes.** The compiler (`mint schema`) accepts 135 of them; the other 4 are listed with their codes and are not syntax errors (one fixture that tests a missing plugin, MINT0121; three highlight tests that gather constructs which cannot share one compilable file).
- [x] M1.4 Luau coverage: 202 of 204 `.luau` and `.lua` files in the repository parse as a function body; the 2 others are `parser-gaps/{iflocal,integer}.luau`.
- [x] M1.5 Negative set: 14 broken files (the `clName` typo among them) all give ERROR nodes; 600 cut or reversed inputs, 3000 nested parentheses, 2000 unclosed blocks and an 857 KB file parse without crash or hang.
- [x] M1.6 Corpus against the compiler: 113 of 128 cases are accepted by `mint schema`; the 15 others are listed with their codes (8 use an annotation whose plugin is not loaded; 7 are where the grammar is wider on purpose, D145).
- [x] M1.7 Generated parser committed, because Zed requires it (D142); `generated` check compares it with a fresh run.

## R7 M2 Queries
- [x] M2.1 `highlights.scm` (65 patterns), `brackets.scm` (22), `indents.scm` (18), `outline.scm` (15), `overrides.scm` (2).
- [x] M2.2 Highlight tests: 291 assertions in 6 files (`zed/tests/highlight/`), comment-and-caret format as in Tree-sitter's highlight tests, with `!name` for "not this capture".
- [x] M2.3 Every word in `data/keywords.json` (headers, declarations, body, order, annotations, plugin annotations, Luau) is asserted at least once; the check fails otherwise.
- [x] M2.4 All 27 capture names used are in Zed's documented list; none is unconfirmed.
- [x] M2.5 Outline tests: 59 entries over 9 files (6 example files, 3 of the highlight test files).
- [x] M2.6 Brackets: 1363 pairs in 145 files matched. Indents: 411 multi-line blocks agree with the files' own indentation.

## R7 M3 Manifest and language config
- [x] M3.1 `zed/extension.toml`: id `mint`, version 0.1.0, `schema_version = 1`, author `I3yne` with GitHub's no-reply address (the repository owner's login; the account has no public e-mail), repository, grammar registration, `[language_servers.mint-lsp]`. Licence: the repository's `LICENSE` (MIT); the manifest format has no licence key.
- [x] M3.2 `zed/languages/mint/config.toml`: name, grammar, `path_suffixes = ["mint"]`, `line_comments = ["-- "]`, brackets, `tab_size = 4` (the repository's style), indent patterns.
- [x] M3.3 `manifest` check: required keys present, no key outside the fields of Zed's `LanguageConfig` and `ExtensionManifest` structs, both indent patterns compile and behave on fixed lines, every `not_in` scope exists in `overrides.scm`.
- [x] M3.4 `rev`, `fetch`, `local-grammar-command` checks (D142, D148).

## R7 M4 Rust glue for `mint lsp`
- [x] M4.1 `zed/` crate (cdylib, `zed_extension_api` 0.7.0). `src/logic.rs`: plain functions for the command, the environment and the missing-program text.
- [x] M4.2 Settings pass-through; no new key (D147).
- [x] M4.3 No bundled binary, no downloader.
- [x] M4.4 Tests: 16 in `zed/` (host target); `crates/mint-cli/tests/zed_extension.rs` runs the logic's 10 tests in the workspace and adds 3: the documented option keys equal the keys `Options::from_json` reads; the manifest and `docs/ZED.md` use the same names; the command the extension builds starts the real `mint lsp`, which answers `initialize` with all five options set and exits 0.
- [x] M4.5 wasm build: in CI job "Zed extension" (`cargo build --release --target wasm32-wasip2` in `zed/`). It cannot run in the sandbox.

## R7 M5 Docs and the Zed sitting
- [x] M5.1 `docs/ZED.md`: prerequisites, install, settings, logs, limits, how it was checked, registry notes.
- [x] M5.2 README and GETTING_STARTED: Zed is the editor path; the VS Code extension is marked legacy. `extension/` itself is untouched.
- [x] M5.3 Sitting Z01..Z10 in fish, each with action, expected observation and what to paste back; all marked unrun.
- [x] M5.4 `scripts/zed-sitting.py`: `prepare` builds the sitting project from `examples/combat`; `expect` drives `mint lsp` through the same steps without an editor. The expected lines in `docs/ZED.md` are copied from a run of `expect` here (luau-lsp 1.70.1).

## R7 M6 Wrap-up
- [x] M6.1 `python3 scripts/zed_check.py` is in `scripts/check-all.sh`; CI has the job "Zed extension".
- [x] M6.2 Registry requirements noted in `docs/ZED.md` only.
- [x] M6.3 Resume point set; runtime strictness recorded as Round 8 (D149).
- [x] M6.4 Gate and CI.
  - Local gate: `scripts/check-all.sh` exit 0 (589 Rust tests, 2 ignored; all 15 Zed checks, none skipped). It was started just before the last edits of this round, which were text in `docs/` and a guard in `scripts/zed-sitting.py prepare`; after those, `python3 scripts/zed_check.py`, the `zed_extension` test and `zed-sitting.py prepare` and `expect` were run again on the final tree.
  - CI on `8102af3`: "Zed extension" passed with every step run (the 15 checks with `MINT_ZED_REQUIRE_ALL=1`, the crate's format, lints and tests, and **the `wasm32-wasip2` build**); "Rust (windows-latest)" and "Catalog and extension" passed. The result for the final commit is in the pull request.

## Round 7 Deferred / simplified (agent fills in)

Not verified at all (needs Zed):
- **The extension has never been installed or run in Zed.** Z01..Z10 in `docs/ZED.md` are unrun.
- Whether Zed accepts a grammar of ABI 14 (D142).
- Whether Zed's highlighting, outline and indentation match the rules re-implemented in `scripts/zed_check.py`. Indentation while typing is the least certain: no check exercises it.
- Where Zed shows the "`mint` was not found" text (Z07).
- Whether each of the 27 capture names has a colour in the owner's theme.

Simplified, with the reason:
- **wasm build only in CI.** The sandbox has no `wasm32-wasip2` target and no route to crates.io.
- **Zed's packaging tool was not run.** It cannot be downloaded here. The `manifest` and `queries` checks cover what was read from its source: required keys, every query compiles, only allowed files in the language directory.
- **Highlight and outline tests use a runner in `scripts/zed_check.py`, not `tree-sitter test` and `tree-sitter highlight`.** The CLI is not installable here; the corpus format and the caret assertion format are the CLI's, so the files would work with it.
- **The grammar is wider than the compiler** (D145): text the compiler rejects for line-layout reasons parses without an error node. Seven corpus cases pin this.
- **Recovery after some errors loses the next function** in the tree and the outline: after an unclosed string, a missing type, or a keyword with nothing after it (D145).
- **Interfaces indent their members**, though three repository files do not (D146).
- **The extension's `Cargo.lock` is not committed** (D143): Zed and CI resolve dependencies when they build.
- **The private repository** needs `local-grammar` before the dev-extension install (D148), and blocks registry publishing.

Found on the way, not fixed (server behaviour from Round 6, outside this round):
- Hover on a parameter in the `func` line answers nothing; hover on the same name in the body works.
- Hover on a keyword (`if`, `then`, `end`) shows the type of the enclosing function.
- A file with two unknown names shows only the first (the compiler stops at the first such error per file).

Still deferred from Round 6: completion; only open documents reach luau-lsp; Windows only under CI.

---

# Round 6 — Mint language server (`mint lsp`)

**Branch:** `arena/da4b3903-mint-extension` (new for this round; branched from `main` @ 45e73fa, verified == origin/main on 2026-11-25). No Studio sitting this round; compile-time only.
**Resume point:** Round 6 is complete: M0 to M7 ticked; pull request 7 is open. M0 and M1 were gated on `7ffc045`, M2 to M5 on `a895a0b`, M6 and M7 on the final commit (`scripts/check-all.sh` exit 0 each time). After an environment reset run `git fetch origin && git reset --mixed origin/arena/da4b3903-mint-extension && git checkout -- crates/mint-core/src/build` (directories named `build` are not kept in workspace snapshots), then `MINT_SANDBOX_OFFLINE=1 bash scripts/setup-tools.sh`.

Plan: `docs/MINT_ROUND6_PLAN.md`. Each milestone below has at most 7 steps, upstream first. One full gate (`scripts/check-all.sh`) per milestone.

## R6 M0 Spike
- [x] M0.1 Dependencies: test whether an LSP crate set can be fetched; decide (crate or hand-written JSON-RPC); log in DECISIONS. → D135: hand-written JSON-RPC on `serde_json`.
- [x] M0.2 Overlay spike: Mint diagnostics for an unsaved buffer with nothing written to disk; time on `examples/arena` and on a generated 1k-class project.
- [x] M0.3 Source map direction: both ways at column level? List the spans that map nowhere.
- [x] M0.4 Is luau-lsp available in the sandbox (batch `analyze` and `lsp` mode)?
- [x] M0.5 Spike note with the measurements and decisions below; gate; commit; push. (The spike prototype became the M1 code, so M0 and M1 share one gate.)

### M0 spike note (measured 2026-11-25, release build, 2 CPUs, 3.9 GB RAM)

**1. Dependencies (D135).** crates.io is not reachable from the sandbox (`index.crates.io`, `crates.io`, `static.crates.io`: no connection). GitHub is. Decision: no LSP crates; JSON-RPC by hand on `serde_json`. `Cargo.lock` untouched.

**2. In-memory overlay (D136).** `mint_core::build::Session`: editor buffers replace files, every stage runs, nothing is written. Time for Mint diagnostics after one edit in an unsaved buffer (`cargo test --release -p mint-core --test session_cost -- --ignored --nocapture`):

| project | first check | one buffer edited, idle | same, both CPUs busy | buffer with a syntax error | resident memory |
|---|---|---|---|---|---|
| `examples/arena` (30 classes) | 92 ms | 43 ms | 72 ms | 24 ms | 9 MB |
| generated, 1000 classes | 2.87 s | 1.60 s | 2.37 s | 0.85 s | 100 MB |

The cost is linear in the project: about 1.6 ms per class for a check that compiles one class. Before the memo (batch `mint build`, nothing to do) the same projects took 91 ms and 2.6 s. Where the 1.6 s goes at 1000 classes: indexing passes 0.74 s, class emission 0.69 s (0.34 s built-in usage scan, 0.20 s cache keys), replicated-write scan 0.09 s. These passes look across files and run again in full; see D136 for why they are not remembered.

**3. Source map.** One direction only: generated position → source position (`SourceMap::lookup`). Lines are preserved for the lines of the source file; columns are corrected by per-line edits. Generated lines after the last source line (constructor, `is`, `cast`, type exports) map to a declaration line, column 1. There is no source → generated lookup; M5 has to build it by inverting the per-line edits. Measured on `examples/arena`: of 11 629 non-blank source characters, 7 617 (65 %) have a generated position and 7 402 (64 %) are the same character there. What maps nowhere is every declaration Mint rewrites: header lines (`className`, `extends`, `use`, `tags`, annotations), `var` lines, `func`/`static func`/`on` signature lines, and all of `enum`, `struct` and `interface` files. Function bodies map both ways. Of 1 131 generated lines, 562 (50 %) are after the source and have no column mapping.

**4. luau-lsp.** Present: `tools/luau-lsp` 1.70.1, built from source by `scripts/setup-tools.sh` (the release download host is blocked). Both `analyze` and `lsp` mode run; the `initialize` latency is measured in M6 (the spike probe timed the first log notification, not the response, so its figure is not reported). So M4 and M5 can run against the real binary here; CI has no luau-lsp and uses a stand-in.

## R6 M1 Session API
- [x] M1.1 `BuildContext` gains overlays and a no-write mode; every stage honours them.
- [x] M1.2 `Session`: holds config, plugins, compiler hash and an in-memory artifact cache; `check()` returns diagnostics without writing; `build()` is the batch path.
- [x] M1.3 `mint build` and `mint check` run on the same code path as `Session`.
- [x] M1.4 Dependents: which files must be re-diagnosed when a class changes (import graph).
- [x] M1.5 Tests: snapshot byte-identical; overlay == save + `mint check`; dependents re-diagnosed; nothing written.
- [x] M1.6 Gate green (`scripts/check-all.sh` exit 0 on `7ffc045`); committed; pushed.

## R6 M2 Server skeleton
- [x] M2.1 Message layer: Content-Length framing, JSON-RPC requests, notifications, errors. (`crates/mint-cli/src/lsp/rpc.rs`)
- [x] M2.2 `mint lsp` over stdio: initialize/initialized, shutdown/exit, didOpen/didChange/didSave/didClose, root from `mint.config`.
- [x] M2.3 Never panic: handler isolation, internal error to the client, logs to stderr, never stdout.
- [x] M2.4 Debounce on-change work; cancel stale work when a newer edit arrives. (D137)
- [x] M2.5 Scripted LSP client for tests (real process over pipes, `crates/mint-cli/tests/support/mod.rs`); `tests/lsp_session.rs`: open/edit/save/close, malformed message, handler panic, compiler panic.
- [x] M2.6 Gate; commit; push. (M2 to M5 share one gate, see M5.6.)

## R6 M3 Mint diagnostics
- [x] M3.1 Diagnostic to LSP: range, severity, code, certainty in `data`, causes in the message, related information. (`lsp/convert.rs`)
- [x] M3.2 Stage mapping: `save`-stage lints on change, `compile` and `post-compile` on save. (D137; all eight lints are `compile` stage today, so every lint waits for the save unless `onChange: "all"`.)
- [x] M3.3 Stale diagnostics cleared; dependents re-published.
- [x] M3.4 Fixtures per severity and certainty. (`tests/lsp_diagnostics.rs`)
- [x] M3.5 Property test: after a random edit sequence the server's diagnostics equal a fresh check of the final text. It found one real defect (an unchanged list kept an old document version), fixed.
- [x] M3.6 Gate; commit; push. (Shared gate, see M5.6.)

## R6 M4 luau-lsp proxy
- [x] M4.1 Run luau-lsp on the generated output; a missing program is one informational message and Mint's diagnostics go on. (`lsp/luau.rs`, D138)
- [x] M4.2 Map findings back through the source map; what is not text the author wrote goes on the declaration it was generated for, else on the class declaration, certainty `possible`, no fix.
- [x] M4.3 Unsaved buffers: the generated text is sent to luau-lsp in memory; `out/` is not written (D138).
- [x] M4.4 `analyzerFlags` from `mint.config` are forwarded as `--flag:NAME=VALUE`. (There is no separate setting under the `type` lint category: Mint has no type lints of its own to configure, D123.)
- [x] M4.5 Mint and luau-lsp findings on one span are both kept, labelled by `source` (`mint`, `luau-lsp`).
- [x] M4.6 Tests with a stand-in luau-lsp (`crates/fake-luau-lsp`, `tests/lsp_luau.rs`, 13 tests): mapping in both encodings, generated-code findings, missing program, crash and restart, crash loop, waiting for a build, failing Rojo, flags. Real luau-lsp 1.70.1: run by hand on `examples/arena` in the sandbox (see "M4 real run" below); not part of the gate.
- [x] M4.7 Gate; commit; push. (Shared gate, see M5.6.)

### M4 real run (luau-lsp 1.70.1, `examples/arena`, by hand, not in the gate)

A built copy of `examples/arena`, `Enemy.mint` open, two wrong lines typed into an unsaved buffer (`local wrong: number = "text"`, `local other: string = value`). Result: two `Luau.TypeError` and two `Luau.LocalUnused`, each on the exact words in the `.mint` buffer, with the fix text for the type mismatches; `out/` untouched. First answer after opening: 3.1 s (luau-lsp starting and loading the Roblox definitions). After an edit: 0.34 s. Hover on a parameter answered `local value: number`; hover on `Vector3` answered its type; go-to-definition of a parameter went to its `func` line. Without the Rojo sourcemap luau-lsp reported false errors on every generated `require`, which is why the proxy does not start it without one.

## R6 M5 Navigation
- [x] M5.1 Reverse position mapping (`.mint` to generated) with "maps nowhere" as no answer. (`lsp/map.rs`: a column is trusted only when the same word is at both positions at the same offset.)
- [x] M5.2 Hover and definition proxied through luau-lsp. (`lsp/features.rs`, D139)
- [x] M5.3 Mint-side definition and document symbols from the index, across files: class names, `Class.member`, `self.member`, bare members (after luau-lsp, because a local may shadow them), inherited members; symbols for funcs, `var`, signals, `@replicated` fields.
- [x] M5.4 Completion: not implemented, recorded under Deferred with the reason.
- [x] M5.5 Scripted tests for each request, including the "maps nowhere" cases (`tests/lsp_navigation.rs`, 10 tests).
- [x] M5.6 Gate; commit; push. (`scripts/check-all.sh` exit 0 on `a895a0b`, covering M2 to M5.)

## R6 M6 Robustness and cost
- [x] M6.1 Fuzz the message layer. `tests/lsp_fuzz.rs` starts the real `mint lsp` and sends a seeded random sequence (10 to 59 steps) of valid, invalid and out-of-order messages: lifecycle messages at the wrong time, edits with positions outside the document, unknown URIs, wrong types in every field, raw bytes, bad `Content-Length`, responses nobody asked for, the panic hook. After each run: the process is alive, every request got exactly one answer with a result or an error, stderr holds no panic outside the hook, the process exits on `exit`, the run took under 60 s. 40 runs in the gate (13 s); 340 runs with two seed ranges passed and found nothing. Three seeded unit tests on `read_frame` and `apply_changes` (random bytes, a declared length far beyond the input, random edits in all three encodings). Limit: the fuzzer runs with `luauLsp: false`; the proxy has its scripted tests only.
- [x] M6.2 Measured with `tests/lsp_cost.rs` (see "M6 numbers").
- [x] M6.3 `tests/lsp_load.rs`: a 6,600-line file (200 funcs) is checked, broken on its last body line, repaired, outlined and navigated; 120 files open at once, one renamed class reported in exactly the 11 files that name it, all closed again and the server left with 0 documents. Both in the gate, 13 s together.
- [x] M6.4 Numbers recorded below; gate; commit; push. (Shared gate, see M7.4.)

### M6 numbers

`cargo test --release -p mint-cli --test lsp_cost -- --ignored --nocapture`, release build, 2 CPUs, Linux sandbox, luau-lsp 1.70.1, one run of the table (12 edits per row). "Loaded" means two other threads spin for the whole session, so the server has no idle CPU. Times are from the message being written to the server answering that nothing is left to do, so they include luau-lsp's answer where it runs. Debounce 0 unless said; the default debounce adds 150 ms.

| | arena (30 classes), idle | arena, loaded | 1,000 classes, idle | 1,000 classes, loaded |
|---|---|---|---|---|
| `initialize` answered after process start | 2 ms | 9 to 15 ms | 2 ms | 9 to 12 ms |
| Mint only: open to first diagnostics | 96 ms | 118 ms | 2.3 s | 3.5 s |
| Mint only: `didChange` to diagnostics, median (max) | 43 ms (49) | 59 ms (96) | 1.66 s (1.95) | 2.40 s (2.61) |
| Same with the default 150 ms debounce | 192 ms (215) | not run | 1.74 s (1.80) | not run |
| With luau-lsp: open to first results (starts luau-lsp) | 2.2 s | 3.7 s | 4.9 s | 7.3 s |
| With luau-lsp: `didChange` to settled, median (max) | 45 ms (51) | 91 ms (100) | 2.40 s (2.85) | 4.67 s (5.04) |
| With luau-lsp: a type error typed, until shown | 44 ms | 95 ms | 2.55 s | 5.15 s |
| With luau-lsp: taken back, until cleared | 44 ms | 98 ms | 2.57 s | 5.06 s |
| Hover round trip, median | 0.5 ms | 0.4 ms | 1.0 ms | 0.8 ms |
| Hover round trip, first after an edit (max) | 36 ms | 86 ms | 2.9 s | 4.6 s |
| `documentSymbol` | 0.5 ms | 1.4 ms | 0.7 ms | 0.5 ms |
| `mint lsp` memory (resident = peak) | 10 MB | 10 MB | 165 MB | 165 MB |
| luau-lsp memory (resident) | 140 MB | 140 MB | 327 MB | 327 MB |

200 documents of the 1,000-class project open at once, Mint only, idle: all open to settled 2.2 s, one `didChange` 1.5 s, 165 MB. Open documents cost nothing measurable; the project does.

What the numbers say:

- **On a 30-class project the server is fast**: an edit to diagnostics, type errors included, in about 45 ms plus the debounce.
- **On 1,000 classes an edit takes 1.7 s without luau-lsp and 2.4 s with it, and twice that on a busy machine.** That is too slow to feel live. The Mint part is the cross-file passes, which rerun in full on every check (D136; `emit_classes` and discovery dominate). The luau-lsp part is its own re-check; the fixture is its worst case, since every class calls the one before it, so one edit makes 500 modules stale. Not fixed in this round; see Deferred.
- **The first hover after an edit in the 1,000-class project waits 2.9 s (4.6 s loaded)** for luau-lsp to check the dependency chain; later ones take 1 ms. It stays under the 10 s after which the server answers nothing.
- **One class with very many members is slow, and the cost grows with the square of the member count.** `mint build`, release, single runs, one file: 200 funcs of 30 lines (6,600 lines) is the load test and is fine; 750 one-line funcs 1.3 s; 1,500 funcs 4.4 s; 3,000 funcs 16.6 s (49 s in a debug build). 15,000 lines in 300 funcs: 3.2 s; in 30 funcs: 1.9 s. This is the compiler, not the server: `mint build` has the same cost. The first version of the load test used 3,000 funcs and took 200 s, which is how it was found. Not fixed; see Deferred.

## R6 M7 Docs and CI
- [x] M7.1 `docs/LSP.md`: how to run it, a generic client configuration, options, what Mint answers and what luau-lsp answers, luau-lsp setup, behaviour when something is missing, limits, protocol details, what was tested and how. No editor-specific claims.
- [x] M7.2 The LSP tests are ordinary test targets of `mint-cli`, so the existing CI Test step runs them on Linux and Windows. The stand-in luau-lsp became its own workspace package (`crates/fake-luau-lsp`), so `cargo test --workspace` builds it; as an example target it was not built by the CI command (D140). The Test step now keeps its output and a following step turns each failed test into an annotation on the run. `check-all.sh` is unchanged and remains the local gate.
- [x] M7.3 Nothing new for `ERRORS.md` or `LINTS.md`: Round 6 adds no `MINT` code and no lint. `PANIC_ALLOWLIST.md` gained the test-hook panic. `README.md` points to `docs/LSP.md`.
- [x] M7.4 Final gate: `scripts/check-all.sh` exit 0 on `41889a4` (15m19s; 576 Rust tests, 42 of them LSP session tests in 6 targets, plus 24 unit tests in `lsp/`). Pull request 7 checks on `41889a4`: `Rust (ubuntu-latest)`, `Rust (windows-latest)`, `Catalog and extension` all pass. The Windows job failed on the two commits before it; cause and fix in D140.

## Round 6 Deferred / simplified (agent fills in)

- **Completion (M5.4): not done.** Completion is asked for at the cursor while a line is half typed. At that moment the buffer usually does not compile, so there is no generated text for luau-lsp that matches it, and the last text that did compile has other positions. Answering from the older text would offer names at the wrong place. Needs: a way to generate code for a body that is incomplete at the cursor.
- **The edited file is not parsed alone first (D136 said it would be).** A check that fails in the first stage already returns early (24 ms on `examples/arena`, 0.85 s at 1000 classes). A second, faster source of syntax errors for one file needs a rule for merging with the full check's list; not written.
- **Type checking needs `out/` to exist (D138).** luau-lsp finds modules through the Rojo sourcemap, which lists files on disk. Before the first `mint build`, or after a new class is added and not yet built, type checking waits and says so once. The server does not build by itself unless `buildOnSave` is set.
- **Only open documents are sent to luau-lsp.** A type error in a class that is not open is not shown until the file is opened (`mint check` shows all). luau-lsp's workspace diagnostics are off, on purpose: with 1000 generated modules they would be analysed on every start.
- **Hover is luau-lsp's text, unchanged.** It shows Luau types (`HeroInternal`, `self` parameters), not Mint syntax. Hover on declarations (`var`, `func` signatures, `signal`) answers nothing, because those lines are rewritten.
- **Go-to-definition on `Class.new`, `is`, `cast` answers nothing.** They are generated; there is no line that declares them.
- **Large projects are not live (M6).** 1,000 classes: 1.7 s from an edit to Mint's diagnostics, 2.4 s with luau-lsp, on an idle 2-CPU machine. Needs: the cross-file passes (discovery, `emit_classes`) made incremental, which D136 left out; and for luau-lsp, measuring how much of its part is the 500-deep dependency chain of the fixture.
- **A class with thousands of members compiles in quadratic time (M6).** 3,000 funcs in one file: 16.6 s in a release build. `Span::new` and `Span::at_line_column` scan the source from its start for every position, and they are called per member in discovery and code generation. Needs: a line index built once per file and passed to those calls. Affects `mint build` equally.
- **The fuzzer does not cover the luau-lsp proxy (M6.1).** It runs with `luauLsp: false`. The proxy is covered by 13 scripted tests against the stand-in.
- **Windows: the server has run only under the test suite in CI.** No session with a real editor or a real luau-lsp has run on Windows. Settings sent to luau-lsp use `/` there (D140); that choice is from reading how luau-lsp resolves them, not from a run.
- **No automated test runs the real luau-lsp.** The gate and CI use the stand-in. The real one is exercised by `tests/lsp_cost.rs` (on demand; it asserts that a typed type error is reported and cleared) and by the M4 hand run.
- **luau-lsp is not restarted when the definitions file changes on disk**, only when its command line changes (`analyzer`, `definitions` path, `analyzerFlags`).

---

# Round 5 — pipeline refactor, honest diagnostics, lint registry

**Branch:** `arena/a61b08b1-mint-extension` (branched from `main` @ 9456211, verified == origin/main on 2026-11-25). No Studio sitting this round; compile-time only.
**Resume point:** Round 5 is complete: M0–M7 ticked and gated; pull request 6 is open. Nothing is in progress. Note: after an environment reset run `git fetch origin && git reset --mixed origin/arena/a61b08b1-mint-extension && git checkout -- crates/mint-core/src/build` (directories named `build` are not kept in workspace snapshots), then `MINT_SANDBOX_OFFLINE=1 bash scripts/setup-tools.sh`.

## M0 Spike and safety net
- [x] M0.1 Real numbers recorded (see "M0 numbers" below): no CI config; build_report_with_mode ≈2029 lines; build.rs 2162 lines; codegen.rs 4042 lines; src non-test unwrap/expect = 186.
- [x] M0.2 Snapshot oracle exists and passes: `scripts/mint-snapshot.py write|check` + `scripts/check-snapshot.sh` (wired into check-all.sh). 25 projects × debug/release = 50 builds (48 ok; r3-system-cycle intentionally fails both modes, writes nothing), 932 output files hashed, 133 `.mint` files schema-snapshotted (132 ok; bad-side.mint intentionally fails strict schema). Manifest: tests/snapshot/manifest.json. Verified: `check` byte-identical after `write`.
- [x] M0.3 M3 stage table written below ("Stage-continue table").
- [x] M0.4 Decisions D123 (D-new-1, luau-lsp owns type checking), D124 (D-new-2, certainty/applicability), D125 (D-new-3, lint levels) recorded in DECISIONS.md.

### Stage-continue table (M0.3, read from build_report_with_mode)
Stages in pipeline order. "Can continue" = can still run and produce diagnostics after that stage errors. Since nothing is emitted when any error exists (M3 rule), continuing only serves diagnostic collection.

| Stage | Depends on | If it errors, these can still run | Notes |
|---|---|---|---|
| config/load + path validation | — | nothing | Fatal. Everything needs config + canonical paths. |
| discover + read | config | nothing | Fatal. No inputs, no index. |
| index (parse + resolve) | discover | nothing today; per-file: files that parsed can still be checked by later stages (M3 work) | `index_sources_with_plugins` returns first error via `?` per file. All downstream stages take `&index`/`&parsed`. |
| remote_ir | index | replication_ir, schedule | `remote::collect` + `annotate_schemas`. replication::collect does NOT read remote annotations (works off schemas + data shapes), so the two IR stages are independent given the index. emit_classes needs remote info (facades, `has_remotes`, `opposite_module`) → blocked. |
| replication_ir | index | remote_ir, schedule | `replication::collect` + external-write scan (MINT1206) + tags-strict (MINT0731). emit_classes needs `replicated.for_class` → blocked. |
| schedule | index | remote_ir, replication_ir, emit_classes (mechanically) | `build_composed` ×2. emit_classes only needs the `schedule_require` string (computed from schema flags, not schedule content), but the generated code would require a missing MintSchedule.luau → cascade. emit_project (bootstrap) blocked. |
| emit_classes | index, remote_ir, replication_ir | other classes (per-class independent) | One class failing does not block other classes' diagnostics. Registry/bootstrap reference all classes → emit_project blocked. |
| emit_project | all above | nothing | Registry, binding loader, bootstrap, replica facades, stamp. |
| persist | emit_project | nothing | `storage::persist`. Fatal. |

M3 design consequence: collect-all = index collects per-file errors and keeps parsed files; remote_ir/replication_ir/schedule run independently and each may fail; emit_classes runs per class and collects per-class errors; emit_project runs only if everything above succeeded; persist runs only if zero errors.

### M0 numbers (measured, not from the review)
- `build_report_with_mode()`: starts at line 133 of crates/mint-core/src/build.rs, body is ~2029 lines (runs to end of file, 2162 lines total). build.rs = 2162 lines. codegen.rs = 4042 lines.
- Non-test `unwrap`/`expect` in `crates/*/src`: 186 (build.rs 22, codegen.rs 12, project_loader.rs 9, owned.rs 7, schedule.rs 7, ... full list in DECISIONS/M2 inventory). Integration tests under `tests/` are test code and excluded (vertical_slice.rs alone has 456).
- CI config (.github/workflows): **absent**.
- `mint schema` output includes the path as passed on the command line; snapshot must invoke with repo-relative paths.

## M1 Split build.rs into stages
- [x] M1.1 Stage modules under `crates/mint-core/src/build/`: `discover`, `validate` (`paths`, `replicated_writes`, `project`), `remote_ir`, `replication_ir` (`collect`, `commit`), `emit_classes`, `emit_project`, `persist`. Each takes `&mut BuildContext`, documents the fields it reads and writes, and returns `Result<()>` (diagnostics).
- [x] M1.2 One `RequireResolver` (root, config, target, rojo map loaded only when a require is needed) replaces every repeated `if let Some(rojo)` / Lune block (object, pool, maid, signal, scheduler, schedule, mint, binding, replication, builtins, registry, bootstrap, binding loader).
- [x] M1.3 `build_report_with_mode` is 36 lines: load config, MINT0603 warning, then ten stage calls. No inner closures, no boolean vectors (they are `BuildContext` fields written by `emit_classes`).
- [x] M1.4 codegen.rs split: **deferred** (see Deferred list). `compile_project` is one ~3170-line function; a feature split means restructuring its body, not moving code.
- [x] M1.5 Snapshot byte-identical (`scripts/check-snapshot.sh`: 25 projects, 133 schema files). 20 direct stage unit tests (`cargo test -p mint-core --lib build::`), at least two per stage, through a shared `build::test_support`. A normalized line diff of old `build.rs` against the new modules shows only line-wrapping differences and the require blocks replaced by `RequireResolver`.
- [x] M1.6 Gate green (`scripts/check-all.sh` exit 0, 10m36s); committed `9cefc7d`; pushed.

M1 note: the external-write scan (MINT1206/MINT1214) sat between `replication::collect` and `write_ir` in the old function. To keep "no IR file for a project that fails the scan", the replication stage is two calls (`collect`, `commit`) with `validate::replicated_writes` between them.

## M2 Panic audit
- [x] M2.1 Inventory: clippy (`unwrap_used`, `expect_used`, non-test targets) reported **105** sites at the start of M2 (86 `expect`, 19 `unwrap`); 7 `assert!`/`unreachable!` lines. Classified by category in `data/panic-allowlist.json`: bundled-data 20, serialization 15, path-prefix 11, validated-earlier 32, token-line 6, reparse 10, graph 6, local 4. One site (`mint map` argument parsing) was rewritten without an unwrap. The M0 figure of 186 was a text search that also counted test helpers.
- [x] M2.2 Input-dependent failures found by the new tests, each now a diagnostic with a catalog entry and a location fixture in `round3_diagnostic_matrix`: **MINT0003** (source not UTF-8; was an unlocated MINT0002) and **MINT0004** (more than 200 nested brackets/blocks or more than 4,000 tokens in one expression; was a stack overflow that aborted the process). Also fixed: `replication.ir.json` written relative to the working directory instead of the project root; quadratic tokenizer (1,000-field class: 17 s → 1.2 s in a debug build, spans identical).
- [x] M2.3 `#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]` in both crates. Kept sites use `.invariant("...")`; `data/panic-allowlist.json` + generated `docs/PANIC_ALLOWLIST.md` list all 104 sites and 7 assertions with reasons; `scripts/check-panic-allowlist.py --check` is in the gate. The CLI reports a panic as an internal compiler error (exit 3) and runs the compiler on a 256 MB stack.
- [x] M2.4 Malformed-project suite: `crates/mint-cli/tests/malformed_projects.rs`, 7 tests, about 200 cases through the real binary (empty, BOM-only, invalid UTF-8, CRLF mix, huge line, deep nesting, long chains, 77 unterminated/dangling constructs, duplicate and conflicting classes, odd layouts, bad `mint.config` and Rojo project files, symlinks, unreadable files, corrupt cache, bad CLI arguments). Each asserts exit code 0–2 and no panic; error cases also assert the code and that `out/` is empty. Mutation fuzzer `crates/mint-core/tests/robustness.rs`: 4,000 mutated builds over two seeds during the audit, no panic; 60 per gate run.
- [x] M2.5 Gate green (exit 0, 11m11s); committed; pushed.

## M3 Collect-all diagnostics
- [x] M3.1 Stages keep going (table "Errors: one build reports every independent error" in docs/ARCHITECTURE.md): `discover` reads every file; `project_loader::index_project` collects per file and per class per pass; remote IR, replication IR and validation all run; `emit_classes` compiles every class. Nothing is written when any error exists. Differences from the M0 table: the schedule is built inside `emit_classes`, so a schedule error is not combined with per-class code-generation errors; an index error stops the IR stages (they read the index), but body syntax errors are still reported.
- [x] M3.2 Cascade suppression (dropped, not marked): errors naming a class from a file that failed to load; later checks of a failed class and of classes that extend/compose it; the parser's recovery errors after the first in a body; later errors on the same non-empty span.
- [x] M3.3 `Diagnostics::normalized()`: exact duplicates removed, order (file, line, column, code); applied once in `build_report_with_mode`.
- [x] M3.4 Decision D130: always on, no flag. Documented in docs/ARCHITECTURE.md and docs/GETTING_STARTED.md.
- [x] M3.5 `crates/mint-cli/tests/collect_all.rs` (10 tests, real binary, exact error lists): 5 independent errors in 3 files in one run; fixing files one at a time removes exactly their errors; a class that fails to load is reported once (and the project builds once it is fixed); unreadable file; missing parent not repeated for children; one syntax mistake is one error; 3 classes failing in code generation; remote + replication + validation errors together; stable order; and the limit (an independent error in a dependent class appears on the next run). Each failing case asserts zero files under `out/`. Unit tests: 4 for `normalized`, 7 in `project_loader`. Fuzzer now mutates 1–3 files per round and checks order and no repeats: 1,200 rounds, no panic.
- [x] M3.6 Gate green (exit 0, 11m19s); committed; pushed.

## M4 Certainty and applicability
- [x] M4.1 `Certainty` (definite/probable/possible) and `Applicability` (machine_applicable/maybe_incorrect/none) in `mint_core::catalog`; `Diagnostic` gained `certainty`, `applicability`, `causes`, set from the catalog entry of its code. JSON schema version 2 (`{"schema_version": 2, "diagnostics": [...]}`), decision D131; the extension reads versions 1 and 2 and refuses a newer one.
- [x] M4.2 All 103 codes audited in `data/errors.json`: 88 definite, 12 probable, 3 possible (list in D131). The 15 non-definite codes lost their fix and gained a list of causes; the most visible is MINT0301, whose help no longer tells every author with a typing mistake to move the code into a `.luau` module. `docs/ERRORS.md` regenerated with certainty and reason per code.
- [x] M4.3 Rule tests: catalog (`a_fix_requires_definite_and_anything_else_lists_causes_without_instructions`, pinned audit list, imperative detection); per reported diagnostic (`every_catalog_code_obeys_the_honesty_rule_when_reported`, with a negative control that forges the forbidden combinations); every diagnostic of every failed fuzz build; JSON output in `vertical_slice`; the extension's rendering (a fix on a non-definite diagnostic is not shown).
- [x] M4.4 `mint explain <code>` prints `Certainty: <level>` with the reason, then either `Fix:` or the list of possible causes (3 tests).
- [x] M4.5 Gate green (exit 0, 12m41s); the per-code location fixtures pass unchanged; committed; pushed.

## M5 Lint registry and levels
- [x] M5.1 Registry `data/lints.json`: code, name, category, stage, default level, rationale. Eight lints, all of them warnings Mint already had (MINT0331, 0410, 0420, 0603, 0711, 1101, 1214, 1215). Eight categories; memory, syntax and project are empty.
- [x] M5.2 `type` category holds Mint-only lints; `analyzerFlags` forwards Luau flags to luau-lsp (tested with a recording analyzer, and run once against the real one on `examples/arena`). No lint invented.
- [x] M5.3 `mint.config`: `lints = relaxed|default|strict`, `lint.<name|code|category> = allow|warn|deny|forbid`; `forbid` not overridable (MINT0007); unknown name = MINT0005 with "did you mean"; inline `-- mint:allow(<lint>, "reason")` for a line or a function, reason required (MINT0006).
- [x] M5.4 `mint lints [project] [--message-format json]` lists every lint with its level in that project and the setting that decided it; `mint explain <code>` adds a `Lint:` section for lints.
- [x] M5.5 `docs/LINTS.md` is generated from the registry and test-checked; `docs/ERRORS.md` marks the lint codes from the same registry; `gen-errors.py` fails on a lint that is not in the catalog.
- [x] M5.6 Acceptance: `mint-core/tests/lints.rs` (13 tests, exact lists per level, per category, per preset, forbid, inline scopes with negative controls, unknown names with suggestions, cache independence), `mint-cli/tests/lints_cli.rs` (5 tests, real binary), 10 unit tests in `lints.rs`, 3 in `mint-cli/src/lints.rs`; fuzzer inserts directives and checks every warning is a registered lint (700 rounds, 0 failures).
- [x] M5.7 Gate green (exit 0, 13m16s); committed; pushed.

## M6 Rust-style rendering
- [x] M6.1 `mint_core::render`: `error[CODE]: message`, ` --> file:line:col`, source line with the marked text underlined, `:::` related locations with their own line, `= help` / `= note`. `mint check` draws luau-lsp findings on the `.mint` line through the source map with the same code. Colour only on a terminal; `NO_COLOR` off, `CLICOLOR_FORCE` on. ariadne removed (D133).
- [x] M6.2 A diagnostic that is not `definite` shows `= possible causes (Mint cannot tell which applies; check each):` and a list, never a help line (unit test, golden, and the M4 rule tests).
- [x] M6.3 `--message-format json`: schema version 2 from M4, plus `end_column`, `notes`, `lint`. The extension underlines `column..end_column`.
- [x] M6.4 Goldens in `crates/mint-cli/tests/golden/` (7 tests, real binary): definite + probable + possible in one run (human and JSON), a warning on a passing build, the M3 five-error project in one pass with the count line, a related location, tabs + CRLF + non-ASCII alignment, colour on/off, analyzer findings through the source map (human and JSON). 12 renderer unit tests.
- [x] M6.5 Gate green (exit 0, 13m26s; two gate scripts and one test that matched the old text format were updated); committed; pushed.

## M7 CI and property tests
- [x] M7.1 `.github/workflows/ci.yml`: fmt --check, clippy -D warnings, cargo test on `ubuntu-latest` and `windows-latest`; a second Linux job for the catalog checks and the extension tests. No artifacts, no cache (D134).
- [x] M7.2 `crates/mint-core/tests/generated_properties.rs`: whole projects written by a grammar; six properties (builds, re-parses, markers on the same line, source map returns line and column, second build writes nothing, same bytes in another directory) and a negative control. 24 projects per gate run (about 30 s); `MINT_PROP_CASES` / `MINT_PROP_SEED` for more. `robustness.rs` keeps the mutation fuzzer and the checked-in projects.
- [x] M7.3 Bugs found. By the generated projects: none in the compiler (580 projects in four passing runs with two seeds, while the generator grew); every build failure was a language rule the generator had broken (MINT0311, 0212, 0201, 0310, 0501). By the first CI runs: three defects in tests that made them fail or not compile on Windows (D134), fixed; the fixed tests are their own regression check on the Windows job. The compiler bugs found by fuzzing in this round are the M2 fixtures (MINT0003, MINT0004, the `replication.ir.json` path, the quadratic tokenizer).
- [x] M7.4 Workflow verified twice. Locally: its commands on a fresh `git clone` of the committed tree with no Rojo/Lune/luau-lsp on `PATH` (Rust 1.97.0): fmt, clippy, test (27 test binaries), catalog, allowlist all exit 0; `npm test` 45 passed. On GitHub (pull request 6, Rust 1.99.1): `Rust (ubuntu-latest)`, `Rust (windows-latest)` and `Catalog and extension` all pass.
- [x] M7.5 Gate green (`scripts/check-all.sh` exit 0, 13m11s; the property tests took 30 s of it); committed; pushed; pull request 6 open with all three CI jobs passing.

## Round 5 Deferred / simplified (agent fills in)

- **M6 renderer limits.** A range spanning several lines is underlined on its first line only; related locations are `file:line` strings, so they have no labelled span; cell widths come from a small table, not full Unicode data; no `--color` flag (D133).
- **M5 lint stages.** Every lint runs at `compile`; `save` and `post-compile` are accepted by the registry and unused. `mint schema` does not report lints (D132).
- **M5 luau-lsp findings have no lint level.** `Luau.*` diagnostics are outside the registry; `--deny-warnings` is the only switch for them (D132).
- **M5 unused inline `allow` is not reported**, and a directive is recognised by text, not by token (D132).
- **M4 `machine_applicable` is defined but unused.** No diagnostic carries a structured edit, so every fix is `maybe_incorrect` (for a person to apply) and a test rejects any catalog entry that claims more (D131).
- **M4 certainty is per code, not per call site.** A code reported from several places takes the certainty of its least certain one.
- **M3 cascade suppression is by name and by dependency, not by proof.** An error that names a class from a file that failed to load is dropped by matching the class name in the message text. A class that depends on a failed class is not checked further, so an independent error in it shows up one run later (D130).
- **M3 code generation reports one error per class** (the first failing function), plus all body syntax errors. A schedule error is not combined with per-class code-generation errors.
- **M2 indexing/slicing — inventoried by category, not per site, and not lint-enforced.** `clippy::indexing_slicing` flags several thousand sites. They are covered by the malformed-project suite and the mutation fuzzer instead of a list (D127).
- **M2 "validated-earlier" invariants (32 sites) — classified by reading plus fuzz evidence, not proven.** None was reached by about 200 malformed cases and 4,000 mutated builds.
- **M7 property tests use an in-repo seeded generator, not `proptest`** (crates.io is unreachable from the sandbox; D129). No shrinking: a failing case keeps its project on disk. Generated projects are shared-side classes only; sides, remotes, replication, Systems and components are covered by the checked-in projects (D134).
- **M7 CI does not run `scripts/check-all.sh`** (it needs Rojo, Lune and luau-lsp). CI covers fmt, clippy, cargo tests, catalog checks and extension tests (D134).
- **M7 CI runs without `--locked`.** The committed `Cargo.lock` lacks three optional, never-built packages (`borsh`, `bytes`, `cfg_aliases`) because the sandbox resolves from a vendor tree without them; `cargo clippy --locked` therefore fails against crates.io. To fix: on a machine with crates.io access run `cargo metadata` once and commit `Cargo.lock`, then stop the sandbox bootstrap from dropping those entries (D134).
- **M7 Windows coverage is the Rust tests only.** Six tests that need a shell-script stand-in for an analyzer or symlinks are `#[cfg(unix)]`. `mint check` with a real luau-lsp, `--watch`, and the Bash gate have not run on Windows.
- **M1.4 codegen.rs split by feature — deferred.** `compile_project` (crates/mint-core/src/codegen.rs) is a single ~3170-line function whose features share dozens of local variables and one output buffer. Splitting it by feature is a restructuring of the function body, not a move, and the plan allows the split only "if it can be done without behavior change". The snapshot oracle now exists, so a later round can do it stage by stage against the oracle.

---

# Final closeout

**Resume:** Mint closed for now; next work only when a real game hurts. The arena remains a systems test bed, not a finished playable game. The owner decided no further Round 4 Studio testing; the S61–S64, PLAY and legacy-S58 recipe is optional and UNRUN. Actual Round 4 Studio data is recorded in `docs/STUDIO_TODO.md`.

## Verification
- Studio verified in Rounds 1–3: see the dated probe results in `docs/STUDIO_TODO.md` (including Round 1 S01–S24 except S25, replication S26–S38, and Round 3 owner observations). Round 4: Windows Studio 0.745.0.7451137; debug/two clients, then release/one client. S57, S52, S54 and S54-SHUTDOWN passed. S51 (`replicas=1 views=3`), S58I (`views=1`) and S58 (`views=41`) failed only because all-view counting was used; task A fixed it, not rerun in Studio.
- Round 4 release S58: idle 5.016 ms; loaded 5.079 ms (ratio 1.013); server 805 frames, avg 5.10 ms, ops_s 155.94, est_bytes_s 6237, flush_us_s 159.59; client apply_us_s 495. This is 40 synthetic enemies, short window, one machine—not a budget. Human play showed Lobby→Playing→Lost within seconds (bounded loss by design, ~1.2 s); a quick restart hit the configured rate limit.
- **Headless only:** everything else in Rounds 3–4, including arena match logic, S61–S64, generated-module gameplay, and local hit/leave/rejoin checks. These do not establish Studio or true-network behavior. The final `scripts/check-all.sh` passed once after closeout edits (exit 0).
- **Never verified in Studio:** server kick; Shutdown handler longer than `shutdownTimeout`; `Destroying` on disconnect; LocalScript cleanup on destroy; S25, S49, S50; same-player rejoin (Studio creates a new Player for each added client).
- **Open question:** the owner reported a late-joining Studio client saw only its own player objects. Headless results did not confirm the global/local visibility intent; check only if it matters in a real game.

## Backlog (only when a real game hurts)
D109–D119 language limits; interest filtering; buffer backend; unreliable replication; persistence plugin; UI via an existing library; Entity; release process (semver, binaries).
# Round 12 — plugin documentation and honest ease-of-use test

**Branch:** `arena/28f21da6-mint` (same as Round 11). PR #2 holds this round as well.
Do not merge when done: stop when CI is green and report. Owner merges with a merge commit only.

Plan: `docs/MINT_ROUND12_PLAN.md`. Rules: docs round — no changes to compiler, CLI,
runtime or built-in plugin behaviour; bugs found go to `docs/PLUGIN_UX_FINDINGS.md` +
DECISIONS, never fixes. Every `.mint` block in the new pages must compile in the docs
harness; every `plugin.config` block is exercised by a gate check (M3). Thai pages are
`reviewed: false`.

## M0 Spike (this section)
- [x] Toolchain: `tools/` ready (luau-lsp 1.70.1, rojo 7.7.0, lune 0.10.5); `mint` 0.1.0 built from this branch in `/tmp/mint-target`.
- [x] Resolution and discovery (§1 of `docs/PLUGIN_SPIKE.md`); descriptor keys (§2); annotation attachment and nothing-emitted (§3); `adds.field` (§4); `provides` emission, side rules, markers, laziness, class-name shadow footgun (§5); hooks and order (§6); template language (§7); built-ins beyond descriptors (§8); routes to plain Luau / Wally-style trees (§9); full error matrix S01–S15 + follow-ups (§10).
- [x] `docs/PLUGIN_SPIKE.md` written; facts recorded in DECISIONS (D182).
- [ ] Committed and pushed.

# Round 13 — package support (Wally first, replaceable) and `mint setup`

Plan: `docs/MINT_ROUND13_PLAN.md`. Spike: `docs/PACKAGES_SPIKE.md` (governs; wins on contradiction, logged). Owner decisions: D183. Branch `arena/4281b7ae-mint`; PR #3 stays open; never merge; the owner re-runs the gate and merges with a merge commit.

## M1 Fixtures and characterization tests — DONE (commit 849f640)
- [x] Two fixtures under `tests/fixtures/packages/` (`wally-project/`, `manual-project/`), hand-made from the Wally documentation and installer source (never executed; see the fixture README for labels). `mint-packages.json` goldens; `wally.lock`; both projects build through `build_report_with_mode` in `crates/mint-core/tests/packages_fixture.rs` (8/8 green).
- [x] Fixture match diagnostics recorded as they behave today (`service {` → MINT0102); deliberate Round 13 changes (the `package` keyword, block form) marked for the milestone that lands them.

## M2 Package model, mapping file and sync — DONE (commit pending; gate below)
- [x] Boundary and entry model (plan §2.1–2.2, D183): `crates/mint-core/src/packages/{mapping,toml,source,sync}.rs`. The compiler-side readers see only the mapping file; only `mint packages sync` (M4) talks to a manager, through `PackageSource` (name, manifest name, `detect`, `dependencies`, `link_path`). Wally is one implementation; a tiny second manager (`FancyManager`, `fancyman.txt`) in `crates/mint-core/tests/packages_swap.rs` proves the swap with zero changes outside the adapter.
- [x] `mint-packages.json`: strict reader (located errors; duplicate aliases found by a raw-text scan because JSON objects cannot represent them; unknown keys named; validation of `$path` — relative, inside the project root, non-empty; `source` manual vs manager; `from` required for manager entries, forbidden for manual ones; realm `shared|server`; `dev: true` only for manager entries). Writer renders the canonical form (sorted keys, 2-space indent, trailing newline) and writes atomically (temp + rename in the project root).
- [x] `wally.toml`: strict, hand-written reader scoped to `[dependencies]`/`[server-dependencies]`/`[dev-dependencies]` plus `[package]` `name`/`version`/`registry`/`realm`; recognised-and-ignored `[package]` keys (`authors = ["…"]`, `private = true`, …) so documented manifests do not fail for no reason; `[place]` accepted and ignored; every other construct is a located MINT1607, never a silent skip; nothing executed while reading.
- [x] Sync engine (`plan_sync`): adds only; developer renames/re-paths recognised via `from` and kept; stale manager entries reported and kept unless `--remove-stale`; manual entries never touched, never removed; clashes (service name, another source's entry, a manual entry at the alias) are reported, never overwritten. `changed` drives `--check` (M4). Tests cover every row of the spike's §2.4 table (1–6, plus 10's load-time checks).
- [x] Diagnostics for the mapping file: MINT1601 (file unreadable/invalid — definite), MINT1602 (`$path` does not exist — **probable**, three possible causes, no fix), MINT1603 (alias is a Roblox service name — definite, via the crate's single `sides::is_service` list), MINT1604 (alias is a class name — definite; `validate_class_clash` takes the class list at the call site; wired into the build in M3 and `mint packages` in M4), MINT1607 (`wally.toml` unreadable/unsupported construct — definite). MINT1605/MINT1606 are **not** in the catalog yet: they have no emission point until M3, and the catalog is kept honest (every code emitted somewhere or not advertised); they return in M3.
- [x] `catalog::tests::the_audit_result_is_pinned` updated for MINT1602; matrix coverage (`round3_diagnostic_matrix`) now exercises code/line/column fixtures for all five codes; `ERRORS.md` and the site's generated errors page regenerated.
- [x] No panics on malformed input; clippy `-D warnings` clean; panic allowlist unchanged (105 invariant sites, 8 assertions); `cargo fmt` clean.
- [x] The full workspace test suite is green on this branch apart from the new-code fixes already applied (`the_audit_result_is_pinned`, matrix fixtures); packages tests: mapping 20, toml 17, sync 11, source 1, integration swap 2.
- [ ] **Gate:** `bash scripts/check-all.sh` on the combined M1+M2 head, run before the M2 commit (never green-recorded; the run that exists is the combined M1+M2+M3 record in the M3 section below); the earlier run in this session was on the M1 tree and died at `zed_check.py` — the tree-sitter Python binding was missing in the sandbox; `bash scripts/setup-zed-tools.sh` installed it (0.27.0; 19/19 Zed checks pass, 1 SKIP: the 0.25.10 parser regeneration, expected in this sandbox). Result recorded after the run.
- **Skipped for now:** MINT1605/MINT1606 emission (M3); `mint packages`/`mint packages sync` commands and help-table entries (M4); stale-entry behaviour with a real manager (nothing was executed against Wally; binary and registry unreachable from this sandbox — see spike P1).

## Round 13 follow-up, item 1 (2026-12-02): MINT0602 names the remedy — the owner's Wally report

Failing-first regression added, confirmed before the fix: a fresh `mint init` project with a hand-made Wally layout (`Packages/Promise.lua` root link + `Packages/_Index/evaera_promise@2.0.1/promise/init.luau`), `mint packages sync` having written `mint-packages.json`, one class declaring `package Promise` — `mint check` failed with `error[MINT0602]: …/Packages/Promise.lua is not mapped by the Rojo project` and the generic "map each output side" help. The new test (`crates/mint-cli/tests/packages_rojo_mapping.rs`, `#[ignore]` like the other real-tool tests; runs in `scripts/check-all.sh` with real rojo + luau-lsp) asserts the remedy now printed and that `mint check` passes once the mapping is in place.

What landed (D188): when the unmapped file is under a folder Wally creates (found by the shallowest matching path component), the `help` line prints the exact JSON fragment for that folder and its default parent (`Packages` → `ReplicatedStorage`, `ServerPackages` → `ServerScriptService`, `DevPackages` → `ReplicatedStorage` with a dev parenthetical), the `$path` relative to the configured project file's directory (`../Packages` verified against real rojo 7.7.0 — `rojo sourcemap` emits the correct map for it), the configured project file, and the command that offers to write the mapping (`mint packages sync`). The Rojo project is never edited by the build. Shared detection in `crates/mint-core/src/packages/wally.rs` (folder list, relative `$path`, coverage rule — an existing `$path` equal to or a prefix of the realm folder counts as mapped); `rojo.rs` uses it for the diagnostic, `mint doctor` prints one `note:` line naming the unmapped folders (never an error; exit-code contract unchanged), and the read-only `mint packages` reports the same gap with the snippet and a pointer to sync (its exit code is unchanged; it never prompts and never writes). `data/errors.json`, `docs/ERRORS.md` (regenerated) and the site's errors reference carry the extended MINT0602 fix text; code count unchanged (134). New CLI-level tests: `mint packages` prints the gap with the exact snippet and goes quiet once mapped; `mint doctor` prints exactly one line. The generic help is unchanged for every other unmapped path.

**Full gate green on this tree after `cargo fmt`** (the first run stopped at `cargo fmt --check`; the code is unchanged since `cargo fmt --all`). CI on the branch is the record.

## Round 13 follow-up, item 2 (2026-12-02): interactive `mint init`

Owner's ask: questions, a registry-driven manager list, a `wally init` attempt with a timeout, a placeholder `wally.toml` fallback, and the Rojo mapping for the chosen Wally folders — verified with rojo.

What landed (D189): at a terminal `mint init` asks which package manager to use — the menu *is* the package-source registry (`supported_sources()`), one entry per manager plus `none` (Enter, the default) — and, when Wally is chosen, which realm folders to map in the fresh `default.project.json` (Packages → replicated, default yes; ServerPackages → ServerScriptService, default yes; DevPackages → dev tooling, default no). All questions come before anything is created; invalid answers re-ask at most three times, then the invocation aborts with nothing created; EOF aborts the same way (exit 2, D180 untouched). Non-interactive invocations are byte-for-byte the old behaviour; `--help`, exit codes and the classic layout are unchanged (pinned by tests, including a byte-for-byte `default.project.json`). The only external program `mint init` may start is `wally init`, under a 15 s timeout; when it cannot run or fails without producing a manifest, a placeholder `wally.toml` is written (Wally's own pre-substitution default; the output names the two keys to edit and says to run `wally install`). A manifest Wally produced is never overwritten. Each mapped folder is created with a `.gitkeep` so the mapped `$path` exists before the first `wally install` and on fresh clones — real rojo 7.7.0 fails on a missing `$path` folder, which is why creating the folder is part of the offer, not an afterthought. No existing file is ever edited.

Verification this session: `cargo test -p mint-cli --bin mint scaffold` (13 tests, all green: classic layout byte-identity, bounded re-asks, EOF cancel leaves the directory untouched, placeholder fallback with a missing and with a sleeping fake wally, full-mapping choice, timeout); a pseudo-terminal run (`script -qec`) end-to-end: container 2 → wally chosen, placeholder written, all three folders mapped, `mint build`, `rojo sourcemap` shows the full DataModel map, `mint check` → "Mint check passed." (exit 0); the same flow with a fake `wally` first on PATH prints `wally init wrote wally.toml.`; non-interactive run prints exactly `Initialized Mint project in <path>\n` and nothing on stderr. `site/data/reference.json` prose for `init` describes the interactive path; the CLI reference is regenerated. The full gate (`scripts/check-all.sh`) passed with exit 0 on this tree (re-run after a split mistake; the run recorded is `/tmp/gate-item2d.log`). The `windows-latest` job for the items 0+1 commit (00594c4) failed on the packages fixture with the fixture-scratch nanos collision fixed in ce576cc; no CI checks have been reported on the PR since.

## Round 13 follow-up, item 3 (2026-12-02): `mint packages sync` offers to write the Rojo mapping

Owner's ask: when the Wally realm folders on disk are not mapped in the configured Rojo project (the gaps `mint check` reports as MINT0602, `mint doctor` prints, and `mint packages` catalogues), the sync command should offer to write the mapping into the project file — after an explicit yes — instead of leaving the developer to hand-edit JSON.

What landed (D190): after a successful `mint packages sync` — never under `--check`, never on a conflict or error, and only at a terminal — the command asks one realm question per unmapped realm folder (`Map '<folder>' as which realm? (shared = ReplicatedStorage, server = ServerScriptService) [<default>]`; `server` for `ServerPackages`, `shared` otherwise; invalid answers re-ask at most three times; EOF cancels), shows the exact member lines it would add, and asks once (`Write these changes? [y/N]`, default No). Only a yes writes. The edit is textual, not a re-serialize: a strict-JSON walker locates the object at `tree.<parent>` and inserts the members at byte offsets, so the developer's key order and formatting are preserved exactly; single-line objects keep one-line members, multi-line objects get the member on its own line at the closing brace's indent. Duplicate member names in the target object refuse the edit; a project file whose `tree` lacks the parent instance refuses it too (no structure is invented — the snippet is printed instead). The composed text is re-parsed as JSON before anything is written, and the write is atomic (temp file + rename, the `Mapping::write` shape). There is deliberately no client realm: the package mapping is `shared`/`server`, Wally has none, and `data/sides.json` verifies no client-only container. The offer is a courtesy, never a gate: in a script (stdin not a terminal), under `--check`, or on any failure the output and exit code are exactly the old ones, and the copy-paste snippet is printed instead.

Verification this session: `cargo test -p mint-cli --bin mint rojo_edit` (22 tests: span location incl. escaped and astral keys, lone-surrogate rejection, CRLF line-ending preservation, both empty-object spellings, single- and multi-line insertion, two folders in one file, duplicate/missing-parent refusals, decline leaves the file byte-for-byte, EOF cancel, non-default realm choice, temp-file cleanup); a pseudo-terminal run (`script -qec`) end-to-end: yes-writes both mappings, decline leaves the file byte-for-byte and prints the snippet, EOF cancels, `--check` never prompts, the no-manifest early return also offers; then `mint check` → "Mint check passed.", `mint build` → 13 file(s), and real rojo 7.7.0 `rojo build` → `place.rbxl` with the offer-written mapping in place. `site/data/reference.json` prose for `packages sync` describes the offer; the CLI reference is regenerated. The full gate (`scripts/check-all.sh`) passed with exit 0 on this tree (`/tmp/gate-item3.log`). No CI checks have been reported on the PR since the 00594c4 failure; the fixture-scratch fix is in ce576cc.

## Round 13 follow-up, status table (2026-12-02, written before the remaining items; refreshed at the end)

| Item | State | Commit | Proof |
|---|---|---|---|
| 0 — gate never uses a PATH `mint` | done | 00594c4 | `scripts/check-mint-bin.sh` wired into `check-all.sh`; ran in the item-3 gate log (`ok`); full gate EXIT=0 |
| 1 — MINT0602 names the remedy; doctor and `mint packages` report it | done | 00594c4 | `packages_rojo_mapping.rs` (failing-first regression; 2 tests ok in `check-all.sh` with real rojo); CLI tests in `packages_cli.rs`/`setup_cli.rs`; full gate EXIT=0 |
| 2 — interactive `mint init` | done | 004d538 | gate `/tmp/gate-item2d.log` EXIT=0; 13 scaffold tests; pseudo-TTY end-to-end |
| 3 — `mint packages sync` offers the Rojo mapping | done, then narrowed (D191) | 749ad19 + this commit | gate `/tmp/gate-item3.log` EXIT=0; 22 rojo_edit tests; pseudo-TTY yes/decline/cancel; D191: offer only when there is something to map (entries or manifest dependencies) |
| Rojo pin tolerance for `mint doctor` and `mint setup` (same major, second number within 3, rojo only) | not done | — | no implementation yet (`version_matches_pin` is exact-match; doctor errors on Rojo 7.7.0) |
| 4 — completion of declaration names for `package` and `service` | not done | — | no implementation yet (`complete.rs` offers service names only in the one-name form, never package aliases, never inside `{ }` blocks) |
| CI on this branch for 004d538..f3547d6 | unknown — no checks reported | — | `gh run list` shows no runs after the 00594c4 failure (16:14Z); see closeout for the investigation |
| PR #3 title and body | not updated | — | `gh pr edit` fails on a GraphQL projectCards deprecation; REST attempt pending |

Notes: "done" means landed on this branch with a green local full gate; it does not mean CI ran. CI for the only post-`ea2284f` run that reported (00594c4) failed on `Rust (windows-latest)`; the fixture-scratch fix (create-based uniqueness) is in ce576cc, and no CI result exists yet for 004d538…f3547d6.

## Round 13 follow-up: Rojo pin tolerance for `mint doctor` and `mint setup` (2026-12-02)

What landed (D192): for `rojo` only, `mint doctor` and `mint setup` accept the same major with the second number within 3 of the pin's (`7.7.1` accepts `7.4.x` through `7.10.x`; the patch number does not matter; the first dotted numeric token decides, so a build suffix does not change the verdict). `luau-lsp` stays exact. One shared function (`version_matches_tool_pin` in `tools.rs`) backs both commands; the setup note and the doctor error name the window instead of implying strict equality; the pin expectation text is shared (`pin_expectation`). Tests: unit boundaries and rejects in `setup.rs` (`rojo_tolerance_is_same_major_and_second_number_within_3`), the doctor end-to-end (`vertical_slice.rs`: 7.7.0 accepted, 7.3.0 fails the pin), the setup fake-tool tests (7.3.0 prints the note, 7.7.0 prints none). `site/data/reference.json` prose for `doctor` and `setup` states the window; the CLI reference is regenerated.
## Round 13 follow-up, item 4 (2026-12-02): declaration-name completion for `package` and `service`, both forms

Owner's ask: complete the names a `service`/`package` declaration may take — package aliases from `mint-packages.json` and the service names the compiler accepts — in the one-name form and on every line inside `service { ... }` / `package { ... }` blocks (first line, after a comma, a blank line), excluding names already declared.

What landed (D193): the engine offers Roblox services of the class's side (the `data/sides.json` list) and the aliases of `mint-packages.json` (the server realm only to a server class, MINT1606). Both declaration forms are covered: the one-line comma form and every line inside a block — first line, blank line, after a comma (directly or with a space), and the opening line when it carries the first names (`package { Promise, |`); the closing brace is not a name position. A name declared anywhere in the file — on the line, on another line, in an earlier block — is never offered again (the compiler rejects a duplicate, MINT0101). Several `service`/`package` declarations in one class are legal, so the pre-existing "only before the first declaration" guard on the one-line `service` arm was lifted for both arms (the only behaviour widening on previously-working input, called out in D193). A `,` or `{` before the cursor no longer counts as glued, so `service A,|` and `service { |` offer. Aliases arrive through `Request::packages` (`PackageAlias { alias, server }`), filled by the LSP boundary from `Mapping::load` (a mapping that does not load yields no aliases — the build is where a broken mapping is reported; the engine never reads the file). The new `ItemKind::Package` maps to LSP `Module` (9), shared with components; the detail is `package (shared)` / `package (server)`. Two documented non-goals (D193): an alias equal to a class name is the project-wide MINT1604 the build reports — completion does not hide it; an alias that is not a valid identifier cannot exist (the strict reader).

Verification: `cargo test -p mint-core --lib complete` (14 tests: one-name form and blocks, every position kind, exclusion rules, invalid-name lines, side filtering, mint-packages absent), `cargo test -p mint-core --test complete_properties` (the accept-and-compile sweep — the property project now carries a clash-free mapping with two shared aliases and real package modules, so every offered alias is accepted and compiled at every `package ` position; `ItemKind::Package` in the sweep and in the not-empty lists), `cargo test -p mint-core --test complete_probe` (9), `cargo test -p mint-cli --test lsp_completion` (12, including byte-level `packages_and_declaration_blocks` with the stand-in luau-lsp: lists, kinds, details, both forms, both sides) and `clippy --workspace --all-targets -D warnings` green. `mint lsp` stdout protocol unchanged. The full gate (`scripts/check-all.sh`) passed with exit 0 on this tree (`/tmp/gate-item4.log`).
## Round 13 follow-up, closeout (2026-12-02)

**Status table (refreshed; supersedes the stale rows above).**

| Item | State | Commit | Proof |
|---|---|---|---|
| 0 — gate never uses a PATH `mint` | done | 00594c4 | gate `/tmp/gate-item3.log` (and every later gate); `check-mint-bin.sh` wired into `check-all.sh` |
| 1 — MINT0602 names the remedy; doctor and `mint packages` report it | done | 00594c4 | `packages_rojo_mapping.rs` (failing-first regression); gate EXIT=0 (`/tmp/gate-item3.log`) |
| 2 — interactive `mint init` | done | 004d538 | gate `/tmp/gate-item2d.log` EXIT=0; pseudo-TTY end-to-end |
| 3 — `mint packages sync` offers the Rojo mapping | done, narrowed (D191) | 749ad19 (+04d799e) | gate `/tmp/gate-item3.log` EXIT=0; D191 offer-only-when-something-to-map; gate `/tmp/gate-d191.log` EXIT=0 |
| 4 — completion of declaration names for `package` and `service` | done (D193) | d6de4ad | gate `/tmp/gate-item4.log` EXIT=0; accept-and-compile sweep extended with a mapping; `lsp_completion.rs::packages_and_declaration_blocks` |
| Rojo pin tolerance (same major, second number within 3; rojo only; D192) | done | 8f2a503 | gate `/tmp/gate-rojo-pin.log` EXIT=0; `vertical_slice.rs`/`setup_cli.rs`/unit tests |
| CI on this branch | real state known | — | `f3547d6` 5/5 green (run 46939284166); `868053f` 5/5 green (run 46949638171); `8f2a503` and `d6de4ad` — ubuntu/Catalog/Docs/Zed green, `Rust (windows-latest)` red on `strict_luaurc`/`watch_brings_the_file_back_on_the_next_rebuild` only — the accepted Windows red job for this round (run annotations, `strict_luaurc.rs:212`), not a new failure; job logs unreachable from the sandbox |
| PR #3 title and body | applied | — | REST `PATCH pulls/3` (GraphQL is dead — `repository.pullRequest.projectCards` deprecation); title and body now name Rounds 11–13, D180–D193 and the real CI state; `mergeable: true` |

**Per-item changes.** Items 0–4 in the sections above; commits: `00594c4` (items 0+1), `ce576cc` (fixture scratch), `004d538` (item 2), `749ad19` (item 3), `04d799e` (D191), `868053f` (status table), `8f2a503` (D192), `d6de4ad` (D193). All pushed; nothing merged. D192 also added the shared `pin_expectation`; D193 lifted the one-line `service`'s "first declaration only" guard for both arms and made `,`/`{` non-glued for lists — both called out in their DECISIONS entries as the only behaviour widings on previously-working input.

**Unverified items.** (1) Real Wally end-to-end (registry, binary, install semantics) — hand-made fixtures only; the owner's check R13-02. (2) The Rojo pin window's compatibility claim — owner's number (D192), not a researched bound. (3) Declaration-name completion in a real editor session with real luau-lsp behind it — not run; the gate and the LSP protocol tests cover the engine and the wire shape. (4) The alias-vs-class-name MINT1604 case is a project error completion deliberately does not hide (D193); the property project uses a clash-free mapping. (5) Windows CI is red on the accepted job only; the job flipped green on `868053f` with no changes near that test — flaky there. (6) `mint doctor`/`mint setup` Rojo window on the owner's machine (fallback vs pinned tools) — the owner's number, owner's machine.

**Owner checks remaining (the plan's §6, `docs/MINT_ROUND13_PLAN.md`):** (1) `bash scripts/check-all.sh` on your machine, then `cargo install --path crates/mint-cli --locked`. (2) Real Wally: throwaway project, add a real package, Wally's install, `mint packages sync`, `mint packages`, `mint build`, Rojo sync, Studio run — report the package tried. (3) Mapping edits survive `wally install` + `mint packages sync`; hand-made package the same way. (3a) Block form for several `service` names and packages in one class plus the old one-name form; Zed highlighting and indentation inside the braces. (4) Negative cases: unknown package, two sources one alias, missing-on-disk package named as "possible". (5) Server-only package from client code gives the realm error. (6) Zed with real luau-lsp: hover and completion on a package member. (7) `mint setup` on your machine; `env PATH=/usr/bin:/bin mint setup` simulated missing tool; `env NO_COLOR=1 mint setup | cat -v` shows no escapes. (8) Zed still starts `mint lsp` and highlights the declaration form. New for this batch, same shape: `mint doctor` and `mint setup` on a Rojo outside the tolerance window (names the window) vs inside; and the completion menu in Zed for both forms of `service`/`package` (aliases from `mint-packages.json`, services for the side, no duplicate of what the file declares).

**PR #3.** Title and body updated via REST (GraphQL `projectCards` deprecation still in effect). The body names the real CI state and the verification boundary. Merge is the owner's; the branch stays open.

**Item order executed:** items 0, 1, 2, 3 (+ D191), Rojo pin tolerance (D192), item 4 (D193) — in the order given. Every item was gated to `/tmp/gate-*.log` with EXIT=0 before commit, and pushed immediately after.

# Round 15 — Language ergonomics, multi-error diagnostics, Luau type/module integration, completion outside functions, and Zed experience (`docs/MINT_ROUND15_PLAN.md`)

## R15 M0 Reproduce and classify (no fixes yet)
- [x] M0.1 Reproduce Observations 1–6 and Caution 8 against real `mint`, `luau-lsp 1.70.1`, and `rojo 7.7.0`.
- [x] M0.2 Record exact commands, LSP sequences, outputs, and classifications in `docs/ROUND15_FINDINGS.md` (with owner check `R15-06` for the external Zed Luau extension popup).
- [x] M0.3 Add automated red-first reproduction tests (`crates/mint-cli/tests/round15_red.rs`, `crates/mint-cli/tests/round15_real.rs`) verified to fail for the expected reasons before fixes begin.
- [x] M0.4 Pass `bash scripts/check-all.sh` (`EXIT=0`), commit M0, push, and open the Round 15 PR into `main`.

## R15 M1 Multi-line constructs everywhere Luau allows them
- [x] M1.1 Measure ground-truth Luau acceptance (`luau-lsp analyze`) vs Mint before/after across all multi-line constructs and Mint Luau-text positions, recorded in `docs/ROUND15_SYNTAX.md` (`S01`–`S25`, `N01`–`N04`, `E01`–`E04`).
- [x] M1.2 Delimiter/string/comment-aware multi-line scanning across `skeleton.rs`, `parser.rs`, `plugins/mod.rs`, `data_file.rs`, `interface_file.rs`, `salvage.rs`, `project_loader.rs`, and `codegen.rs` (`codegen/system.rs`, `codegen/component.rs`) with **line-preserving** generated Luau (`EditBuilder` + `__mint_*` aliases, `D205`) so source maps and runtime tracebacks keep exact line numbers.
- [x] M1.3 Genuine syntax errors (unclosed brace/paren) emit one clear, accurately placed error with no follow-up cascade (`m1_e01_e04_*`); owner's `numebr` typo reports only the Luau typo diagnostic at line 4 with zero `generated: true` duplicates (`obs1_owner_numebr_typo_reports_only_luau_typo_not_mint0102`, `m1_real_misspelled_types_report_exact_line_without_generated_duplicates`).
- [x] M1.4 Un-ignore M1 red tests, add tests covering every `ROUND15_SYNTAX.md` table row, record `D205` in `docs/DECISIONS.md`, and pass `scripts/check-all.sh`.

## R15 M2 Show every independent error at once
- [x] M2.1 Intra-file declaration-boundary recovery in `skeleton.rs`, `parser.rs`, `data_file.rs`, and `interface_file.rs` (one mistake = one error; explicit stop-early cases recorded in `docs/ROUND15_FINDINGS.md` and `D206`).
- [x] M2.2 Intra-file semantic/codegen error collection across `project_loader.rs`, `codegen.rs`, `codegen/system.rs`, and `codegen/component.rs` so multiple independent header/field/signature/body errors in one file surface in a single pass of `mint check` and `mint lsp` without false `MINT0320` cascades on partially-parsed classes (`D206`).
- [x] M2.3 Ensure the `type-checking-paused` notice anchors on the first non-empty line (never hidden on a blank line 1), explicitly states that Luau type checking is paused and why (`[CODE] MESSAGE`), and attaches `relatedInformation` links when supported by the client.
- [x] M2.4 Un-ignore `obs2_*`, add multi-error LSP + `mint check --message-format json` tests (`m2_single_file_mixed_*`, `m2_semantic_only_*`, `m2_struct_and_interface_*`, `m2_lsp_paused_notice_*`), record `D206` in `docs/DECISIONS.md`, and pass `scripts/check-all.sh`.

## R15 M3 Mint-native diagnostics, routed Luau diagnostics, and `luauDiagnostics` setting
- [x] M3.1 Fast Mint-native checks on unsaved text without a build for what Mint knows with certainty (`definite`/`probable`/`possible`), recording implemented vs left-out candidates in `docs/DECISIONS.md` (`D207`: closed-world `Enum.<Variant>`, `Struct.<Member>`, `System.<Member>`, `Class.<Member>`, `self.<member>`/`self:<Method>()`, and direct `game:GetService("<Literal>")` via `MINT0320`, with full lexical/member shadowing and completion-probe `MARKER` exemption).
- [x] M3.2 Label `luau-lsp` diagnostics with `source` (`"luau-lsp"`) and route delivery via `luauDiagnostics` (`"on-save"` default with `saved_hash` dirty tracking, `"live"`, `"build-only"`) in `initializationOptions`; validate invalid values cleanly via warning + trace fallback without crashing (`D207`).
- [x] M3.3 Narrow false-positive filter for proven translation artefacts (`extends System` unused `className` alias prologue `Luau.LocalUnused`, `Observation 4`), logged to the trace file when fired, documented in the false-positive filter table in `docs/LSP.md`, and tested alongside near-misses (`round15_red.rs::m3_false_positive_filter_*` and `round15_real.rs::obs4_*`).
- [x] M3.4 Document `luauDiagnostics` and filter rules in `docs/LSP.md`, `docs/ZED.md`, and `site/pages/reference/lsp.md` (`site_gen.py`), and pass `scripts/check-all.sh`.

## R15 M4 Types for classes
- [x] M4.1 Line-preserving `export type <ClassName>` (plus `<file_stem>` alias and self-scope binding when `className != file_stem`) for classes and components (`codegen.rs`, `codegen/component.rs`), and Rojo/Lune `init.mint` module-node path resolution + collision validation (`rojo.rs`, `build/mod.rs`, `build/validate.rs`, `D208`).
- [x] M4.2 Verified with real `luau-lsp 1.70.1`, `rojo 7.7.0`, and `lune 0.11.1` under `--!strict`: misspelled members caught on instances and typed parameters/fields (`Caution 8`), hover shows real class type (`NClass`), zero `Unknown global 'script'` or `Unknown type`, and Lune runtime execution passes (`obs5_*`, `m4_real_*`).
- [x] M4.3 Existing 34 snapshot projects / 162 `.mint` files verified byte-identical (`check-snapshot.sh`), full `round15_real` suite wired into `scripts/check-all.sh`, `D208` recorded in `docs/DECISIONS.md`, and `scripts/check-all.sh` passed.

## R15 M5 The sourcemap popup
- [x] M5.1 Confirm `mint lsp` sourcemap startup/path/timing/cwd cannot trigger `RobloxLanguageServer.cpp`'s popup, harden `Preparer::prepare` with atomic temp+rename writes (`D209`), and add regression coverage (`round15_red::m5_*`, `round15_real::m5_real_*`).
- [x] M5.2 Document the external Zed Luau extension root cause, exact symptom, and Zed settings/steps that prevent it in `docs/ZED.md`, `docs/LSP.md`, and `site/pages/guide/editor.md` (+ Thai mirror `site/pages/th/guide/editor.md`, `reviewed: false`), paired with owner check `R15-06`.
- [x] M5.3 Pass `scripts/check-all.sh`.

## R15 M6 Completion outside functions
- [x] M6.1 Type-annotation completion after `var name:`, `requires var name:`, parameter/return types (including mid-line before `)`/`,`), `type`/`export type` declarations, body `local name:`, and flat `A | ` unions (`ItemKind::Type` mapped to `TYPE_PARAMETER`), offering Luau built-ins (`10`), file-local `type` aliases, visible Mint project types, wire-serializable types on `@replicated`/`@remote` (`Player` first on server remotes), and `907` bare Roblox types deterministically generated in `data/roblox-types.json` by intersecting `spikes/roblox/API-Dump.json` with `spikes/analyze/globalTypes.d.luau` (`D210`).
- [x] M6.2 Verified every offered item compiles in place across `49` line beginnings and `5,715` compiled projects (`complete_properties.rs`, `0` failures), suppressed body-probe triggers on `local`/`const`/`for` header lines (`complete/probe.rs`), never offered duplicate/colliding declarations, inserted only bare names, and passed `round15_red::{obs3_*,m6_*}` + `lsp_completion.rs` with zero changes to `mint lsp` start-up.
- [x] M6.3 Documented new completion contexts and bare-type scope in `docs/LSP.md`, `docs/ZED.md` (with owner check `R15-07`), and `site/pages/guide/editor.md` (+ Thai mirror `site/pages/th/guide/editor.md`, `reviewed: false`), and passed `scripts/check-all.sh`.

## R15 M7 Direction document (`docs/LSP_DIRECTION.md`)
- [x] M7.1 Wrote concise, evidence-backed `docs/LSP_DIRECTION.md` (`D211`) comparing (a) relying on live `luau-lsp`, (b) Mint-native checks & completion + routed `luau-lsp` (`on-save` default), and (c) a Mint-owned Luau type checker, stating what Round 15 completed (`D205`–`D210`), what remains open under Option (b), and what could not be measured headless.
- [x] M7.2 Passed `scripts/check-all.sh`.

## R15 M8 Consistency and closeout
- [x] M8.1 Regenerated and verified all generated data tables (`scripts/gen-data.py`), site reference pages (`scripts/site_gen.py --check`), panic allowlist (`scripts/check-panic-allowlist.py --check`), snapshot golden manifest (`scripts/check-snapshot.sh`), Zed grammar/extension checks (`scripts/zed_check.py`), and hand-written docs + Thai mirrors (`docs/LANGUAGE.md`, `docs/LSP.md`, `docs/ZED.md`, `docs/LSP_DIRECTION.md`, `site/pages/guide/editor.md`, `site/pages/reference/language.md`, and `site/pages/th/...` with `reviewed: false`).
- [x] M8.2 Final full gate (`scripts/check-all.sh`, `EXIT=0`), CI verified green across all 5 jobs on PR #5, completed `docs/PROGRESS.md` (`M0`–`M8`), `docs/DECISIONS.md` (`D205`–`D211`), and PR #5 closeout summary (with owner checks `R15-01`–`R15-08`), leaving PR #5 open for owner merge.

**Milestone commits executed in order:** M0 (`2ba4f24`), M1 (`983284c`, `D205`), M2 (`ce492cc`, `D206`), M3 (`6600748`, `D207`), M4 (`e7d7ec0`, `D208`), M5 (`7ba0253`, `D209`), M6 (`d33270c`, `D210`), M7 (`4299b02`, `D211`), and M8 (`138682a`, final consistency & closeout). Every milestone passed `bash scripts/check-all.sh` (`EXIT=0`) before commit and push.

# Round 15B — Zed 1.30.x Live-Workflow Fixes, Warm-vs-Cold Differential Harness, and LSP Bug Hunt (`docs/ROUND15B_BUGHUNT.md`)

- [x] **Step 1 — Protocol-level Zed reproductions (red-first):** Added `crates/mint-cli/tests/round15b_red.rs` (CI, stand-in `fake-luau-lsp`) and `crates/mint-cli/tests/round15b_real.rs` (local gate, real `luau-lsp 1.70.1` + `rojo 7.7.0`) driving `mint lsp` with Zed 1.30.x capabilities across keystroke-by-keystroke `didChange`, `TriggerCharacter` (`":"`, `" "`, `"."`, `"@"`), snippet/mid-word edits, `didSave`, `didClose`, `workspace/didChangeWatchedFiles`, and `$/cancelRequest`; verified all reproductions failed red on `138682a` before fixes.
- [x] **Step 2 — Warm-vs-cold differential state harness:** Implemented `r15b_step2_warm_vs_cold_differential_check` comparing a long-lived mutated `mint lsp` session against freshly spawned cold servers across `completion`, `hover`, `inlayHint`, `definition`, and `documentSymbol` (`12` protocol comparisons across 3 lifecycle checkpoints, `0` divergences post-fix).
- [x] **Step 3 — Clean root-cause fixes & architectural decisions (`D212`–`D215`):**
  - **A (`D212`):** Added `" "` trigger character with blank-line/body-probe gating, `Answer::end` full-identifier replacement in type positions (`var count: |number = 0`), compound/multi-line/`::` cast type contexts, and `struct`/`interface` type completion (`complete_properties` `2/2` green).
  - **B (`D213`, supersedes `D157`'s declaration-line exclusion):** Added exact compiler-backed `DeclHint`s (`Source::decl_hints`) for unannotated `var` (`: <Type>`) and void `func` (`: ()`, including multi-line signatures, excluding `_init`/`_ready`/`_destroy` and value-returning functions), merged and range-clipped alongside `luau-lsp` body hints.
  - **C (`D214`):** Captured `Check::inputs` in `discover::run` before `load_sources_cached` can fail, added `Project::watched_pending` to avoid per-keystroke disk scans, eliminated stale `project.compiled` fallback in `lsp/complete.rs`, and matched cross-file classes strictly on `schema.class_name`.
  - **D (`D215`):** Replaced raw substring `leads_back` (`contains_word`) with structural Mint dependency-edge traversal, tracked `disk_seen` independently of temporary `luau-lsp` overlays, and ordered `.luau` `didChangeWatchedFiles` events strictly before `sourcemap.json`.
- [x] **Step 4 — Seven-surface LSP & Zed bug hunt (`docs/ROUND15B_BUGHUNT.md`, `D216`):** Audited completion, inlay hints, navigation/outline, diagnostics, sync/lifecycle, Zed extension config/snippets/queries, and `lsp_cost` scale/memory; discovered, red-tested (`r15b_step4_bughunt_navigation_symbols_and_salvage`), and fixed 6 additional defects (`BH-1`–`BH-6`: `mint_definition` stale fallback, unnamed `init.mint` local-variable hijack, `class_line` header detection for `struct`/`enum`/`interface`/`name`, spaceless `:Type`/`::Type` Go-To-Definition, `lsp_cost` `luauDiagnostics: "live"` probe, and `salvage::parse_schema` + `Source::schema` support for `struct`/`enum`/`interface`).
- [x] **Step 5 — Documentation, site sync, full gate (`scripts/check-all.sh`), and CI:** Updated `docs/ROUND15B_BUGHUNT.md`, `docs/DECISIONS.md` (`D212`–`D216`), `docs/LSP.md`, `docs/ZED.md` (`R15B-01`–`R15B-05`), `site/pages/guide/editor.md`, and `site/pages/reference/lsp.md`, and passed `scripts/check-all.sh` (`EXIT=0`) + GitHub Actions CI on PR #5 (`47622768548` on `7bfc34f`, `5/5` jobs green).

## Round 15 and 15B owner verification

On branch `arena/2610c88b-mint` (PR #5, `7bfc34f`), the owner verified that the full gate (`scripts/check-all.sh`) and all manual Zed checks (`R15-01`–`R15-08` and `R15B-01`–`R15B-05`) passed on the owner's machine in Zed. One gap remained: inlay hints — hints for array and dictionary values did not exist, and other hint positions were also missing (`docs/ROUND15C_HINTS.md`).

# Round 15C — Comprehensive Inlay Hints, Table/Enum Inference, and Hint Switches (`docs/ROUND15C_HINTS.md`, `D217`)

- [x] **Step 0 & Step 1 — Repo sync & empirical inlay-hint audit (`1c1a553`, `e742313`):** Audited `luau-lsp 1.70.1` (`InlayHints.cpp`, `LanguageServer.cpp`) + `rojo 7.7.0` + `mint lsp` across every declaration, body, call-site, `on` handler, and `FileKind` position under both `typeStrict = false` and `typeStrict = true`; recorded exact root causes, conservative soundness limits, and `inlayHints` settings schema in `docs/ROUND15C_HINTS.md`.
- [x] **Step 2 — Red-to-green implementation (`6acc819`):**
  - **2A (`mint-core`):** Added `infer_type_with_enums` / `infer_type_expr` (`depth <= 8`: homogeneous arrays `{T}`, sorted-key records `{ a: T1, b: T2 }`, homogeneous maps `{ [K]: V }`, nested tables, validated `Enum.Variant`, 2-arg `Instance.new`, Roblox constructors/constants, arithmetic/concat/comparison/`not`/`#`/`if-then-else`, `table.create`/`math.*`/`string.*`/`tostring`/`tonumber`, conservatively returning `None` on `{}`, `nil`, mixed tables, `table.freeze`), plus `pre_enums` pre-scan in `project_loader::index_project`.
  - **2B (`mint-core/src/build`):** Upgraded `DeclHint` with `DeclHintKind` (`FieldType`, `VariableType`, `ParameterType`, `FunctionReturnType`, `ParameterName { literal_arg }`) covering unannotated `var` and `has` fields, top-level `local`/`const` table constructors, `<VisibleClass>.new(...)` constructor arguments in field initializers, untyped `on` handler parameters (own/inherited/component/`requires var` signals, `<Field>Changed`, `RunService`, `System.<Signal>`, `<field>.<Signal>`, `@bind` `target.<Signal>`/`target.<Field>Changed`), and void `func` `: ()`.
  - **2C (`mint-cli/src/lsp` & `fake-luau-lsp`):** Fixed `before_argument` for `{ ... }` / `{}` / `""` call arguments, suppressed hints on lines with active errors (`severity == 1`), and implemented `HintSettings` (`enabled`, `variableTypes`, `fieldTypes`, `parameterNames`, `parameterTypes`, `functionReturnTypes`, `typeHintMaxLength`) in `initializationOptions` and `workspace/didChangeConfiguration`.
- [x] **Step 3 — Focused inlay-hint bug hunt, documentation, and full gate:** Discovered, red-tested, and fixed 4 subtle edge cases (`R15C-BH1`–`R15C-BH4` in `docs/ROUND15B_BUGHUNT.md`: `@bind` synthetic-field index shift on `has` + `_` discard suppression, `Component` `requires var` `on` signal resolution, `typeHintMaxLength: null` reset, and FIFO-synchronized `Proxy::config_pending` before `workspace/inlayHint/refresh` under real `luau-lsp 1.70.1`); measured warm `textDocument/inlayHint` latency at `4.2–4.3 ms`; updated `docs/DECISIONS.md` (`D217`), `docs/LSP.md`, `docs/ZED.md` (`R15C-01`–`R15C-04`), `site/pages/guide/editor.md`, and `site/pages/th/guide/editor.md`; passed `scripts/check-all.sh` (`EXIT=0`).

## Round 15C owner verification

On branch `arena/2610c88b-mint` (PR #5, `d37cb9f`), all Round 15, 15B, and 15C checks (`R15-01`–`R15-08`, `R15B-01`–`R15B-05`, and `R15C-01`–`R15C-04`) passed on the owner's machine in Zed. One gap remains: completion outside `func` bodies — inside a `func` body completion works, whereas in a `var` declaration (the value after `=`) and generally outside a `func`, nothing appears even with `Ctrl+Space`. The owner also requested a complete audit of the project's syntax and LSP/editor surfaces (`docs/ROUND15D_COVERAGE.md`), fixes for the gaps (completion first), a syntax robustness sweep, and documentation/message tidying.

# Round 15D — Completion Outside Function Bodies, Full Language Coverage Matrix, and Syntax Robustness Sweep (`docs/ROUND15D_COVERAGE.md`)

- [x] **Step 0 — Record Round 15C owner verification:** Recorded owner verification of `R15C-01`–`R15C-04` and opened Round 15D in `docs/PROGRESS.md` (`cf2c10c`).
- [x] **Step 1 — Protocol-level reproduction & trace (red-first):** Added `crates/mint-cli/tests/round15d_real.rs` and `crates/mint-cli/tests/round15d_red.rs`, extended `mint lsp` completion trace (`crates/mint-cli/src/lsp/complete.rs`, `crates/mint-core/src/complete/probe.rs::skip_reason`) to record `line:column`, `trigger`, `mint_context`, and `no_probe` reason, and reproduced every outside-`func` completion gap against real `luau-lsp 1.70.1` + `rojo 7.7.0`:
  - **Protocol reply observed:** Immediate JSON-RPC response `{"isIncomplete": false, "items": []}` (`0` items, no error, no hang) for `var x = |`, `var x = Pos|`, `var x = Po|sition`, `var x = Enum.|`, `var x = State.|`, `var x = Goblin.|`, `const ...`, top-level `local ...`, `has pet := Goblin.|`, and `struct` field defaults across `Invoked` (`1`), `TriggerCharacter` (`2`), and `TriggerForIncompleteCompletions` (`3`) both unsaved and after `didSave` (`has pet := |` alone returned `1` item `["Goblin"]` from `World::has_targets`), whereas the identical expressions inside `func step()` returned `115` items (`local x = |` / `Pos|`), `636` items (`Enum.|`), `2` items (`State.|`), and `8` items (`Goblin.|`).
  - **Root cause (exact code paths):** (1) `mint_core::complete::probe::probe_at` (`probe.rs`) rejects every cursor where `me.kind` is `Enum | Struct | Interface` or `me.lines[index].depth == 0`, so the second `luau-lsp` process (`body.rs`) is never asked outside `func`/`on` bodies (`no_probe=outside_body(depth=0)` / `no_probe=file_kind=Struct`); (2) `mint_core::complete::complete` (`complete.rs`) rejects `Struct` lines once `=` appears (`struct_field_type_items` checks `has_top_level_eq`), rejects `var`/`local`/`const` lines once `=` appears (`member_type_or_luau_items` / `local_type_items` check `has_top_level_eq`), rejects mid-word cursors (`if mid_word`) and `.`-qualified receivers (`if glued`), and falls through to `MODIFIERS` matching (`mint_context=unmatched`).
- [x] **Step 2 — Whole-language coverage matrix (`docs/ROUND15D_COVERAGE.md`):** Empirically measured all advertised LSP capabilities (`completion`, `hover`, `definition`, `documentSymbol`, `signatureHelp`, `inlayHint`, `diagnostics`; `codeActionProvider` confirmed not advertised) and editor-side assets (Tree-sitter `highlights.scm`, `indents.scm`, `brackets.scm`, `outline.scm`, and `zed/snippets/mint.json`) across `34` construct/sub-position rows × `11` active columns (`374` cells): `204` cells already `works`, `139` cells `deliberately none` (`6` architectural/test-locked rules including `D155` keyword-hover suppression and `lsp_navigation.rs` definition invariants), `29` cells grouped into `12` `"fix now"` gap groups (`G01`–`G12`) for Step 3, and `2` cells (`1` blocker: `tree-sitter-cli@0.25.10` binary download from `release-assets.githubusercontent.com` required by CI `check_generated` for `const` in `tree-sitter-mint/grammar.js`) recorded as `not possible this round`.
- [x] **Step 3 — Fix gaps (`G01`–`G12`, completion first) + warm-vs-cold differential check + full gate:**
  - **Sub-steps 3A & 3B (`G01`–`G07`, `mint-core::complete`, `probe.rs`, `mint-cli/src/lsp/{complete,body}.rs`):** Implemented `probe_decl_initializer` across `var` (`allow_self = true` only on `@ready var`), `const`, top-level `local`, `has name :=`, `func` parameter default values, and `struct` field defaults (both completion and `signatureHelp`, plus `Instance.new("|")` class-name completion and `TriggerCharacter(" ")` after `=` / `:=` without regressing blank/body space suppression), enforced `!ask.probe.allow_self` in `body.rs::keep_item` (since `"self"` is in `data/reserved-globals.json`) and prioritized `luau-lsp`'s snippet-formatted `.`/`:` items over Mint's deterministic `receiver_member_items` fallback, and added `G02`–`G07` completions (`@tag`/`@rpc`/`@replicated`/`@remote` keys & values, project plugin annotations, `requires var`/`func`, `has ... delegates`, `on ... before`/`after`/`phase`, `match`/`case`, `is`, and `replicate(...)`).
  - **Sub-steps 3C & 3D (`G08`–`G12`, `features.rs`, `outline.scm`, `zed/snippets/mint.json`):** Added Markdown hover (`G08`) on Mint annotations, `service` names, and `on` engine events while preserving `D155` `null` hover on keywords and annotation arg keys; fixed go-to-definition (`G09`) on `delegates` methods (distinguishing synthetic `owned::resolve` methods with `method.line == has_line`), `super.Method`, `override func`, `on` signal/field targets, and same-file `type`/`const`/`local`; expanded `documentSymbol` (`G10`) with `const`, `local`, `type`/`export type`, `on`, and `requires`; updated `zed/languages/mint/outline.scm` (`G11`: `60` outline entries across `9` test files, `19/19` `zed_check.py` checks) and `zed/snippets/mint.json` + `zed_snippets.rs` (`G12`: `29` snippets passing real `mint check`).
  - **Verification:** Passed `round15d_red` (`4/4`), `round15d_real --ignored` (`2/2`, all `22` Step 1 cases + `G01`–`G10` + warm completion `2–108 ms`), extended `round15b_red` Step D warm-vs-cold parity, and passed full `scripts/check-all.sh` (`All enabled checks passed.`, `EXIT=0`).
- [x] **Step 4 — Syntax robustness sweep + full gate:** Ran `787` mutated buffers across `67` real `.mint` files + `30` partial-syntax forms + live `mint lsp` storm/recovery (`r15d_step4_syntax_mutation_and_diagnostic_honesty_sweep`), audited `data/keywords.json` (`63` words; `const` and `phase` confirmed blocked only by `tree-sitter-cli@0.25.10` regeneration), discovered, red-tested, and fixed `R15D-BH1` (bare/malformed `@` emitting honest `MINT0120` with header recovery instead of cascading `MINT0102`), `R15D-BH2` (`salvage::parse_schema` preserving headers across `package`, multi-line `service`/`package` blocks, bare `@`, and unclosed `@(`), and `R15D-BH3` (`mint_core::codegen::humanize_mint_type_aliases` rewriting internal `__mint_*` multi-line type aliases back to the user's declared type in both `mint check` and `mint lsp`, verified against real `luau-lsp 1.70.1` in `r15d_step4_real_luau_diagnostic_honesty_multiline_types`); recorded in `docs/ROUND15B_BUGHUNT.md` §6 and passed `scripts/check-all.sh`.
- [x] **Step 5 — Tidy, docs/i18n sync, missing-`rojo` hint, and final CI verification:** Added `mint setup` hint for missing `rojo` (and `luau-lsp`) in `crates/mint-cli/src/check.rs` and `crates/mint-cli/src/lsp/luau.rs` (`r15d_step5_missing_rojo_mentions_mint_setup_in_cli_and_lsp`); updated `crates/mint-cli/src/lsp/server.rs` + regenerated `site/pages/reference/lsp.md`; updated `docs/LSP.md`, `docs/ZED.md` (`R15D-01`–`R15D-06`), `docs/LANGUAGE.md`, `docs/ROUND15D_COVERAGE.md`, `docs/DECISIONS.md` (`D218`), `site/pages/guide/{editor,write-a-plugin}.md`, and stamped Thai mirrors `site/pages/th/guide/{editor,write-a-plugin}.md` (`reviewed: false`) + `docs/SITE_THAI_REVIEW.md`; passed full `scripts/check-all.sh` (`EXIT=0`) and verified PR #5 CI on GitHub.

## Round 15D owner verification

**Resume point:** Rounds 15, 15B, 15C, and 15D are verified by the owner on the owner's machine with real tools (after `cargo install` of branch `arena/2610c88b-mint` and rebuilding the Zed dev extension), and the owner explicitly authorized merging PR #5 into `main` with a **merge commit only** (exception to the standing do-not-merge rule, valid only for PR #5; never squash or rebase; `zed/extension.toml` pins the grammar by commit; do not delete any branch; do not start another round).

Owner results on `arena/2610c88b-mint`:
- **Full gate (`scripts/check-all.sh`):** **pass**.
- **Round 15 Zed checks (`R15-01` to `R15-08`):** **pass** (all 8 items).
- **Round 15B Zed checks (`R15B-01` to `R15B-05`):** **pass** (all 5 items).
- **Round 15C Zed checks (`R15C-01` to `R15C-04`):** **pass** (all 4 items).
- **Round 15D Zed checks (`R15D-01` to `R15D-13`):** **pass** on `R15D-01` to `R15D-11` and `R15D-13`; **observation (accepted gap)** on `R15D-12` (`const` and `phase` highlighting shows plain text colour rather than keyword colour in Zed; the owner accepts this and rarely uses those words).

### After Round 15D, not started — deferred items and known limits (backlog)

Recorded at Round 15D closeout before merging PR #5. Nothing below is started.

- **(a) `const` and `phase` keyword highlighting (`tree-sitter-mint` and `data/keywords.json`).** `const` and `phase` are supported by the compiler and `mint lsp` completion (`G01`, `G06`), but are not in `tree-sitter-mint/grammar.js` (`tree-sitter-mint/src/parser.c`) or `data/keywords.json` (`scripts/zed_check.py` requires every word in `data/keywords.json` to capture `@keyword*` in Tree-sitter highlight tests), so they have no keyword highlight in Zed (`R15D-12`). Blocker in the sandbox: the `tree-sitter-cli@0.25.10` binary cannot be downloaded (`release-assets.githubusercontent.com` is outside the sandbox network allowlist). Needs a machine that can run `tree-sitter-cli@0.25.10`; when done, update the grammar, highlight queries/tests, and `data/keywords.json`, and handle the grammar commit pin in `zed/extension.toml` with the recorded procedure in `docs/ZED.md` (`python3 scripts/zed_check.py generate`, `python3 scripts/zed_check.py update-corpus`, commit, `python3 scripts/zed_check.py set-rev`, commit, and merge with a merge commit).
- **(b) Optional safety backup before `wally install` (not built).** When `mint packages sync` warns about unrecognised or manual files at risk in `Packages/`, `ServerPackages/`, or `DevPackages/` (`D197`, `D204`) and the user answers `y` to `"run wally install anyway? [y/N]"`, backing up the files at risk before running `wally install` is an optional safety idea that was not built.
- **(c) Empty `plugins =` line written by `mint init`.** `mint init` writes an empty `plugins =` line mid-file in the scaffolded `mint.config` (appending a second `plugins = ...` line at the end triggers `MINT0001: duplicate key 'plugins'` unless the existing line is replaced in place; `docs/ROUND14_INPUTS.md`).
- **(d) `scripts/check-examples.sh` not wired into CI.** `scripts/check-examples.sh` runs in the local `scripts/check-all.sh` gate (which uses `rojo`, `luau-lsp`, and `lune`), and is not wired into `.github/workflows/ci.yml` (`docs/ROUND14_INPUTS.md`).
- **(e) Flaky Windows `strict_luaurc` watch test.** `crates/mint-cli/tests/strict_luaurc.rs::watch_brings_the_file_back_on_the_next_rebuild` (`strict_luaurc.rs:212`) intermittently fails under `Rust (windows-latest)` in GitHub Actions due to Windows watcher timing; kept untouched as the single accepted Windows red.
- **(f) Open decisions and remaining items from `docs/LSP_DIRECTION.md`:**
  1. *Solver direction (`§3`):* Keep Option (b) (`mint`-native checks & completion + routed `luau-lsp`, `"on-save"` default); Option (c) (building a Mint-owned Luau type checker to replace `luau-lsp`) remains unstarted unless partial-program body completion or `luau-lsp` scaling becomes a proven bottleneck after `D136` is made incremental.
  2. *Incremental cross-file compilation (`D136`, `§4.1`):* Whole-project discovery and `emit_classes` still re-run on every check (`~1.7 s` on 1,000 classes, plus 1–3 in-memory compiles per `luau-lsp` completion/signature-help probe).
  3. *First-run `out/` requirement (`§4.2`):* `luau-lsp`-backed type errors, hover, inlay hints, and `.`/`:` expression completion still require `mint build` once (or `buildOnSave`) plus `luau-lsp` and `rojo`.
  4. *Unimplemented LSP capabilities & optional native checks (`§4.3`–`§4.4`):* Workspace `references`, `rename`, formatting, `codeAction`, generic `<T>` parameter-list completion, and hover on rewritten declaration-line types remain unimplemented (compound type completion, declaration-initializer completion, and `struct`/`interface` member completion from Round 15's original `§4.3` list were completed in Rounds 15B and 15D); whether to add further narrow Mint-native checks within Option (b) remains open until real usage demands them.
  5. *Unmeasured environments (`§5`):* Dual-`luau-lsp` latency/RSS on a 1,000-class project and live Zed editing on native Windows with `luau-lsp.exe` and `rojo.exe` remain unmeasured.




