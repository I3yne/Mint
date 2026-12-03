# Round 14 — docs inventory (M0, 2026-12-04)

Every line backed by a file reference. Nothing is planned here except the production-method decision that the plan requires; the Round 14 plan (`docs/MINT_ROUND14_PLAN.md`) is normative. Keyword and item counts measured on `main` at the Round 13 merge state.

## M0.1 — merge verification (real output, 2026-12-04)

- `git rev-list --parents -n 1 origin/main` → `9322e00` with parent `9d7b43f` (and `9d7b43f` with parents `fee3a3c` + `15fbcd9`). `git log --graph --oneline -3 origin/main` shows the Round 13 merge commit `9d7b43f` ("Merge pull request #3 from I3yne/arena/4281b7ae-mint") two levels down, the two parents intact.
- Grammar rev in `zed/extension.toml`: `rev = "8c1e258f4717be96ec121c0d10c6ecac8ce6d758"` ("grammar: package keyword and the block form for service and package"). `git merge-base --is-ancestor 8c1e258f… origin/main` exits 0 → reachable from `origin/main`. **Proceed.**
- CI on `main` for the Round 13 merge commit (run `47115602124`, head `9d7b43f`): all five jobs **success** — Rust (ubuntu-latest), Rust (windows-latest), Docs site, Catalog and extension, Zed extension. (The accepted Windows red did not recur there; it occurred on the item-B/item-C heads earlier in the round and passed again on `15fbcd9`.) The successor run on `9322e00` ("Add Round 14 plan", docs-only, CI run `47127531118`): Docs site success, Catalog and extension success, Zed extension success, Rust (ubuntu-latest) success, **Rust (windows-latest) failure — annotations confirm the accepted red** (`strict_luaurc.rs`, `watch_brings_the_file_back_on_the_next_rebuild`, only that test), nothing else. The docs-site deploy for `9322e00` completed success.

## M0.2 — the public runtime surface, derived from source

Sources read: `runtime/*.luau` (15 modules), `plugins/*/*.luau` (ComponentService, Input), `runtime/manifest.json`, `plugins/*/plugin.config`, `site/data/runtime-api.json`, `data/keywords.json`, `site/pages/reference/language.md`, `site/pages/reference/runtime/*.md`.

**Modules (17)** — table copied from the generated index (`site/pages/reference/runtime/index.md`), which is checked in coverage by `site_gen.py` (every module export present in `symbols` or `internal`, else the gate fails; every `byName` probe-checked):

| Module | By name | Documented | Internal |
|---|---|---|---|
| Timer | yes | 2 | 1 |
| Spring | yes | 2 | 0 |
| TweenHelper | yes | 1 | 0 |
| TableUtil | **no** (MINT0320) | 5 | 0 |
| Object | yes | 6 | 5 |
| Mint | yes | 4 | 23 |
| Signal | no | 0 | 0 |
| Maid | no | 0 | 0 |
| Pool | no | 0 | 1 |
| Services | no | 0 | 3 |
| Scheduler | no | 0 | 7 |
| Explain | no | 0 | 12 |
| Replication | no | 5 | 25 |
| Binding | no | 0 | 4 |
| Net | yes | 3 | 11 |
| Input | yes | 7 | 1 |
| ComponentService | yes | 1 | 2 |

**Public (documented, one by one): 36 symbols. Internal ("used by generated code", signatures only): 95. Total exports across the sources: 131.** Reachable by name from a `.mint` file (8): `Timer`, `Spring`, `TweenHelper`, `Mint`, `Net`, `Input`, `ComponentService`, `Object`. The rest are used through the language: `Signal` (signal declarations), `Maid` (`maid`), `Pool` (`pooled`), `Replication`/`Scheduler`/`Binding`/`Pool`/`Services`/`Explain` (generated code). Compiler-provided modules a `.mint` file may name by bare identifier: `Timer`, `Spring`, `TweenHelper`, `Mint`, plus the enabled-plugin modules (`Net`, `Input`, `ComponentService`) — see `site/pages/reference/language.md` → "Built-in modules".

**Lifecycle hooks (3)** — `_init`, `_ready`, `_destroy` (`site/pages/reference/language.md` → "Construction and destruction"). `_init` may not yield (MINT0420); `_ready` runs in a new thread.

**Annotations (7)** — `@server`, `@client`, `@ready` (keywords.json `annotations`); plugin-reserved `@remote`, `@replicated`, `@component`, `@bind` (`reservedPluginAnnotations`; each needs its plugin switched on in `mint.config`).

**Completeness of the gate today:** the check keeps module and export lists honest, but not descriptions: nothing requires an *example* per symbol, and nothing counts or reports coverage. 36 documented, **0 with a runnable example**, at the start of this round.

**Lifecycle/annotation coverage in prose:** `_init`/`_ready`/`_destroy`, all seven annotations and every MINT-level declaration form are described in `reference/language.md`; the keyword page (below) lists them but explains none.

## M0.2, keywords (`data/keywords.json` → `reference/keywords.md`)

