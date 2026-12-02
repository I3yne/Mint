#!/usr/bin/env bash
# Byte-for-byte regression oracle for Round 5 (M0.2). Rebuilds every example and
# fixture project and compares against tests/snapshot/manifest.json.
set -euo pipefail
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/mint-bin.sh"
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$ROOT"
source "$ROOT/scripts/check-env.sh"
python3 scripts/mint-snapshot.py check --mint "$mint"
