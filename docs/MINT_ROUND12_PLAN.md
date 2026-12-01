# Round 12 plan: plugin documentation (docs round) and an honest ease-of-use test

This round explains Mint plugins properly, in concept, guide, reference and example form, in English and Thai. It also measures how easy the **current** way of making a plugin really is, so the owner can decide afterwards about Wally support and a plugin manager. Those two are not built here.

Read first (the Round 11 context is already yours if you are the same agent; if your memory is missing, read these): `docs/MINT_IMPLEMENTATION_PLAN.md` section 0 (operating rules), `docs/MINT_ROUND3_PLAN.md` section 0.2 (test conventions), the top of `docs/PROGRESS.md`, `docs/MINT_DOCS_SITE_PLAN.md` (Decision 3: generated reference pages stay English in both locales; Thai review convention), and `docs/DECISIONS.md` D180 and later.

Honesty rule applies to every sentence you write in the docs: say what is known, label what is possible, and never claim a plugin capability that you did not run. If the source and an experiment disagree, trust the experiment and log it.

## 0. Why

The site's "Plugins" section is one short page: the three built-in plugins, the `plugin.config` keys, two example descriptors, and a note that "a plugin of your own is on its own". Owner's concerns:
- There is almost nothing about plugins in the concept pages, the guides, the reference or the examples.
- It is unclear how to add a plugin that is not built in, where it goes, and whether Mint needs a way to manage plugins.
- Most Roblox developers use Wally packages or plain `.luau` files, and a plugin is Mint's only way to ship a Luau module. That path needs to be explained well before any new design.

Observations from the owner's two files (the `input` plugin folder: `plugin.config` and `Input.luau`), to be **confirmed from source, not assumed**:
- `Input.luau` begins with `local Services = __MINT_REQUIRE_Services__` and `local Signal = __MINT_REQUIRE_Signal__`. These placeholders are not explained anywhere in the docs, and it is not known whether a user plugin may use them.
- A comment in `Input.luau` says the generated class epilogue calls `Input.setTrace(true)` in debug builds, but the `input` descriptor declares no `hook.epilogue`. That suggests built-in plugins have compiler-side behaviour (in `crates/mint-core/src/plugins/mod.rs`) that a descriptor cannot express. If true, a plugin of the user's own can do less than a built-in one, and the docs must say so plainly.
- Known limit D109 to D119 area: `TableUtil` is not reachable from `.mint`. Whether a `.mint` file can use any Luau module that is not a plugin-provided one (which is what Wally packages would be) is unknown here and must be established.

## 1. Rules for this round

- **Docs round.** Allowed to change: `site/`, `docs/`, `README.md`, `examples/` (new example plugin and project), `scripts/` and the gate (new checks only), test files that only verify the docs and the example. **Not allowed:** any change to compiler, CLI, runtime or LSP behaviour (`crates/` non-test code, `plugins/` built-in behaviour). If you find a bug or a confusing design, **log it in `docs/PLUGIN_UX_FINDINGS.md` and in DECISIONS; do not fix it.** The docs describe the behaviour as it is.
- Hand-written site pages exist in both locales. Thai pages you create or edit are marked `reviewed: false` per the convention in `docs/MINT_DOCS_SITE_PLAN.md`, and listed in `docs/SITE_THAI_REVIEW.md`. Generated reference pages stay English in both locales (Decision 3).
- Every `.mint` and Luau code block in new pages is compiled or checked by the existing docs harness. Every `plugin.config` block in new pages is exercised by a check (see M3).
- Do not run `mint` with unknown arguments in the repo or home directory; use `(mktemp -d)` for every experiment. Do not write facts about Roblox, Rojo, Wally or VitePress from memory.
- Wally is **not** designed or implemented here. The docs may say, honestly, how a Wally package can or cannot be used with Mint **today**, only as far as an experiment in M0 shows; the owner will decide design later.
- **Branch and PR.** This round continues on the **same branch and the same PR as Round 11** (branch `arena/28f21da6-mint`, PR #2), because Round 11 is finished, verified by the owner, and not yet merged. Do not create a new branch or a new PR; do not touch `main`. Push every commit to this branch. Update the PR title and description so they list both rounds (Round 11: CLI help standard and AI notice; Round 12: plugin docs).
- **Merge rule: do not merge.** The PR contains Round 11's code changes, so the owner decides when to merge, once, after this round is closed. When the owner later merges, it is a merge commit only (never squash or rebase; `zed/extension.toml` names the grammar by commit).

## 2. Milestones

**M0. Spike: what a plugin really is today.** Acceptance: a written answer, each point backed by a source reference (file and line) and, where a behaviour is claimed, by a run in a temp directory.
1. How a `plugins = ...` entry is resolved (project `plugins/<name>/` first, then built-in), what happens with a missing directory, a wrong `name`, an unknown or repeated key, a file over 1 MB, a duplicate plugin name.
2. Exactly what each descriptor key does: `annotations` (field, func, class: what each kind attaches to and what the generated Luau looks like), `provides` (shared, server, client: where the file lands in `out/` and how Rojo sees it; how `.mint` and generated code `require` it), `adds.field`, `hook.init`, `hook.ready`, `hook.destroy`, `hook.epilogue`, `templates`, `requires`. Template syntax and available variables, and the `__MINT_REQUIRE_<Name>__` placeholders: which names exist, who may use them.
3. What the three built-in plugins do that is **not** visible in their descriptors (compiler-side code). List it per plugin. This decides what "a plugin of your own can do" honestly means.
4. Can a `.mint` class use a module provided by a user plugin? How? Can a `.mint` class use any other Luau module, including one that a package manager (for example Wally) would place in a `Packages` folder? Experiment in a temp project with Rojo's project layout as `mint init` writes it; record what happens, including the exact error if it fails. (Do not assume Wally's layout from memory: if you need it, say it is unverified, or read the Wally documentation if reachable; the sandbox cannot reach crates.io.)
5. Does the descriptor format validate enough that a typo is caught with a useful message? Record each error text.
Write results to `docs/PLUGIN_SPIKE.md`; the facts needed by the docs go to a new DECISIONS entry.

