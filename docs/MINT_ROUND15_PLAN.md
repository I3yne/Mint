# Round 15 plan: multi-line syntax, diagnostics that show every error, Mint-native checks with routed Luau diagnostics, class types, and completion outside functions

This is a code round. It starts after Round 14 is merged. It fixes problems the owner found while writing real Mint code in Zed, keeps `luau-lsp` as a dependency, and does **not** replace it. It ends with a decision document about the long-term direction of the language server, based on evidence gathered here.

Read first (you have no memory of earlier work if you are a new agent): `docs/MINT_IMPLEMENTATION_PLAN.md` section 0 (operating rules), `docs/MINT_ROUND3_PLAN.md` section 0.2 (test conventions), the top of `docs/PROGRESS.md`, `docs/MINT_ROUND5_PLAN.md` (diagnostics model: certainty, collect-all, one mistake = one error), the LSP rounds' plans and `docs/LSP.md` and `docs/ZED.md`, `docs/MINT_ROUND11_PLAN.md` (help standard, exit-code table in D180), `docs/PROGRESS.md` "Round 14" and `docs/DECISIONS.md` from D180 onward.

Honesty rule applies to every diagnostic text, doc sentence and DECISIONS entry: say what is known, label what is possible, never state a cause or a fix as fact when it is not. Facts about Luau, `luau-lsp`, Rojo, Zed and Roblox come from their docs, their source, or a run; otherwise label them unverified. Causes in section 0 are **hypotheses**; M0 decides.

## 0. What the owner found (the starting evidence)

All of it came from writing a small test project in Zed.

