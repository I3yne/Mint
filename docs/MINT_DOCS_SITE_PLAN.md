# Documentation site plan: VitePress on GitHub Pages

Scope: a public documentation site for this version of Mint (guides, concepts, reference, annotated examples) built with VitePress and deployed to GitHub Pages. Everything except the deployment itself is provable headlessly (site build, generators, snippet and link checks, drift tests). No Studio sitting.
Rules: `docs/MINT_IMPLEMENTATION_PLAN.md` section 0 and `docs/MINT_ROUND3_PLAN.md` section 0.2 apply in full. The site is documentation, not marketing: the project's honesty rule applies to every page. A claim about behaviour must be backed by a test, a generated source, or a stated verification level; what is unverified says so; what is not built says so.

Out of scope: a browser playground that runs the compiler (possible later via WebAssembly, not now), versioned docs per release (no semver by decision), publishing packages or binaries, translating generated reference pages and code (see Decision 3), any change to compiler or runtime behaviour. If the docs reveal a bug or a contradiction in the code, record it under Deferred; do not fix code in this round.

## Decisions (record in DECISIONS.md before building)

1. **Location and separation.** The site lives in `site/` (VitePress project, `package.json`, lockfile committed). The existing `docs/` directory stays the internal record (plans, PROGRESS, DECISIONS, round files) and is not published by default. Pages for readers are written in `site/`; pages that come from code are generated into `site/` by scripts in `scripts/`. Reason: internal plans must never be published by accident.
2. **No drift by construction.** Anything that exists in a machine-readable source is generated from it and checked in the gate with a `--check` mode (as `scripts/gen-errors.py` does): error catalog, lint registry, keywords/decorators, CLI help, config keys, plugin config keys, LSP options, `mint schema`, verification table. Hand-written pages carry tested snippets (see M5).
3. **Two languages: English is the source, Thai is a translation, with a language switcher.** English is the default (root) locale and the source of truth; Thai (`th`) lives in its own directory using VitePress's built-in i18n (a `locales` config with a root locale, per-locale nav, sidebar and labels; the switcher appears in the navbar). Translation rules:
   - Code, identifiers, commands, file names, error codes and the text of compiler or runtime messages are never translated. A Thai page carries the same fenced code blocks as its English page (a test compares them), so Thai can never hold untested code.
   - Translate the prose pages: home, get started, guides, concepts, example walkthroughs, troubleshooting, project pages. Generated reference pages (errors, lints, CLI, config, schema, runtime API, LSP options) stay English in both locales: they come from English sources and would drift. The Thai site links to them with Thai navigation labels and a short Thai note.
   - Thai is written by the agent and is NOT reviewed by a human until the owner says so. Every Thai page has front matter `translationOf` (the English page), `sourceHash` (hash of the English text it was translated from) and `reviewed: false|true`. An unreviewed page shows a visible banner ("machine-assisted translation, not yet reviewed by the project owner"); a page whose English source changed since `sourceHash` shows a "may be out of date" banner; a page with no Thai version shows a notice with a link to the English page. These banners are generated, not hand-written.
   - Style: plain Thai as Thai developers write it, technical terms kept in English where Thai developers keep them (class, System, signal, replicated and so on), driven by a glossary file (`site/glossary.json`) that says for each term whether it is translated, transliterated or kept. No invented Thai coinages for Mint features; when unsure, keep the English term.
   - Gate: a check reports missing, stale and unreviewed Thai pages (report only, so English changes are never blocked), and FAILS on: a Thai page whose code blocks differ from its English page, a Thai page without `translationOf`, a glossary term used inconsistently (a kept-English term translated), a broken link in either locale.
4. **Search without a service.** VitePress built-in local search only. No analytics, no external fonts or scripts, no tracking.
5. **Few dependencies.** VitePress plus what is needed to highlight `.mint` code (see M0.3). Diagrams as hand-written SVG or text unless a plugin is clearly worth its weight; decide in M0 and log it. Pin every dependency and every GitHub Action to an exact version (actions to a commit SHA, with the tag in a comment).

