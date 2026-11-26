# Round 7.1 plan: results of the first Zed sitting

Scope: a small round after the owner ran the Zed sitting of Round 7 (Z01..Z10 in `docs/ZED.md`). One item was partial (Z09), one set of steps was unsafe (Z07), the docs still say the extension never ran in Zed, and Round 7 left three findings about the server. This round finds out what Z09 really is, fixes or documents it, brings the docs and scripts in line with the sitting, and deals with the three server findings.
Rules: `docs/MINT_IMPLEMENTATION_PLAN.md` section 0 and `docs/MINT_ROUND3_PLAN.md` section 0.2 apply in full: sub-checklist in `docs/PROGRESS.md`, targeted tests between steps, one full gate (`scripts/check-all.sh`) per milestone, commit and push after every step, never stop because of a blocker (reorder, or decide and simplify and log it under Deferred / simplified). Every fix has a negative control. `Cargo.lock` is not touched unless a build requires it.

Out of scope: completion, new editor features, the VS Code extension (legacy, untouched), publishing to the Zed registry, runtime strictness (Round 8).

## The owner's sitting (input to this round)

Zed 1.29.3, Linux (Arch/CachyOS), mint 0.1.0, luau-lsp 1.70.1, dev extension installed. The terminal command on that system is `zeditor`, not `zed`.

| Item | Result |
|---|---|
| Z01 to Z06 | pass, exactly as expected |
| Z07 | pass: the text "`mint` was not found on PATH ..." appears in Zed's UI under "Language server mint-lsp" (no popup; a button and text at the bottom) |
| Z07 steps | unsafe: running the `mv` block twice left `$mint_path` empty, and the file could not be restored by the written steps |
| Z08 | pass |
| Z09 | **partial**: `BrokenOne.mint` and `BrokenTwo.mint` show their MINT0320 errors, but the luau-lsp type error on line 8 of `TypeMismatch.mint` does **not** show while the two broken files are in the project. It comes back when they are removed. `docs/ZED.md` and `scripts/zed-sitting.py expect` both say it must still show |
| Z10 | pass |

## M1 Z09 root cause

1. Read the real rule in the server; do not assume. Start from the test `while_mint_reports_an_error_the_last_findings_do_not_point_at_moved_lines` and the code it covers. Record how luau-lsp findings are kept, cleared or withheld while the project does not compile, and what each of these does to them: an error appearing, a document opening, a document closing, a watched-file change, a stale `out/`.
2. Find why the scripted run (`scripts/zed-sitting.py expect`) keeps the `TypeMismatch.mint` finding and Zed does not. Write a test that reproduces Zed's likely sequence and vary one thing at a time:
   - files created on disk while the server runs, then `didOpen`;
   - a preview tab replacing `TypeMismatch.mint`, which sends `didClose`;
   - `workspace/didChangeWatchedFiles`, if the server uses it;
   - a stale `out/` while the build fails.
3. Report what is true, with the test as evidence.
4. Decide:
   - if the withholding is intended: fix `docs/ZED.md` and the expectation script, and add an information diagnostic that says type checking is paused because Mint still reports N errors in the project;
   - if it is a bug: fix it, with a regression test and a negative control.
5. Either way, a type error must never disappear silently.

Acceptance: the rule is written down from the code; a test reproduces the owner's observation, and the variations show which single thing causes it; the decision is logged in DECISIONS; after the change, no sequence in the test leaves an open document without either its type errors or a visible statement that type checking is paused; `scripts/zed-sitting.py expect` and `docs/ZED.md` agree with the server.

## M2 Docs and scripts

1. `docs/ZED.md`: record the Z01..Z10 results. Status "verified on Zed 1.29.3, Linux" for the items that passed; Z09 per M1. Remove the "never run in Zed" claims that are now false; keep what is still unverified.
2. Mention both `zed` and `zeditor`.
3. Rewrite Z07 so it is safe to repeat: no `mv` of the real binary. Use the `binary.path` setting pointing at a file that does not exist, or a guarded restore that prints the path first and refuses an empty path.
4. Prerequisites: add python-pip and `scripts/setup-zed-tools.sh`. `setup-zed-tools.sh` detects a missing pip and says so plainly instead of failing with "No module named pip".
5. `scripts/check-all.sh` prints the setup hint when the Python binding is missing (it already does; keep it, and prove it).
6. The bracket count in the docs (1363 against 1361): generate the numbers instead of writing them by hand, if possible.

Acceptance: no sentence in `docs/ZED.md`, `README.md` or `docs/PROGRESS.md` (Round 7.1 part) claims the extension was never run; nothing claims as verified what the sitting did not show; the Z07 steps can be run twice in a row without losing the `mint` program; a run of `setup-zed-tools.sh` without pip ends with a plain message and a non-zero status (tested); the numbers in the check table of `docs/ZED.md` come from the check and a test fails when they differ.

## M3 Server findings from Round 7

1. Hover on a keyword (`if`, `then`, `end`) shows the type of the enclosing function. It should answer nothing.
2. Hover on a parameter in the `func` line answers nothing. Map it if the source map can; otherwise document it.
3. A file with two unknown names reports only the first. Report all independent ones if the checker can continue; otherwise document it with the reason.

Acceptance: each fix has a test and a negative control (the test fails without the fix); each item that is not fixed is under Deferred with the reason, and `docs/LSP.md` and `docs/ZED.md` say what the server does.

## Deferred / simplified (agent fills in)

List what was not done and why. A blocker never skips a milestone: reorder or simplify and log it.

## Final report (at most)

Milestones done and not done; the Deferred / simplified list; the verdict of M1 with the evidence; what the owner must re-run in Zed (fish syntax, at most 10 lines; the command is `zeditor`).