1. **Multi-line braces fail everywhere.** A `{` that continues on the next lines is rejected in a `var` type annotation, in a `var` initializer (a plain table literal), and in a `func` parameter type. Owner's example:
   ```
   var Position: {
       x: numebr,
       y: number
   } = {
       x = 2,
       y = 6
   }

   func move(position: {
       x: number,
       y: number
   })
   ```
   (the example contains a typo, `numebr`; do not mistake the typo's own error for the multi-line problem.) The error is the same in every position, for example:
   `error[MINT0102]: code outside func --> .../src/Hello.mint:5:5 | 5 |     x = 2, | ^ = possible causes (Mint cannot tell which applies; check each): an unterminated string or comment, or a character Luau does not accept, on this line / a statement outside any func; only declarations and `local` statements are allowed at the top level / a misspelled declaration keyword, or a missing or extra `end` above this line`
   Hover shows the same text. Ordinary Luau accepts all of this, so Mint should too. Hypothesis (not proven): the top-level reader is line-based, so the continuation lines are read as separate top-level statements.
2. **Red error lines appear one at a time.** With an error on line 12 and another that should also show on line 20, only line 12 shows; the editor suggests there is a single error. Hypotheses to separate: (a) the parser stops at the first syntax error in a file; (b) Mint pauses type checking while the project does not compile ("type checking is paused" notice) so type errors from `luau-lsp` do not appear; (c) both.
3. **No Luau completion outside functions.** Mint's own completions and snippets appear at top level, but nothing for Luau constructs such as `type`, `export`, type annotations (`var a: `). Completion works inside `func` bodies. (Matches the recorded editor gap that types in `var a: ` are not completed.)
4. **A yellow "never used" warning under the class name** after a build, for classes using `extends System`. It should not appear. Hypothesis: a `luau-lsp` lint on the generated Luau mapped back onto the class line.
5. **Mint has no type for a class.** When a class refers to another class, `luau-lsp` reports `unknown global 'script'` for the generated path (for example `script.x.n`), and the referring class's types are in error. Hypothesis: the generated code reaches other classes through `script`-relative paths that `luau-lsp` can resolve only with a loaded `sourcemap.json`, and generated modules export no type for the class.
6. **Zed popup when `luau-lsp` starts:** `Failed to load sourcemap.json for workspace 'Mint-Test'. You can use the Studio Plugin for DataModel info instead`. Hypothesis: related to 5. Unknown: which process emits it (Mint's own `luau-lsp` child, or another language server in Zed, for example a separately installed Luau extension, analysing the same folder).
7. The owner's reading of 5 and 6: `unknown global 'script'` is only an editor-side message, and a wrong path would fail at run time anyway, so it need not be shown in the editor at all. Owner's design direction (agreed): keep `luau-lsp`, but do not use it as the source of the diagnostics that Mint shows live; show its diagnostics at save or build time instead, and let Mint produce its own fast diagnostics for what Mint knows. Owner's choice for the default: type errors from `luau-lsp` appear **on save**; a setting allows other behaviour.
8. Caution from the supervising chat, to be settled by experiment in M0, not assumed: if the generated code's references to other classes cannot be resolved by `luau-lsp`, the types of those references may silently become `any`, so `typeStrict` would not catch misuse of another class. Hiding the `script` error alone would then hide a real loss of type safety.

## 1. Rules (hard)

- **Branch and PR.** New branch from the latest `main` (Round 14 is merged first), new PR. Do not touch `main`. **Do not merge.** The owner re-runs the gate on their machine and merges with a merge commit only (never squash or rebase; `zed/extension.toml` names the grammar by commit).
- **Accepted red CI job:** `Rust (windows-latest)`, test `strict_luaurc`, `watch_brings_the_file_back_on_the_next_rebuild`, and only that test.
- **Compatibility.** Round 11 characterization tests stay green; exit codes follow D180 (a new code needs a DECISIONS entry and a test); `mint lsp` stdout stays protocol-only; existing diagnostics codes keep their meaning; generated Luau stays **line-preserving** (the source map and run-time tracebacks depend on it); any change to generated output is a deliberate, logged, golden-file change. `vendor/` is never modified.
- **Gate habit.** `bash scripts/check-all.sh > /tmp/gate.log 2>&1; echo "EXIT=$status"` per milestone, with the failure grep reported. Every script that runs `mint` uses the workspace binary, never a stale one from PATH.
- **Red first.** For each problem the owner reported there must be a test that fails on the current code and passes after the fix, or a written reason why a test cannot be made. Use the real `luau-lsp` (1.70.1) and the real Rojo (7.7.0) available in the sandbox where the behaviour depends on them; the stand-in `luau-lsp` is only for protocol tests.
- Do not write facts about Luau, `luau-lsp`, Rojo or Zed from memory. If `luau-lsp` has a command-line analysis mode you want to use as ground truth for what Luau accepts, read how to invoke it from its docs or source and record it.
- Decide design details yourself from this plan and earlier owner answers; record each choice and its reason in DECISIONS; ask the owner only if a choice would break existing behaviour or contradict a decision already made.
- The AI-authorship notice stays on every page and in the README. Docs: keep every sentence true; write a short page or section for each new user-visible thing (the `luauDiagnostics` setting, class type exports if added, the new top-level syntax rules, the new completion contexts). English first; Thai mirrors only for hand-written pages you edit, `reviewed: false`; generated references stay English in both locales.
- Never stop for a blocker: reorder or simplify, log it, skip what truly cannot be done here with a logged reason and list it in the closeout.

## 2. Milestones

**M0. Reproduce and classify (before any fix).** Acceptance: `docs/ROUND15_FINDINGS.md`, one entry per owner observation (section 0, items 1 to 6, plus the caution in 8), each with a red test or a stated reason there is none, the evidence (commands and outputs from real runs in a temp directory), and a classification: bug / by design / missing feature / environment (not Mint's). Must answer from experiments, not reading:
- Which code path produces MINT0102 for the continuation lines; whether the top-level reader tracks brackets across lines.
- Whether the parser stops at the first syntax error in a file, and whether independent errors in different declarations are already collected (Round 5 said collect-all; find what actually happens for the owner's case).
- With the real `luau-lsp` and the real `rojo sourcemap`: does the `script`-relative reference resolve, and what type does `luau-lsp` give a reference to another Mint class under `--!strict`? Does a misspelled member of another class get caught, or is the type `any`? Record the exact results.
- Which process prints "Failed to load sourcemap.json ... Studio Plugin". Check the `luau-lsp` source for that message and under which conditions it is shown (for example how the sourcemap file is located and what happens when it is missing, stale or still being written), and how Mint starts its `luau-lsp` child (arguments, working directory, sourcemap path). If the message can also come from another language server, say so and mark the owner check in section 4.
- Where the "unused variable" warning on the class name comes from, and its exact text and range.
- What Mint pauses when the project does not compile, and what the owner sees as a result.
If an observation cannot be reproduced here, say so; do not fake a reproduction.

**M1. Multi-line constructs everywhere Luau allows them.** Acceptance: a coverage table `docs/ROUND15_SYNTAX.md` listing every construct that can span lines in Luau and every position where Mint accepts Luau text (`var` annotation, `var` initializer, `func` parameters and return type, `type` and `export type` declarations, generics, function types, union and intersection types written across lines, table types and table literals, nested ones, argument lists, method chains, multi-line strings and comments, top-level `local` statements, expressions inside function bodies, anything else you find). For each cell: the same snippet accepted or rejected by the real Luau analysis, and by Mint before and after. Fix Mint so every cell that Luau accepts is accepted, with correct line numbers in diagnostics, the source map and run-time tracebacks, and with line-preserving output. Strings and comments must not confuse bracket tracking. A genuine syntax error (an unclosed brace) must still give one clear, correctly placed error and no trail of follow-up errors. Tests: red first for the owner's three examples, plus one test per table row, plus the existing diagnostics tests unchanged. The typo example (`numebr`) must report that typo as its own, correct diagnostic and nothing else.

**M2. Show every independent error at once.** Acceptance: for a file with several independent errors (syntax errors in different declarations, plus Mint's own semantic errors), the editor receives all of them in one pass, not one at a time, and `mint check` reports them all, while a single mistake still yields a single error (Round 5 rule). If the parser cannot recover safely after a syntax error inside one declaration, recover at declaration boundaries where that is provably safe, and say in the findings which cases still stop at the first error and why. Where the pause of type checking is the reason a second error does not appear (M0), make that visible instead of silent: the notice must say exactly what is paused and why. Tests: multi-error fixtures through the Mint LSP code with the stand-in `luau-lsp`, and through `mint check --message-format json`.

**M3. Mint-native diagnostics, routed Luau diagnostics, and a setting.**
- **Mint-native, fast, on unsaved text:** extend Mint's own checks for what Mint already knows, so they appear while typing and without a build. Candidates, to be decided by evidence of what the compiler already knows cheaply: references to other Mint classes resolving, members and types of declared classes, `service` and `package` names, `@remote` and `@replicated` rules, `require` path resolution. Only report what is certain, following the certainty system (`definite`, `probable`, `possible`; only `definite` may carry a fix). List what you implemented and what you left out and why in DECISIONS.
- **Routed Luau diagnostics:** diagnostics that come from `luau-lsp` are labelled as such (the source field), and delivered according to a setting `luauDiagnostics` with values `live`, `on-save` and `build-only`. **Default: `on-save`** (owner's choice). `build-only` means only `mint check` and `mint build` report them. Use the existing initialization options mechanism that already carries the trace and hint settings (find it in `docs/ZED.md` and the source); validate the value and report an invalid one without crashing.
- **Known false positives:** drop or soften only the cases proven in M0 to be artefacts of the translation (the "never used" warning on a class name for `extends System`; `unknown global 'script'` if and only if M0 proves it is a sourcemap-resolution artefact). Each rule is narrow, listed in a table in the docs with its reason, covered by a test that shows a similar real diagnostic is **not** dropped, and recorded in the trace file when it fires. Never filter by broad pattern.
- **No silent loss of type safety.** If M0 shows cross-class references become `any` while the `script` message is hidden, then hiding it is not acceptable on its own: fix it in M4, or show a clear information diagnostic saying that cross-class types are not being checked.
- Tests: each setting value, the default, an invalid value, the labelling, each filtered case and a near-miss that must still show.

**M4. Types for classes.** Do this if M0 shows missing class types or unresolved cross-class references cause the problems in section 0. Acceptance: the generated Luau exports a type for each class and cross-class references use it in a way `luau-lsp` resolves; verified with the real `luau-lsp`: under `--!strict` a misspelled member of another class is reported, hover shows a real type, and the `unknown global 'script'` message no longer appears for these references (or, if it still must appear, the reason is recorded). Generated output stays line-preserving (put exports where they do not shift lines); golden files updated deliberately and logged; runtime behaviour unchanged (existing runtime tests and Studio probe expectations stay valid). If a correct design is not possible in this round, write down what was tried, the evidence and the options for the owner; do not ship a half-working version.

**M5. The sourcemap popup.** Acceptance: the root cause from M0 is stated with evidence. If it is caused by how Mint starts or feeds its `luau-lsp` (location, timing or staleness of the sourcemap, arguments, working directory), fix it with a test. If it is caused by something outside Mint (another language server in the editor), document it with the exact symptom and the setting or step that avoids it, and mark it as an owner check. Do not hide the message by filtering when the cause is a real failure to load the sourcemap.

**M6. Completion outside functions.** Acceptance: completion is offered at top level and in declaration positions for Luau constructs: type annotation positions after `var name:` and in parameter and return type positions (names of Mint classes, Luau built-in types, and Roblox classes where a reliable source exists), `type` and `export type` declarations, and the relevant keywords at top level. Every offered item is one the compiler would accept in that position; nothing already declared is offered where it would be a duplicate; inserted text is only the name. Where a source of Roblox type names exists in the repo (the API dump used for services) use it; otherwise say what is offered and what is not. Tests with the stand-in `luau-lsp` for each context; ordinary completion elsewhere and `mint lsp` start-up are unchanged.

**M7. Direction document.** Acceptance: `docs/LSP_DIRECTION.md`, short, with evidence: what the experiments in M0 to M5 showed about the limits of relying on `luau-lsp` and about the cost of each option for the future (continue as now, Mint-native checks for what Mint knows plus routed `luau-lsp`, a Mint-owned Luau type checker); what Round 15 did; what remains; what is still unknown. It makes no change of architecture and does not recommend the large option unless the evidence supports it, and says plainly what it could not measure.

**M8. Consistency.** Acceptance: generated references, counts and golden files regenerated; every `--check` passes; docs updated as in section 1; Thai mirrors for edited hand-written pages; the full gate green on the final head; CI green apart from the accepted Windows test; PROGRESS and DECISIONS complete.

## 3. Deferred (not in this round)

A Mint-owned Luau type checker; replacing `luau-lsp`; a Studio-side plugin; inlay hints beyond what exists; `mint lsp` performance on very large projects; Wally and package work; the plugin docs rewrite; the Windows `strict_luaurc` flake; the missing-`rojo` error wording and the empty `plugins =` line from `mint init` (backlog; fold them in only if trivial and say so).

## 4. Owner checks (not verifiable headless)

Run `cargo install --path crates/mint-cli --locked` first, then the gate with the log redirect, then in Zed:
1. The three multi-line examples from section 0 (and a deliberately unclosed brace): no error for valid code; one clear error for the broken one; hover shows the correct diagnostic.
2. A file with two or three unrelated errors on different lines: all of them show red at once.
3. `luauDiagnostics`: default (`on-save`), `live` and `build-only` each behave as the docs say; an invalid value is reported.
4. The yellow "never used" warning under a class name with `extends System` is gone, and a real unused variable still warns.
5. A class referring to another class: no `unknown global 'script'`; a misspelled member of the other class is caught; hover shows a type.
6. The "Failed to load sourcemap.json" popup: gone, or explained. If another Luau language server extension is installed in Zed, say so and try with it disabled.
7. Completion at top level and in type positions (`var a: `, parameter types, `type`, `export`); completion inside functions still works.
8. Nothing that worked before broke: `mint lsp` starts, hover, definition, outline, snippets, inlay hints.

## 5. Process

Sub-checklist per milestone in `docs/PROGRESS.md`; targeted tests between steps; one full gate per milestone with the log redirect and EXIT recorded; commit and push after every step; check CI after each push; loop until every milestone is done or skipped for a logged reason. Stop with CI green (apart from the accepted Windows test) and report; do not merge. Closeout sections: status table per milestone with commit and proof; for each owner observation 1 to 6 the red test that now covers it; the classification table from M0; the syntax coverage table summary; what Mint-native checks were added and which were left out; the false-positive filter table; whether class types were added and the evidence; the sourcemap popup root cause; what could not be verified; the real CI state of the final head; owner checks R15-01..; questions for the owner (only genuine ones).
