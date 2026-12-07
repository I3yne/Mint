#!/usr/bin/env bash
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/check-env.sh"
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$ROOT"
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$ROOT/target}
export CARGO_BUILD_JOBS=2
command -v cargo >/dev/null || { echo 'Run scripts/setup-tools.sh first.' >&2; exit 2; }
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/mint-bin.sh"
bash scripts/check-mint-bin.sh
printf '\n== Toolchain ==\n'; rustc --version; cargo --version
if [[ -f .cargo/config.toml ]]; then echo 'WARNING: .cargo/config.toml is present; dependencies come from the sandbox Git-source vendor tree, not crates.io (D003). Delete .cargo/ for the normal crates.io path.' >&2; fi
echo 'Sandbox fallback tool versions are owner-approved; pinned versions are a local owner verification.'
cargo fmt --all -- --check
cargo clippy -j2 --workspace --all-targets -- -D warnings
# The offline Rust distribution intentionally omits rustdoc. There are no doctests.
cargo test -j2 --workspace --lib --bins --tests
before=$(find data -type f -name '*.json' -print0 | sort -z | xargs -0 sha256sum)
python3 scripts/gen-data.py
python3 scripts/gen-errors.py --check
python3 scripts/check-panic-allowlist.py --check
python3 scripts/gen-extension-grammar.py --check
# The Zed extension (Round 7): grammar, queries, manifest. Needs
# scripts/setup-zed-tools.sh once. A check whose tool is missing prints SKIP.
python3 scripts/zed_check.py
# The snippets of the Zed extension, expanded and passed through `mint check`
# with the real luau-lsp (Round 8 M1). CI runs the same expansions with `mint build`.
cargo test -j2 -p mint-cli --test zed_snippets -- --ignored
# Completion and signature help inside function bodies through `mint lsp`
# with the real luau-lsp (Round 8 M3). CI runs the same sessions against the
# stand-in (`lsp_body`).
cargo test -j2 -p mint-cli --test lsp_body_real -- --ignored
cargo test -j2 -p mint-cli --test lsp_hints_real -- --ignored
# `typeStrict = true` through `mint check` and `mint lsp` with the real luau-lsp
# (Round 9 M1). CI runs the argument handover against the stand-in.
cargo test -j2 -p mint-cli --test type_strict_real -- --ignored
# Round 10: a project of the real `mint init` under the real luau-lsp (D176, D177).
cargo test -j2 -p mint-cli --test check_fresh_real -- --ignored
# The owner's item-1 regression: a fresh project with a Wally-style Packages
# tree, `mint packages sync` having run, must report the unmapped realm folder
# with the exact snippet (and pass once the mapping exists). Needs real rojo.
cargo test -j2 -p mint-cli --test packages_rojo_mapping -- --ignored
# Round 15 + Round 15B + Round 15C + Round 15D real-tool checks (luau-lsp + rojo + lune): Observations 1, 4, 5, 6, Caution 8, M1–M4, Round 15B A–D + Step 2 + Step 4, Round 15C inlay hints, and Round 15D whole-language completion/navigation.
cargo test -j2 -p mint-cli --test round15_real -- --ignored
cargo test -j2 -p mint-cli --test round15b_real -- --ignored
cargo test -j2 -p mint-cli --test round15c_real -- --ignored
cargo test -j2 -p mint-cli --test round15d_real -- --ignored
after=$(find data -type f -name '*.json' -print0 | sort -z | xargs -0 sha256sum)
[[ "$before" == "$after" ]] || { echo 'Generated data was stale; regenerate and review it.' >&2; exit 1; }
bash scripts/check-slice.sh
bash scripts/check-snapshot.sh
bash scripts/check-rojo-probe.sh
bash scripts/check-rojo-project.sh
bash scripts/check-lifecycle.sh
# Round 9 M2: runtime explain reports on built code in Lune; release carries none of it.
bash scripts/check-r9-errors.sh
bash scripts/check-r9-entry.sh
bash scripts/check-r9-lints.sh
bash scripts/check-signals.sh
bash scripts/check-scheduler.sh
bash scripts/check-r3-static-scheduler.sh
bash scripts/check-r3-system-layers.sh
bash scripts/check-r3-system-shutdown.sh
bash scripts/check-r3-system-phase.sh
bash scripts/check-r3-system-emitter.sh
bash scripts/check-r3-system-basic-build.sh
bash scripts/check-r3-system-bootstrap.sh
bash scripts/check-r3-system-report.sh
bash scripts/check-r3-system-cycle.sh
bash scripts/check-r3-system-golden.sh
bash scripts/check-r3-singleton-runtime.sh
bash scripts/check-r3-singleton-server.sh
bash scripts/check-schedule-e2e.sh
bash scripts/check-startup.sh
bash scripts/check-tags.sh
bash scripts/check-data.sh
# check-builtins-runtime runs the complete runtime harness, including the facade
# test that reads generated combat output. The `mint` binary was built by
# scripts/mint-bin.sh at the top of this gate (fresh checkouts included).
"$mint" build examples/combat --mode debug >/dev/null
bash scripts/check-builtins-runtime.sh
bash scripts/check-builtins-e2e.sh
bash scripts/check-pool.sh
bash scripts/check-plugins.sh
bash scripts/check-input.sh
bash scripts/check-component.sh
bash scripts/check-bench-paths.sh
if [[ -f tests/runtime/run.luau ]]; then lune run tests/runtime/run.luau; fi
if [[ -f scripts/check-replication.sh ]]; then bash scripts/check-replication.sh; fi
bash scripts/check-r3-component-spike.sh
bash scripts/check-r3-component-runtime.sh
bash scripts/check-r3-component-descriptors.sh
bash scripts/check-r3-arena.sh
bash scripts/check-r4-interface.sh
bash scripts/check-r4-owned.sh
bash scripts/check-r5-binding.sh
bash scripts/check-r6-measure.sh
bash scripts/check-r7-narrowing.sh
bash scripts/check-r8-arena.sh
bash scripts/check-r9-arena-probe.sh
bash scripts/check-r9-studio.sh
if [[ -f extension/package.json ]]; then (cd extension && npm ci --ignore-scripts && npm test && npm run package); fi
# The documentation site (site/): generators, snippets, locale rules, build,
# built-HTML checks. About a minute; needs npm, which the extension step needs too.
bash scripts/check-site.sh
if [[ -f scripts/check-examples.sh ]]; then bash scripts/check-examples.sh; fi
# The probe's synchronisation, including the negative control that proves a fixed
# wait cannot pass the slow-client scenario. Cheap (Lune, fake clock) and the only
# thing standing between the pack and a set of sleeps that look like a protocol.
if [[ -f scripts/check-probe-protocol.sh ]]; then bash scripts/check-probe-protocol.sh; fi
# The other two session-A controls. `check-replica-facade` rebuilds the example with
# each emission the generated replica facade was missing and requires the harness to
# fail on the specific assertion, so "the client knows every replicated class" and
# "a Startup handler can connect a signal" are claims about the generator rather than
# about a hand-written spec. `check-probe-settle` does the same for the settle policy:
# it restores the 0.1 s threshold and the script-start clock and requires the
# session-A frame trajectory to fail.
if [[ -f scripts/check-replica-facade.sh ]]; then bash scripts/check-replica-facade.sh; fi
if [[ -f scripts/check-probe-settle.sh ]]; then bash scripts/check-probe-settle.sh; fi
# The session-A reproduction, as a gate: the real probes on the real generated `out/`
# with two mock clients, and a negative control for each root cause found in session
# A (the window at Collect, the rawset write, the debug-proxy rawget, the splitter's
# mask slot). Needs the debug build above.
if [[ -f scripts/check-session.sh ]]; then bash scripts/check-session.sh; fi
bash scripts/measure-analyzer.sh
echo 'All enabled checks passed.'
