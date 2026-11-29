#!/usr/bin/env bash
# The docs site (site/): generated pages are current, every snippet compiles,
# the Thai locale obeys its rules, the site builds, and the built HTML passes
# the quality checks. Needs Node (npm) and a built `mint` (cargo build -p mint-cli).
# Part of scripts/check-all.sh; the "Docs site" job of CI runs the same script.
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/check-env.sh"
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$ROOT"
command -v node >/dev/null || { echo 'check-site: Node is required (site/README.md).' >&2; exit 2; }

printf '\n== Docs site: generated pages, snippets, locale ==\n'
if [[ -f scripts/site_gen.py ]]; then python3 scripts/site_gen.py --check; fi
python3 scripts/site_snippets.py --check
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
