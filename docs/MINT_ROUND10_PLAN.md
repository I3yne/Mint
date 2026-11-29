# Round 10 plan: fixes found while writing the docs

Scope: the six contradictions between documents and code that the docs-site round reported and did not fix (that round allowed no compiler or runtime change). Three are text (M1), two are behaviour (M2, M3), and each one is closed in the document, in the site, and by a test.
Rules: `docs/MINT_IMPLEMENTATION_PLAN.md` section 0 and `docs/MINT_ROUND3_PLAN.md` section 0.2 apply in full: sub-checklist in `docs/PROGRESS.md`, targeted tests between steps, one full gate (`scripts/check-all.sh`) at the end, commit and push after every step, never stop because of a blocker (reorder, or decide, simplify and log under Deferred / simplified). Round 5 decisions apply (luau-lsp does the type checking; a concrete fix only when the cause is certain). `vendor/` is not modified. `docs/STUDIO_TODO.md` is not touched: nothing in this round needs Studio.

Principle for this round: nothing is corrected from memory. Each corrected sentence names the code it was read from (file and function) in the note of its step, and each behaviour change has a fixture and a negative control that fails without it.

Out of scope: every other item of "Docs site Deferred / simplified" (the `--help` flag, `--watch` in the usage text, `allowFakeVendor`, the owner's two spellings, `mint doctor` and Rojo 7.7.0, the missing Thai page); making `TableUtil` reachable from `.mint` files (M1 corrects the document, it does not change the compiler); release engineering; anything that needs a browser or Studio.

## The six items (as reported at the end of the docs-site round)

| # | Where | What was reported | Milestone |
|---|---|---|---|
| 1 | `README.md` | The first example does not compile as shown (bare `Destroy()` is `MINT0320`; a class named `Actor` is `MINT0111`). | M1.1 |
| 2 | `docs/LANGUAGE.md` | Says `TableUtil` can be named in a `.mint` file; the compiler refuses it. | M1.2 |
| 3 | `docs/REPLICATION_R2.md` line 35 | Says the ready handshake is rate-limited; the server only ignores repeats. | M1.3 |
| 4 | `examples/combat/src/server/Enemy.mint` lines 59 to 61 | The comment says a table needs `replicate(field)`; the compiler marks those writes itself. | M1.4 |
| 5 | `mint check --deny-warnings` | Exits 1 on a fresh `mint init` project because of 15 warnings in vendored SignalPlus. | M2 |
| 6 | `mint build` | Does not recreate `out/.luaurc` when it is missing; only `mint init` writes it. | M3 |

## M0 Spike (do first; short)

1. **Reproduce each item** with the compiler of this tree and record the exact output: the README example as written (which codes, which lines); a `.mint` file that names `TableUtil`; `mint init`, then `mint check --deny-warnings` (exit code, the count of warnings, their file); `mint init`, delete `out/.luaurc`, `mint build`, list `out/`.
2. **Read the code behind each item**, do not assume: `crates/mint-core/src/builtins.rs` (which names are imported); `runtime/Replication.luau` (`onReady`, `sendReady`, the two constants); `crates/mint-core/src/body/replication.rs` (which writes to a replicated field the collector marks, and whether `table.insert(field, x)` is one of them; prove it with a build of the combat example and the marker in the generated Luau); `crates/mint-cli/src/check.rs` (how vendored diagnostics are downgraded, what `--deny-warnings` counts) and decisions D017, D018, D021; `crates/mint-cli/src/scaffold.rs` and `crates/mint-core/src/build/` (who writes what into `out/`, what a build removes).
3. **What `out/.luaurc` changes.** Measure `mint check` on a fresh project with and without the file (count and codes), and on each example project of the repository with a strict `out/.luaurc` added by hand (the examples have none today). This decides M3: if writing the file on every build changes what the examples report, "always recreate" contradicts the recorded decision that strictness is opt-in outside `mint init` projects (`typeStrict`, default `false`).
4. **Who else quotes the items.** `grep` the site (`site/pages`, `site/data`), `docs/`, `data/` and the tests for each sentence that M1 to M3 will change, so that every copy is changed in the same step. List the generated files involved and their `--check` commands.

Acceptance: a spike note in `docs/PROGRESS.md` with the reproduction outputs, the code read for each item, the with/without table of item 3, and the list of quoting places.

## M1 Documentation and comments (no behaviour change)

1. **`README.md` first example.** Rewrite it so that it compiles as shown, keeping what it demonstrates (a field, a signal, a method, a frame handler, destruction). It becomes a checked snippet of the site's harness: `scripts/site_snippets.py --check` compiles the `mint` blocks of `README.md` with the real compiler, and the self-test has a mutation that breaks the example and must fail the check. If the site shows the same example, both are the same text and a check says so.
2. **`docs/LANGUAGE.md`.** Correct the built-ins sentence from `builtins.rs` (the names that are imported, and that `TableUtil` is not one of them; what to write instead). While there: every config key that `data/default.config` has and the document does not name is added from the config reader, not from memory.
3. **`docs/REPLICATION_R2.md`.** Correct the security statement from `onReady` and `sendReady` (what the server does with a repeated ready message; who keeps the interval). Correct the "what that does not cover" paragraph from the records in `docs/STUDIO_TODO.md` (which replication items ran in Studio, and which did not), without touching that file.
4. **`examples/combat/src/server/Enemy.mint`.** Correct the comment from what M0.2 proved. The code of the example does not change unless the comment cannot be made true otherwise; if the generated-output snapshot of the example changes because a comment changed, update the snapshot and say why in the note.
5. **Everything that quotes them.** The site pages and `site/data/*.json` texts that describe these four as wrong in older documents are rewritten to the corrected state; generated pages are regenerated (`site_gen.py --check`, `site_snippets.py --check` pass). For every English page that changed, the Thai page is either re-translated in the changed sentences and re-stamped, or left with the "may be out of date" banner; the note says which, page by page.

Acceptance: `scripts/site_snippets.py --check` compiles the README example and fails on its mutation; `site_gen.py --check`, `site_i18n.py --check`, `site_check.py --sources` pass; `scripts/check-examples.sh` passes; no file under `crates/` or `runtime/` changed in M1.

## M2 `mint check --deny-warnings` on a fresh project

1. **Decide from the code** (M0.2) what a known diagnostic of an unmodified vendored file is: the author cannot edit the file, the compiler already recognises these exact lines (D018, D021) and already removes their fix. Options to weigh and record: (a) still print them as warnings but leave them out of what `--deny-warnings` counts; (b) do not print them one by one, print one summary line; (c) leave as is and document. The choice must keep an unknown error in a vendored file an error, and must keep `--message-format json` parseable.
2. **Implement** the choice in `crates/mint-cli/src/check.rs` only. `mint build --deny-warnings` is not changed (it never ran the analyzer).
3. **Fixture and negative control.** A test that creates a project with `mint init`, runs the real `mint check --deny-warnings` with the real luau-lsp and expects exit 0; and the control: the same project with a real warning in user code (a Mint lint at `warn`, and separately a Luau warning if one can be produced honestly) still exits 1 with `--deny-warnings` and 0 without. Where the real tools are missing the test says "skipped" and why, as the existing real-tool tests do; a unit test of the counting rule runs everywhere.
4. **Documents.** `docs/DECISIONS.md`; `docs/ERRORS.md` if a catalog text changes (through `data/errors.json` and its generator, `--check` passing); the CLI reference of the site (generated from `site/data/reference.json`); `guide/lints`, `project/limits`, `start/layout`, the first-run page if its recorded output changes (`site_firstrun.py` passes); `README.md`.

Acceptance: on a fresh `mint init` project `mint check --deny-warnings` exits 0 and `mint check` prints what the decision says; the negative control fails for the right reason; the gate's existing vendored-diagnostic tests still pass or are updated with the reason.

## M3 `out/.luaurc`

1. **Decide from M0.3 and the records.** Either `mint build` recreates `out/.luaurc` when it is missing (never overwriting an existing file, which the project owns and commits), or, if writing it into every project is wrong by a recorded decision, the smallest rule that is right: recreate it exactly for the projects that are meant to have it, and say in a clear message what happened. The decision names how a project is recognised and what the content is, and is recorded with its how-to-flip.
2. **Implement**, with the file counted and reported like any other written file where that applies, on both targets, and in `--watch`.
3. **Test and negative control.** A project that should have the file: delete it, build, it is back with the expected content, and `mint check` reports what it reported before. A project with its own edited `out/.luaurc`: a build leaves it byte for byte. The control for the decision's other branch (a project that must not get the file does not get it), and a control that fails when the write is removed.
4. **Documents.** `docs/DECISIONS.md`; `docs/LANGUAGE.md` (the sentence about `out/.luaurc`); `README.md`; the site pages `start/layout` and `start/first-project` (the sentences added in the docs-site round that say a build does not write the file again) and whatever `site_firstrun.py` compares; Thai pages as in M1.5.

Acceptance: the test and its controls pass; `site_firstrun.py` passes; the statement "`out/` is rebuilt from `src/`" in the site is true as written or is reworded to what is true.

## M4 Wrap-up

1. Decisions logged; `docs/PROGRESS.md` resume point; the Deferred list below filled in; the site's review list regenerated (`python3 scripts/site_i18n.py --review`).
2. One full gate (`scripts/check-all.sh`), green. Push; a new pull request from the round's branch. CI green on the pushed head, or, while GitHub starts no job for this account (the billing block reported at the end of the docs-site round), the full local gate stands in and the report says so. Do not merge.

## Deferred / simplified (agent fills in)

List what was not done and why. A blocker never skips a milestone: reorder or simplify and log it.

Filled in at the end of the round:

- **M3 is not "always recreate".** The plan allowed for this: M0.3 measured that a strict `out/.luaurc` in every project turns strict mode on where nobody asked (`examples/arena`: 0 → 8 errors). The file is written again only for a `typeStrict = true` project, and `mint init` now writes that key (D177). **Not covered:** a project created by an earlier `mint init` (`typeStrict = false`); its owner changes one line. No migration, no warning, was added for it, because nothing in such a project tells it apart from one that never wanted strict mode.
- **M2 hides the line of each vendored finding.** One `note:` line per library replaces 15 drawn warnings (D176). The lines are in D018 and D021, not in the output. `mint lsp` was not changed.
- **`TableUtil` stays unreachable from `.mint`.** The document was corrected to the code (M1.2), as the plan's scope says; making the module importable is a language change and was not done.
- **`docs/REPLICATION_R2.md`: found beyond the reported sentence.** Section 5 and the site said the client repeats `Ready` "until the first batch arrives"; the code sends all ten. Corrected in both. The stale "never ran in Studio" paragraph was replaced by a summary of `docs/STUDIO_TODO.md`, which stays the record.
- **Thai pages.** Seven pages had English changes; each was re-translated in the changed sentences and re-stamped, so none shows the stale banner. All 43 Thai pages remain unreviewed by a native reader, as before.
- **Not done, out of scope as planned:** `--help`, `--watch` in the usage text, `allowFakeVendor` (now documented as read by no code), the owner's two spellings, `mint doctor` with Rojo 7.7.0, the untranslated `reference/language` page.
- **CI.** GitHub starts no job for this account (billing). The full local gate stands in; see the gate line in `docs/PROGRESS.md`.

## Final report (at most 15 lines)

Milestones done and not done; the Deferred list; the gate result; what the owner must run by hand (fish syntax).
