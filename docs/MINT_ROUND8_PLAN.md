# Round 8 plan: snippets, completion and inlay hints (Zed and `mint lsp`)

Scope: editor features on top of Round 6 (`mint lsp`) and Round 7 (Zed extension). Compile-time and editor side only; provable with `cargo test`, scripted LSP sessions and the existing Zed checks. What only Zed can show becomes an unrun, self-reporting checklist (Z11 onward) in `docs/ZED.md`. No Studio sitting.
Rules: `docs/MINT_IMPLEMENTATION_PLAN.md` section 0 and `docs/MINT_ROUND3_PLAN.md` section 0.2 apply in full. Round 5 decisions (luau-lsp does type checking; certainty rule; lint levels) apply. The honesty rule extends to editor output: offer a completion or hint only when Mint (or luau-lsp through a reliable mapping) knows it; when unsure, offer nothing rather than a wrong item.

Why this round: the owner uses Zed daily and has no completion or snippets there. The legacy VS Code extension has snippets and schema-driven completion; Zed has neither (Round 7 scoped them out).

Out of scope: runtime error rendering and strictness (Round 9, needs Studio), `mint lsp` performance work on 1,000-class projects, a Mint type checker, publishing, theme work.

## M0 Spike (do first, riskiest assumptions)

1. **Completion on incomplete text.** Typing `player.` makes the Mint text syntactically incomplete, so the check does not compile and (Round 7.1) no generated Luau exists for luau-lsp: the "type checking is paused" state. Measure what happens for completion at a position inside a function body in these cases: line complete and compiling; line ending in `.` or `:`; a half-typed identifier; the project already broken elsewhere. Evaluate options with evidence and log the decision: (a) reuse the last compiled text and patch only the current line when that line contains no Mint-only syntax; (b) ask luau-lsp only after a compile; (c) Mint-side completion only. Report which positions work.
2. **luau-lsp capabilities.** Start the real luau-lsp 1.70.1 and read the `initialize` response and its settings: does it offer `completionProvider`, `signatureHelpProvider`, `inlayHintProvider`? What options control hints? Record the raw capability JSON in PROGRESS.md. If the binary is missing in the sandbox, say so and list the check as an owner step.
3. **Zed side, from the pinned source and docs, not memory.** How an extension provides snippets (file location, format, scopes); how Zed sends completion and inlay hint requests to an extension-provided server and which settings gate them; how `initialization_options` and `binary` settings reach the server. Record file and line references.
4. **Mapping for edits.** Completion items carry text edits and ranges: confirm the source map can map a range from generated Luau back to the `.mint` buffer (column level) and list ranges that map nowhere.

Acceptance: spike note with the measurements, the decision for item 1, the raw capability JSON, the Zed references.

## M1 Snippets

1. Take the snippets of the legacy VS Code extension as the starting list (read them from the repository). Convert to the Zed format found in M0. Do not invent snippets for syntax that does not exist: every snippet must match `docs/LANGUAGE.md`.
2. Scopes: snippets that only make sense at top level of a class file, inside a function body, or as decorators are scoped accordingly if Zed allows it; otherwise note the limit.
3. Test: for each snippet, expand it with its default placeholder values into a template file of the right scope and require `mint check` to accept the result with zero errors. A snippet that cannot pass is removed or fixed, not documented away.

Acceptance: snippet file validates against the Zed format; every snippet passes the expansion test; list of snippets in `docs/ZED.md`.

## M2 Mint-side completion

What the Mint index knows with certainty, nothing else:
1. Decorators after `@` (from the data files used by the compiler), declaration keywords at the positions where the grammar allows them, `local`, `on` handlers with the signal names that exist for the class, `extends`/`use`/`implements`/`has`/`delegates` targets (class names across the project, filtered to the kind that is valid there: Component for `use`, interface for `implements`, and so on).
2. Context filters: completion is computed from the position, never from the whole word list. If the context cannot be determined, return no items.
3. Works while the file has errors and on unsaved text (the index already does, per Round 6).
4. Scripted LSP session tests for each context, including "returns nothing" cases and a project with errors.

Acceptance: tests per context; no item is offered where the compiler would reject it (property test: accept every offered item in its context in a generated project, reuse the Round 5/6 generator where possible).

## M3 luau-lsp completion proxy inside function bodies

Per the M0 decision.
1. Forward completion requests to luau-lsp with the position mapped to the generated file, map items and their text edits back to the `.mint` buffer, drop items whose edits map nowhere, never return an edit that would change a line outside the mapped range.
2. Resolve and signature help only if cheap through the same mapping; otherwise Deferred.
3. When luau-lsp is missing or type checking is paused and M0's decision gives no source, return no items and keep the existing one-time message; do not hide the situation: the paused entry already explains it.
4. Tests with the stand-in luau-lsp for mapping and edge cases; one run against the real luau-lsp if available, otherwise listed for the owner.

Acceptance: scripted tests for member access on a typed value, a local, a project class; "maps nowhere" case; paused-state case.

## M4 Inlay hints

Only if M0 shows luau-lsp offers them; otherwise this milestone becomes a short note under Deferred with the evidence.
1. Proxy luau-lsp hints (type hints, parameter names) for the requested range: map positions back, drop hints that map nowhere or fall on lines with Mint-only syntax where the position would be wrong.
2. Options in `initializationOptions` (documented, off or on by default: decide and log), and the Zed setting that turns hints on, found in M0.
3. A hint is never shown for a Mint-only construct it cannot describe; no invented Mint hints this round.

Acceptance: scripted tests for range requests, unsaved buffer, mapping drop, option off.

## M5 Extension, docs and the Zed sitting

1. Add snippets to the extension; update the manifest test so it checks them; update `docs/ZED.md` (features, settings, limits) and `docs/LSP.md`.
2. Z11 onward in `docs/ZED.md`, all unrun, each with action, expected observation and what to paste back: a snippet expands and tab-stops work; completion after `@`; completion of a class name after `extends`/`use`; member completion inside a function body; completion on a half-typed line (shows the outcome M0 decided, including "nothing"); inlay hints appear and can be switched off. Same report format as Z01 to Z10.
3. Trace follow-up from Round 7.1: `zed-sitting.py trace on` produced no file on the owner's machine. Find out why from Zed's source (does it pass `initialization_options` from the project's `.zed/settings.json`?) and make the trace work, or document the working way. Small; do not let it block the round.

Acceptance: manifest and docs checks pass; Z11 onward exist and nothing in them is claimed verified.

## M6 Wrap-up

1. Gate green (`scripts/check-all.sh`); CI green; panic allowlist unchanged or updated with reasons.
2. Resume point in PROGRESS.md: "Round 8 closed; Zed sitting Z11+ unrun by owner". Record Round 9 (runtime errors with possible causes, `--!strict` forwarding for nil, Studio sitting) in the backlog; do not start it.

## Deferred / simplified (agent fills in)

List what was not done and why. A blocker never skips a milestone: reorder or simplify and log it.

## Final report (at most)

Milestones done and not done; Deferred list; the M0 findings (incomplete-text decision, raw capability JSON); what passed only with the stand-in luau-lsp; what the owner must run by hand (fish, `zeditor`, at most 20 lines).