## Site map

- **Home:** what Mint is in five lines, one side-by-side example (Mint source and generated Luau), status line, links.
- **Get started:** install (Rust CLI, Rojo, luau-lsp, Zed), first project in ten minutes, project layout, build and watch, getting the output into Studio, troubleshooting.
- **Guides** (task-shaped): classes; Systems; components and composition; signals and events; tags; pooling; timers, tweens, springs; input; remotes; replicated fields; client views (`@bind`); debugging with source maps and error reports; strictness and lints; editor setup (Zed first, generic LSP, VS Code as legacy).
- **Concepts:** how Mint compiles (line-preserving output and why), lifecycle and ordering, the replication model, what replication is and is not as a security boundary, performance notes with the measured numbers and their conditions.
- **Reference:** language syntax; runtime API per module; CLI (commands, flags, exit codes); `mint.config`; plugins; lints; error catalog; LSP options; `mint schema`.
- **Examples:** each example project (`basic`, `combat`, `arena`, `explain`, and any others present) as an explained walkthrough.
- **Project:** verification status, limits and non-goals, selected design decisions, contributing (no support promised, issues and pull requests may be ignored), license and third-party notices (Trove and SignalPlus keep their licenses).
- **Locales:** both languages share this map. Reference pages are English in both (Decision 3); prose pages have a Thai version; the navbar has a language switcher.

Proposed additions beyond the owner's list (each is in a milestone): verification status page; every snippet compiled by the gate; Mint-next-to-generated-Luau on each example; coming-from-Luau and coming-from-GDScript pages; troubleshooting built from the real problems met so far; a limits page from the recorded decisions; a glossary; copy buttons, dark mode and mobile layout checks.

## M0 Spike (do first)

1. **Toolchain.** Check that the sandbox can install VitePress from npm and build a trivial site; record the VitePress and Node versions chosen (check the current release, not memory). Read VitePress's own deployment guide and record: the `base` setting for a project site at `https://<owner>.github.io/<repo>/`, the official Pages workflow shape and permissions, and that the repository's Pages source must be set to GitHub Actions. Take the owner and repository name from `git remote`, not from memory (earlier documents show two spellings of the owner name; report which one the remote uses).
2. **Inventory of `docs/`.** Classify every file: publish as source for a reader page, internal only, generated. List contradictions or stale statements found (for example claims already corrected elsewhere). Decide whether any part of DECISIONS.md is published; default is to link to it on GitHub rather than copy it.
3. **Highlighting `.mint`.** Find the TextMate grammar in the legacy VS Code extension and test that VitePress's highlighter loads it for ```` ```mint ```` fences. If not usable, fall back to a documented approximation and log it.
4. **Sources for generated pages.** For every reference page, name the machine-readable source that exists today (errors catalog generator, lint registry and `mint lints`, `data/keywords.json`, CLI `--help`, config parser keys, `mint schema`, LSP options in the server code, runtime module exports and doc comments) and what has none and must be hand-written, with the test that will keep it honest (every documented symbol exists, every exported public symbol is documented).
5. **Snippet harness.** Decide how fenced `mint` blocks are checked: fence meta such as `check` (must compile), `fragment` (wrapped in a template of the right scope), `error=MINT0102` (must fail with that code), `no-check` (needs a written reason). Prove it on three real snippets. Also decide how a block shows its generated Luau (produced by the real compiler at build time, never typed by hand).
6. **GitHub Pages facts to verify, not assume:** whether Pages can serve this repository in its current visibility (the repository was private during Round 7; Pages availability for private repositories depends on the plan), and what the owner must click. Report as owner steps.
7. **i18n.** From VitePress's own i18n guide as fetched, not memory: how `locales` with a `root` locale and a `th` locale are configured; which properties a locale may override; that `themeConfig` is merged shallowly, so each locale needs its full nav and sidebar; how the language switcher appears; how local search is localized (read the search reference; do not assume); how the default theme's own labels are translated to Thai (check whether an existing Thai locale package is worth a dependency or a few labels are better written by hand; decide and log it); that Thai text renders correctly with the system font stack (no external fonts); how one code snippet is shared by both locales without copying it. Prove it with a hello site in both languages, including the switcher and search in each.