**M1. Findings skeleton and page plan.** Acceptance: `docs/PLUGIN_UX_FINDINGS.md` created with a table "task -> works today? -> how hard -> evidence" (tasks: add a shared Luau module, add a client-only module, add an annotation on a class, add a hook, add a field to annotated classes, use a plugin from `.mint`, use a plain `.luau` file, use a package from a package manager, distribute a plugin to another project, test a plugin). Page plan approved in the file before writing pages: which pages, which parts are generated, which are hand-written.

**M2. English pages.** Acceptance (sidebar, search and `.mint` harness all pass):
- **Concept:** "How plugins work": what a plugin is, what stage of the compiler each key touches, what a plugin cannot do (from M0.3), where the output goes, how this differs from a Luau module you add yourself.
- **Guide:** "Write your own plugin": a step-by-step tutorial that starts from an empty project and ends with a plugin that works, using only text the reader can copy. Includes where the folder goes, the `plugins = ...` line, how to test it, and the most common errors with their exact messages (from M0.5).
- **Guide:** "Use a Luau file or a package": what is possible today per M0.4, honestly, including "not possible" if that is the result and what the owner would otherwise do.
- **Reference:** `plugin.config` keys, one row per key with type, required or not, default, example, and a link to where it appears in output. If the descriptor parser exposes a key table, generate it with a `--check` mode like the other reference pages (English in both locales); if not, hand-write it and say it is hand-written.
- **Reference:** the three built-in plugins, one section each: what the descriptor declares, what the compiler does beyond it (M0.3), the API of the module it provides.
- **Example:** a small example plugin under `examples/` (a plugin folder plus a tiny project using it), which the new check builds. Pick something small and useful (for example a shared helper module, plus one annotation if M0 shows annotations work for user plugins). It must not require anything not in the repo.
- Update the existing short "Plugins" page to link to the new ones and remove the sentence "a plugin of your own is on its own" if and only if the new pages now cover it honestly; keep the warning that the descriptor format changed between rounds and only the built-in descriptors are covered by tests, unless M3 changes that.

**M3. Check that keeps the docs true.** Acceptance: a new gate check builds the example project (using the example plugin) and fails if it stops building; every `plugin.config` block in the new pages is extracted and parsed with the real `mint` in a temp directory; a self-test mutation (as the other checks have) proves each new check can fail. If a check needs Rust changes to be possible, do not make them: log it and drop that check.

**M4. Thai pages.** Acceptance: Thai versions of every hand-written page from M2, natural Thai, terms like `plugin`, `annotation`, `hook` kept English; `reviewed: false`; listed in `docs/SITE_THAI_REVIEW.md`; the locale parity check passes. Generated references stay English.

**M5. Ease-of-use test and report.** Acceptance: an experiment in a temp directory in which you follow **only the new guide** (act as a first-time reader) to create a plugin and use it from a `.mint` class; every place where the guide, the error messages or the behaviour made you stop or guess is recorded in `docs/PLUGIN_UX_FINDINGS.md` with the exact text. End the file with a short section "Questions for the owner" (design options only listed, not chosen): what Wally support could mean, what a plugin manager could mean, using the evidence above. Do not recommend a design as fact.

## 3. Deferred / simplified

Not in this round: Wally support, a plugin manager or any `mint plugin ...` command, changes to the descriptor format, fixing any bug found, new built-in plugins, plugin versioning or distribution, translating the generated reference pages, hooks documentation beyond what M0 verified. If M0 shows a documented-looking feature does not work, the docs say so and the finding goes to the report.

## 4. Owner checks (not verifiable headless)

1. Read the Thai pages and say which sentences are wrong or unnatural.
2. Follow the new "Write your own plugin" guide yourself in a throwaway directory, without help from AI, and note where you got stuck. This is the real ease-of-use measure.
3. Check that the new pages show in the sidebar and in the site search (English and Thai), and that the AI notice still appears.
4. Read `docs/PLUGIN_UX_FINDINGS.md` and decide what to discuss about Wally and a plugin manager.

## 5. Process

Same branch and PR as Round 11 (see section 1); sub-checklist for Round 12 added to `docs/PROGRESS.md` below Round 11's; targeted tests between steps; one full gate per milestone; commit and push after every step. Stop when CI on the PR is green and report; do not merge. Closeout message sections: Summary by milestone; M0 findings (what a plugin can and cannot do); pages added; checks added; Thai pages to re-read; ease-of-use result; what could not be verified; deviations from this plan; confirmation that nothing was merged and `main` was not touched.
