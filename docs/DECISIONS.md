# Decisions

The implementation plan is authoritative. Entries below record environment discoveries and choices not already fixed by it; each includes how to reverse the choice.

## D001 — Verify tool pins on the actual runner
- Question: The feasibility host was Debian 13 / Node 20; this checkout runs Debian 12 / Node 22. Are pinned tools available?
- Choice: Retain the requested pins where available, use Cargo with at most two jobs, and record exact installed versions. Never silently substitute an unverified tool.
- Reason: Reproducibility and the plan’s resource limits.
- How to flip: Update `scripts/setup-tools.sh` and the toolchain pins together after a successful setup/check run.

## D002 — Retain supplied vendor repositories
- Question: Expected `runtime/vendor` modules are absent, but original owner-supplied sources exist under `vendor/`.
- Choice: Preserve both original directories and copy the exact modules and license texts into `runtime/vendor/`; isolate API differences in Maid/Signal adapters. Do not download a replacement.
- Reason: The owner has supplied the third-party code already.
- How to flip: Owner replaces the runtime copies with approved revisions and records provenance.

## D003 — Restricted-egress tool bootstrap
- Question: How can compilation continue when the pinned Rust endpoint and crate registry are blocked?
- Choice: `setup-tools.sh` tries the normal pinned route first. On this runner it uses SHA-256-verified `arena-rust-toolchain` 1.97.0 wheels and immutable upstream Git source archives for Cargo dependencies. Generated vendor manifests resolve workspace inheritance and omit unused optional/dev dependency graphs; source code is unchanged. Provenance is in each `.mint-source.json`. This is a development fallback, not a byte-identical crates.io supply-chain assertion.
- Reason: Continue autonomously using only allowed hosts, without substituting our own parser or runtime libraries.
- How to flip: Run with `MINT_ALLOW_TOOL_FALLBACK=0` on an unrestricted runner; remove generated `.cargo/config.toml` / vendor directory and use the committed Cargo.lock. `MINT_REQUIRE_PINNED_TOOLS=1` gates acceptance on exact pins.
+
+## D004 — Luau-lsp exact source build
- Question: Release ZIP redirects are blocked. Can the pinned analyzer still be verified?
- Choice: Build luau-lsp 1.70.1 from commit `0382dc76ca9b73df3c8e7c9cd85a8dd493cbd0ae`, with its exact Luau submodule `c0e346edd89066b44dca174c9f54ce84c746a540`. CMake comes from the allowed PyPI registry. Sentry and tests are disabled; the analyzer CLI is built at Release with two jobs.
- Reason: Preserve the exact analyzer version and test real output rather than skip analysis.
- How to flip: Replace `tools/luau-lsp` with the official release asset using the normal setup route.
+
+## D005 — Temporary Lune/Rojo binary fallback
- Question: Exact release assets cannot be downloaded, while runtime/layout tests are needed now.
- Choice: Use the checksum-verified public mirror `madswibejespersen-gif/roblox-lab-tools` for local tests with Lune 0.10.5 and Rojo 7.7.0. Print a warning and write `tools/.binary-fallback.json`; do not claim exact pinned acceptance.
- Reason: These are the upstream authors’ binaries, not replacement implementations. The mirror documents its provenance and its SHA256SUMS pass.
- How to flip: Install official 0.11.1 / 7.7.1 assets and rerun all checks; remove the marker. Exact-version verification remains a release gate.
+
+## D006 — Diagnostic renderer
- Question: miette or ariadne?
- Choice: Start with a small internal diagnostic model and caret renderer with stable codes/fixes, keeping serialization independent of rendering. Add ariadne only if its source database materially improves multi-file rendering.
- Reason: The required output is simple, testable, and must work identically in CLI/JSON/extension; avoid a large optional dependency graph in the restricted bootstrap.
- How to flip: Replace the human renderer while retaining the diagnostic model and golden JSON.
+
+## D007 — API-derived service allowlist
- Question: The API dump tags hundreds of internal classes as Service.
- Choice: Intersect Service-tagged classes with public `GetService` overloads in the retained luau-lsp definitions and exclude deprecated/internal/non-creatable classes. Keep all side facts unverified.
- Reason: Auto-injection must not expose Roblox-script-security or Studio-only services to game code.
- How to flip: Regenerate with an explicitly reviewed public service allowlist after Studio verification.