63 keywords in seven groups: headers 11, declarations 14, body 4, order 3, annotations 3, plugin annotations 4, Luau keywords 24. Count taken from `data/keywords.json` lists (the generator reads the same lists). The page is **generated** from the group titles/texts in `site/data/reference.json` (`keywordGroups`).

Per keyword, at the start of this round: **explanation 0 of 63; short example 0 of 63; example compiled by the harness 0 of 63**; the page links nowhere per keyword (it links to `./language` once at the bottom). The owner's report is confirmed.

Harness: `scripts/site_snippets.py` compiles every `.mint`/`luau` block in the English pages (modes such as `check`, `fragment`, `error=`, `no-check reason=`); generated pages are checked the same way.

## M0.3 — services

**There is no page in the docs that explains services.** Mentions only: `site/pages/reference/language.md` (headers table row `service Players, RunService`, the `service { … }` block form with an example, "Sides" contrasts with packages), `reference/keywords.md` (group text), `reference/errors.md` (code texts do not mention services), `start/first-project.md`, `start/layout.md`, `start/studio.md`, `examples/*.md` and several guide pages (service names inside code samples), `concepts/glossary.md` (no entry), `project/verification.md` (mentions the analyzer/luau-lsp services list), `reference/runtime/services.md` (the `Services` module — one place the runtime asks for Roblox services; not the language feature). The `service { }` block form is shown once, inside the language reference, with a trailing comma, and says the snippet project has no mapping so it cannot be compiled. No page says which service names are accepted. The compiler's accepted names come from its catalog data — to be verified from source when the services page is written (plan M4), not from memory.

## M0.2 — what the site calls an API reference today

The owner says there is no API reference. **What exists:** `reference/runtime/index.md` plus one page per module (17), generated by `scripts/site_gen.py` from `runtime/*.luau`, `plugins/*/*.luau` and the hand-written `site/data/runtime-api.json`. Each documented function carries a signature and a one-two sentence description; "used by generated code" items carry signatures only. Gate coverage checks: module and export lists complete, `byName` probe-checked, examples not required, none present. **No short examples per item, no parameter/return tables, no notes/limits, no "N of M documented" statement.** So: an API index with descriptions — not a reference in the form the owner asked for. Round 14: add parameters/returns/example/limits per documented symbol (English first), coverage statement, and the completeness check; keep generated so the gate keeps it true.

## M0.2 — every existing page mentioning packages, Wally, `Packages`/`ServerPackages`/`DevPackages`, `mint init`, `mint setup`, the tools — and what is now false or incomplete

| Page | What it says | State after Round 13 |
|---|---|---|
| `guide/use-luau-or-packages.md` | Route D "unsupported, unverified with Wally"; "Mint has no general dependency manager"; "wip hand-assembled Packages tree" framing; says nothing about `mint packages sync` doing real work with live output | **False/incomplete.** Round 13 shipped and the owner verified `mint packages`/`mint packages sync`, real `wally install` integration and the init flow; the page predates all of it. Rewrite (M2); Thai mirror stays until M7. |
| `th/guide/use-luau-or-packages.md` | same in Thai | same (rewrite in M7, or mirror the EN rewrite) |
| `guide/index.md` | not examined line-by-line; flagged for review in M2 | check whether it routes readers to packages docs |
| `reference/cli.md` (generated from the command table) | documents `mint init` flags, `mint packages`, `mint packages sync` with `--check/--remove-stale/--no-install`, install-last order, Rojo offer, missing wally = warning | Current as of the design change, **but** the sync help text will gain one sentence in M1 (the guard), after which the page is regenerated; nothing else there is false. Also: the notice after `--no-install` is not explained (owner observation, INPUTS a(1)) — that belongs on the packages pages and the sync reference (M2), and in a `Troubleshooting` note. |
| `reference/errors.md` (generated) | MINT1601–1608 family, MINT0602 (unmapped files; snippet printed for package folders), MINT0420 | Current. MINT1608 wording ("the file the $path names may be lost") remains **understated**: the owner's real run lost the file, immediately and unrecoverably; the resolve fixed by M1 prevents the install but `wally install` by hand can still do it. Text addenda (M2) may strengthen the prose; codes stay. |
| `reference/lints.md` / `data/lints.json` | `manual-package-in-wally-folder` = warn, possible | Current (D195/D196 applied before round 14). Note: certainty `possible` means remedy rides `notes`, never `fix` (D124). |
| `reference/language.md` | `package` row; block form for `package` and `service`; "Built-in modules" (Timer/Spring/TweenHelper/Mint + plugin modules) | Current; the `package` row says "Entries live in `mint-packages.json`…" — fine. Services stay thin until M4 adds the page. |
| `reference/keywords.md` | lists words, no explanations | False for the owner's purpose; replaced M4. |
| `reference/plugins.md`, `plugins-built-in.md`, `plugin-config.md` | plugin system; no package material | Current for this round (plan: do not rewrite plugin docs). |
| `start/first-project.md`, `start/studio.md`, `start/layout.md`, `start/troubleshooting.md` | fresh-project walkthroughs; `mint setup` referenced | flagged for review in M3 (installer page) and M2 (init page): the walkthroughs may reference the old init questions; check and update the order of the questions and the package flow they show |
| `examples/arena.md`, `examples/combat.md`, `examples/*.md` | built examples; `examples/packages` not yet a site page | M2 adds the worked example project docs referencing `examples/packages/` |
| `project/limits.md` | "a package" (versioning joke context) — not about Wally | not package-related; leave |
| `project/verification.md` | "what is verified" page | **Must be updated (M6)** with the Round 13 owner verification results; see `docs/ROUND14_INPUTS.md` and PROGRESS |
| `concepts/glossary.md` | no `package` entry | add entries in M2/M3 (package, ManualPackages, Wally folder rules, installer) |
| `index.md`, `start/index.md` | what is Mint / install | M3 installer page is linked from here |
| README.md | command list current after the design change | review in M3/M6 |

