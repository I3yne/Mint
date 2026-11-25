#!/usr/bin/env bash
# Byte-for-byte regression oracle for Round 5 (M0.2). Rebuilds every example and
# fixture project and compares against tests/snapshot/manifest.json.
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$ROOT"
source "$ROOT/scripts/check-env.sh"
MINT_BIN=${MINT:-}
if [[ -z "$MINT_BIN" ]]; then
  if [[ -x "$CARGO_TARGET_DIR/debug/mint" ]]; then MINT_BIN="$CARGO_TARGET_DIR/debug/mint"; else MINT_BIN="$(command -v mint)"; fi
fi
if [[ ! -x "$MINT_BIN" ]]; then cargo build -q -j2 --bin mint; MINT_BIN="$CARGO_TARGET_DIR/debug/mint"; fi
python3 scripts/mint-snapshot.py check --mint "$MINT_BIN"
