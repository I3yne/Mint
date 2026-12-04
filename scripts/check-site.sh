#!/usr/bin/env bash
# The docs site (site/): generated pages are current, every snippet compiles,
# the Thai locale obeys its rules, the site builds, and the built HTML passes
# the quality checks. Needs Node (npm) and cargo.
# The `mint` the checks compile snippets with is built here, first, so this
# script never uses a stale binary: an old `target/debug/mint` (somebody ran
# `cargo install` instead of building this tree) used to win over a freshly
# installed `mint` on the PATH without a word (Round 11, M5b). Building first
# costs seconds when nothing changed and removes the failure mode instead of
# guessing at it from mtimes, which git checkout never preserves anyway.
# Part of scripts/check-all.sh; the "Docs site" job of CI runs the same script.
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/check-env.sh"
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$ROOT"
command -v node >/dev/null || { echo 'check-site: Node is required (site/README.md).' >&2; exit 2; }
command -v cargo >/dev/null || { echo 'check-site: cargo is required to build mint-cli (site/README.md).' >&2; exit 2; }
build_log=$(mktemp)
if ! cargo build -p mint-cli >"$build_log" 2>&1; then
  cat "$build_log" >&2
  rm -f "$build_log"
  echo 'check-site: `cargo build -p mint-cli` failed' >&2
  exit 2
fi
rm -f "$build_log"

printf '\n== Docs site: generated pages, snippets, locale ==\n'
if [[ -f scripts/site_gen.py ]]; then python3 scripts/site_gen.py --check; fi
python3 scripts/site_snippets.py --check
python3 scripts/site_keywords_check.py
if [[ -f scripts/site_firstrun.py ]]; then python3 scripts/site_firstrun.py; fi
python3 scripts/site_i18n.py --check
python3 scripts/site_check.py --sources

printf '\n== Docs site: build ==\n'
(
  cd site
  npm ci --no-audit --no-fund >/dev/null
  rm -rf .vitepress/dist
  start=$(date +%s)
  npm run build
  echo "check-site: vitepress build took $(( $(date +%s) - start )) s"
)
python3 scripts/site_check.py --built

if [[ -f scripts/site_selftest.py ]]; then
  printf '\n== Docs site: every check fails on its mutation ==\n'
  python3 scripts/site_selftest.py
fi
echo 'check-site: ok'