Acceptance: spike note in PROGRESS.md with versions, the `docs/` classification, the highlighting result, the source table, the harness design, the i18n findings, and the list of owner steps.

## M1 Skeleton, theme, CI

1. `site/` VitePress project: config with the `base` from M0, nav and sidebar for the map above, local search, edit-on-GitHub links, last-updated, 404 page, favicon, restrained theme overrides (colors, code font size), dark mode checked.
2. `.mint` highlighting wired in per M0.3.
3. Workflow: build on every pull request (upload the built site as an artifact, no deploy); deploy on push to `main` with the official upload and deploy Pages actions, minimal permissions, one concurrent deployment. Actions pinned per Decision 5.
4. Local commands documented in `site/README.md` and in `docs/GETTING_STARTED.md`; `scripts/check-all.sh` gains a site build only if it runs in reasonable time, otherwise CI only (decide and log).
5. Locales wired per M0.7: root English and `th`, the language switcher, per-locale title, description, nav, sidebar and search strings, the same `base` for both, `lang` attributes set correctly. Thai pages may be stubs at this point; the "not translated" notice (Decision 3) is already generated.

Acceptance: `vitepress build` passes locally and in CI; the workflow file is valid and reviewed against VitePress's guide; deployment itself is listed as unrun for the owner (it needs the Pages setting).

## M2 Generated reference (no drift)

1. Generators with `--check` modes for: error catalog (one page per code or one searchable page, with example, certainty, possible causes), lint registry (code, name, category, stage, default level, how to set it), keywords and decorators, CLI commands (from real `--help`, plus exit codes), `mint.config` keys, plugin config keys, LSP `initializationOptions`, `mint schema` summary.
2. Runtime API reference: one page per runtime module (Pool, Timer, Spring, Tween, Signal, Scheduler, Input, Component, replication, System, class static methods and so on, exactly those that exist). Source: doc comments if the runtime has them, otherwise written pages plus a coverage test in both directions.
3. Gate additions: every generator `--check` passes; coverage tests pass.
4. Generated pages are produced once, in English, and linked from both locales; the Thai navigation labels for them come from the glossary.

Acceptance: changing a lint, error code, config key or runtime export without updating the site fails the gate (show one mutation per generator).

## M3 Language and concept pages

1. Language reference rewritten for readers from `docs/LANGUAGE.md` and the real parser, never copied blindly: each construct with a checked snippet and its generated Luau.
2. Concept pages: line-preserving compilation, lifecycle and ordering, replication model including what it does not protect against, performance notes (numbers with machine, mode and what was measured, taken from PROGRESS.md; nothing re-measured here).
3. Glossary.

Acceptance: every snippet passes the harness; every number links to its source record.

## M4 Guides

1. Get started, tested end to end: a script creates a temporary project from the guide's own commands and files, builds it, and checks the result, so a broken first-run experience fails the gate.
2. One guide per feature in the map, in one shape: the problem, the smallest Mint solution, what it compiles to, what to watch for, what is verified and how. Reuse the example projects' code instead of inventing new code where possible.
3. Debugging guide built on what exists: Rust-style diagnostics with certainty, lint levels, runtime error reports with possible causes (debug builds), the paused type-checking entry, source maps, the trace option.
4. Editor setup: Zed first (from `docs/ZED.md`, with its verified/unverified status), generic LSP, VS Code marked legacy.
5. Coming from Luau, and coming from GDScript: short mapping pages (what looks the same, what differs, what Mint does not do).
6. Troubleshooting from the real record: stale `out/`, Rojo and luau-lsp not on PATH, Windows paths, Vinegar and Rojo notes, the "paused" entry, rebuild after runtime changes (`cargo install --path crates/mint-cli --locked`).

