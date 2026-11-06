#!/usr/bin/env bash
# Idempotent pinned installer. Restricted-egress fallback is explicit and marked.
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$ROOT"
mkdir -p tools /tmp/mint-bootstrap
export RUSTUP_HOME=${RUSTUP_HOME:-/tmp/mint-rustup}
export CARGO_HOME=${CARGO_HOME:-/tmp/mint-cargo}
export PATH="$CARGO_HOME/bin:$ROOT/tools:$PATH"
RUST_PIN=1.99.1
FALLBACK=${MINT_ALLOW_TOOL_FALLBACK:-auto}
MARKER=tools/.fallback.json
if ! command -v cargo >/dev/null || ! rustc --version | grep -q "$RUST_PIN"; then
  if [[ -x /tmp/mint-rust/prefix/bin/cargo && "$FALLBACK" != 0 ]]; then
    export PATH="/tmp/mint-rust/prefix/bin:$PATH"
    printf '{"rust":"1.97.0","requestedRust":"1.99.1","reason":"restricted egress"}\n' > "$MARKER"
  elif curl -fsS --connect-timeout 8 --max-time 15 https://static.rust-lang.org/dist/channel-rust-$RUST_PIN.toml -o /tmp/mint-bootstrap/rust-channel.toml; then
    if ! command -v rustup >/dev/null; then
      curl -fsSL --max-time 60 https://github.com/rust-lang/rustup/raw/refs/heads/main/rustup-init.sh -o /tmp/mint-bootstrap/rustup-init.sh
      sh /tmp/mint-bootstrap/rustup-init.sh -y --no-modify-path --profile minimal --default-toolchain "$RUST_PIN" --component rustfmt --component clippy
    fi
    rustup toolchain install "$RUST_PIN" --profile minimal --component rustfmt --component clippy
    rustup default "$RUST_PIN"
  elif [[ "$FALLBACK" != 0 ]]; then
    echo 'WARNING: pinned rustup endpoint unavailable; using explicitly marked offline Rust 1.97.0 fallback.' >&2
    python3 scripts/bootstrap-offline.py rust
    export PATH="/tmp/mint-rust/prefix/bin:$PATH"
    printf '{"rust":"1.97.0","requestedRust":"1.99.1","reason":"restricted egress"}\n' > "$MARKER"
  else
    echo 'Pinned Rust unavailable. Set MINT_ALLOW_TOOL_FALLBACK=1 to opt into the marked fallback.' >&2; exit 1
  fi
fi
# Release asset redirects are blocked on some runners. Try them first; exact
# luau-lsp source is the fallback. Lune/Rojo fallback builds are never silently
# relabeled as the requested versions.
fetch_tool() {
  local repo=$1 tag=$2 asset=$3 binary=$4 version=$5
  if [[ -x "tools/$binary" ]]; then return; fi
  if curl -fL --connect-timeout 8 --max-time 90 "https://github.com/$repo/releases/download/$tag/$asset" -o "/tmp/mint-bootstrap/$asset"; then
    unzip -o "/tmp/mint-bootstrap/$asset" -d tools >/dev/null; chmod +x "tools/$binary"
  fi
}
fetch_tool JohnnyMorganz/luau-lsp 1.70.1 luau-lsp-linux-x86_64.zip luau-lsp 1.70.1 || true
fetch_tool lune-org/lune v0.11.1 lune-0.11.1-linux-x86_64.zip lune 0.11.1 || true
fetch_tool rojo-rbx/rojo v7.7.1 rojo-7.7.1-linux-x86_64.zip rojo 7.7.1 || true
if [[ ! -x tools/luau-lsp ]] && [[ "$FALLBACK" != 0 ]]; then
  python3 scripts/build-luau-lsp.py
fi
if [[ ! -x tools/lune || ! -x tools/rojo ]] && [[ "$FALLBACK" != 0 ]]; then
  echo 'WARNING: exact release binaries unavailable; using checksum-verified source-repository binary mirror (Lune 0.10.5 / Rojo 7.7.0) for local tests only.' >&2
  if [[ ! -d /tmp/mint-tool-mirror/.git ]]; then git clone --depth 1 https://github.com/madswibejespersen-gif/roblox-lab-tools.git /tmp/mint-tool-mirror; fi
  (cd /tmp/mint-tool-mirror && sha256sum -c SHA256SUMS)
  for tool in lune rojo; do
    if [[ ! -x tools/$tool ]]; then
      case $tool in lune) asset=lune-0.10.5-linux-x86_64.zip;; rojo) asset=rojo-7.7.0-linux-x86_64.zip;; esac
      unzip -o "/tmp/mint-tool-mirror/$asset" -d tools >/dev/null; chmod +x "tools/$tool"
    fi
  done
  printf '{"lune":"0.10.5","requestedLune":"0.11.1","rojo":"7.7.0","requestedRojo":"7.7.1","source":"madswibejespersen-gif/roblox-lab-tools","reason":"release asset redirects blocked"}\n' > tools/.binary-fallback.json
fi
# Record and check the actual binaries even when they pre-existed setup.
for spec in "luau-lsp:1.70.1" "lune:0.11.1" "rojo:7.7.1"; do
  tool=${spec%:*}; expected=${spec#*:}
  [[ -x tools/$tool ]] || { echo "Missing $tool $expected" >&2; exit 1; }
  actual=$("tools/$tool" --version)
  if [[ "$actual" != *"$expected"* ]]; then
    [[ "$FALLBACK" != 0 ]] || { echo "Expected $tool $expected, found $actual" >&2; exit 1; }
    echo "WARNING: $tool expected $expected, using $actual" >&2
    printf '{"reason":"one or more tools do not match the pinned versions"}\n' > tools/.binary-fallback.json
  fi
done
# The Git-source vendor tree (.cargo/vendor + .cargo/config.toml) is a
# sandbox-only override: generated, gitignored, and strictly opt-in via
# MINT_SANDBOX_OFFLINE=1. The normal path resolves the committed Cargo.lock
# from crates.io and never touches .cargo/.
if [[ -d .cargo/vendor ]]; then
  echo 'NOTE: .cargo/vendor exists; cargo will use the sandbox Git-source vendor override, not crates.io. Delete .cargo/ to restore the normal path.' >&2
elif ! curl -fsS --connect-timeout 5 --max-time 10 https://index.crates.io/config.json -o /dev/null; then
  if [[ "$FALLBACK" != 0 && "${MINT_SANDBOX_OFFLINE:-0}" == 1 ]]; then
    echo 'WARNING: crates.io index unreachable; MINT_SANDBOX_OFFLINE=1 set — building the Git-source vendor fallback (D003).' >&2
    python3 scripts/bootstrap-offline.py crates
  else
    echo 'error: the crates.io index is unreachable, so dependencies cannot be fetched.' >&2
    echo 'Normal fix: restore network access to crates.io (setup never replaces the registry by default).' >&2
    echo 'Restricted-egress sandboxes only: rerun with MINT_SANDBOX_OFFLINE=1 to opt into the Git-source vendor fallback documented in D003.' >&2
    exit 1
  fi
fi
cat > tools/env.sh <<EOF
export PATH="$ROOT/tools:$(dirname "$(command -v cargo)"):\$PATH"
export CARGO_TARGET_DIR="\${CARGO_TARGET_DIR:-/tmp/mint-target}"
export CARGO_BUILD_JOBS=2
EOF
source tools/env.sh
rustc --version; cargo --version
for tool in luau-lsp lune rojo; do "tools/$tool" --version; done
python3 scripts/gen-data.py
echo 'Setup complete. source tools/env.sh before running cargo directly.'