**Pages that do not exist yet** (plan M2–M5): packages concept, Wally guide, ManualPackages guide, packages reference (sync flags generated + codes), services page, installer step-by-step page, keyword explanations, API examples. None exists under another name (checked the site tree).

## M0.3 — how each reference page will be produced (decision, with evidence)

1. **`reference/cli.md`** — keep generated from the command table; the `--check` exists (`scripts/site_gen.py` vs the binary help, wired in `check-site.sh`). Evidence: it already fails the gate when the help drifts. M1 adds one sentence to the `packages sync` help and the page is regenerated; no new check needed.
2. **Errors/lints/keywords today, CLI/config/plugins/lsp/schema** — generated from checked-in `data/*.json` (the freshness of which `check-all.sh` enforces against `gen-data.py`).
3. **Keywords → switch the page to hand-written**, with one anchored section per keyword (explanation + harness-checked or `no-check reason=` example + link to the teaching page), and extend `data/keywords.json` only with a `"documented"` key per group? **Decision:** keep `data/keywords.json` unchanged (it is read by the compiler, the grammars and the highlighter — it must stay the bare list) and instead add a new site data file `site/data/keywords-notes.json` with the per-keyword explanations and the link, plus a new gate check `scripts/site_keywords_check.py` that (a) fails when a keyword of `data/keywords.json` has no entry in the notes file and no anchor `### <word> {#<word>}` in `reference/keywords.md`, (b) fails when the page documents a word not in `data/keywords.json`, and (c) prints the coverage line "N of 63". Evidence for hand-writing: the snippet harness needs executable example blocks in pages; putting compiled examples in JSON makes them uncheckable and would fork the format of everything else; generated prose for 63 distinct explanations is how we got 0 explanations in the first place.
4. **API reference** — keep `reference/runtime/*.md` generated by `site_gen.py`; extend the generator to render, per documented symbol, a **parameters and returns** line (hand-written, from the source signature) and a short **example** (hand-written, `.mint` or `luau` with a harness mode) read from `site/data/runtime-api.json`. The gate already enforces that the export list and the `symbols` map match the Luau sources, so a new export without docs fails; new symbols without examples fail the new completeness check (below). Luau examples: where they call only services/runtime that exist off-Studio in Lune, run them via the existing runtime harness (`tests/runtime/run.luau` pattern) — feasibility per item is assessed as written; otherwise every example is a `.mint` block compiled by the snippet harness, or labelled compiled-only.
5. **New drift checks** (M6): (i) keyword coverage (above); (ii) API coverage — `scripts/site_api_check.py`: every documented symbol (36) has parameters/returns and an example, every module page shows the figure; prints "N of M"; allowlist with reasons for intentional omissions; (iii) install-instruction drift — the tool-install tables in `site/pages/start/` (new installer page, M3) must equal the instructions `mint setup` prints; rather than parsing help text, derive both from one data file: the tables on the page are copied from the command's data (`crates/mint-cli/src/setup.rs` table) by a generator or verified by a script; evidence to weigh at M3: the data lives inside the binary's source; the page is site content. Simplest honest route certified against drift: a small generator `scripts/setup_instructions.py` that imports the same constants (by reading the source file) — decided at M3, logged in DECISIONS. (iv) `check-examples.sh` in CI: **not wired** — CI has no Rojo/luau-lsp/lune (see ci.yml comments), so running it there would fail for reasons unrelated to the code; it stays in the local gate. This is the "say exactly why" case from plan §4.

**Logged cut risk:** if the budget runs short, per plan §5: Thai mirrors first, then API completeness beyond "N of M documented" honestly printed, then per-keyword examples beyond one each. Never: M1, the three warning boxes, drift/completeness checks.

## Inventory summary numbers

- Keywords: 63; explanations today 0; examples today 0.
- Runtime modules: 17 (15 core + 2 plugin); documented symbols: 36; with example: 0; internal/used-by-generated: 95; reachable by name: 8.
- Lifecycle hooks: 3 (`_init`, `_ready`, `_destroy`). Annotations: 7 (3 core + 4 plugin-reserved).
- Pages mentioning packages/Wally/init/setup/tools: 7 site pages flagged above; reference/cli.md current except the one M1 sentence; `use-luau-or-packages.md` is the major rewrite.
- Pages that do not exist: packages concept/guides/reference, installer step-by-step, services, keyword entries, API examples.

Next: M1 (code follow-up) before any page is written.