Acceptance: snippet harness passes; the get-started test passes; each guide states its verification level.

## M5 Examples

1. Each example project gets a walkthrough: purpose, file tree, the important files shown in full or in checked excerpts with line-by-line explanation, the generated Luau next to the Mint source for key files (generated by the compiler at build time), how to run it, and what it demonstrates and does not (for example the arena is a systems test bed, not a finished game).
2. Include the examples' tests and probes only as pointers; do not claim Studio results beyond the recorded ones.

Acceptance: every excerpt is checked against the real file (no copied text that can drift); generated output blocks are produced by the build.

## M6 Verification status, limits, quality

1. `data/verification.json` (machine-readable): per feature, what is covered by unit tests, Lune, and Studio (with Studio version and date as recorded), and what was never verified. Fill only from facts recorded in this repository's documents; unknown stays unknown. A generated site page and a short README table come from it; a test checks the schema.
2. Limits and non-goals page from the recorded decisions (D109 to D119 and later) and the not-built list, in plain words.
3. Quality checks in the gate or CI: internal link check, dead anchor check, no `TODO`/`TBD` left in published pages, a banned-phrases check for overclaims ("production-ready", "fully tested" and similar), page size and build time reported.
4. Mobile and dark-mode sanity checked by building and inspecting the built HTML for the viewport tag and theme tokens; no visual claims beyond what is checked.

Acceptance: verification page generated and schema-tested; quality checks pass; one deliberate mutation per check fails it.

## M7 Thai translation

1. Fill in the locale wiring from M1: Thai nav, sidebar, footer, labels, search strings, 404, and the generated banners (unreviewed, out of date, not translated).
2. Translate the prose pages in this order, committing after each group: home and get started; concepts; guides; example walkthroughs; project pages (limits, verification labels, contributing) and troubleshooting. A page that cannot be translated faithfully keeps its English text with the "not translated" notice instead of a poor translation.
3. `site/glossary.json`, the consistency check, the code-block equality check and the front matter checks from Decision 3.
4. A review aid for the owner: a generated list (not published) of every Thai page with its English source, its `reviewed` state and the date of the last English change, so the owner can review in any order and flip `reviewed` page by page.
5. The verification status page and the troubleshooting page exist in both languages; numbers, dates and Studio versions are identical in both.

Acceptance: both locales build; the switcher leads each page to its counterpart or to the fallback notice; each FAIL check of Decision 3 fails on a deliberate mutation; the report lists the unreviewed pages (all of them at first).

## M8 Wrap-up

1. Gate green, CI green including the new site job; README links to the site (with the correct URL for the owner's repository once known).
2. `docs/STUDIO_TODO.md` untouched; add `docs/SITE_TODO.md` listing the owner steps (enable Pages with GitHub Actions as the source, check repository visibility, optional custom domain, review the Thai pages and flip `reviewed` page by page) as unrun. The gate and CI include the locale checks of Decision 3.
3. Resume point: "Docs site built; deployment unrun by owner". Do not merge: stop after CI is green and report.

## Deferred / simplified (agent fills in)

List what was not done and why. A blocker never skips a milestone: reorder or simplify and log it.

**Filled in:** the list is in `docs/PROGRESS.md`, section "Docs site Deferred / simplified" (kept there so that the resume point and the list stay in one file). In short: CI could not run (GitHub starts no job for the owner's account), deployment is unrun, `reference/language` has no Thai version, no page has been looked at in a browser.

## Final report (at most)

Milestones done and not done; Deferred list; the M0 findings (versions, `docs/` classification, highlighting, source table); build time and page count per locale; Thai pages translated, missing and unreviewed; contradictions found between docs and code; what the owner must do by hand (fish syntax, at most 15 lines).
