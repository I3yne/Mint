#!/usr/bin/env bash
# Tools for the Zed extension checks (scripts/zed_check.py). Idempotent.
#
# On any machine it installs one thing, into tools/python (gitignored):
#   the Python binding of Tree-sitter, which loads the compiled grammar and
#   runs the corpus, highlight and outline tests.
#
# The parser generator is the official `tree-sitter` CLI, version 0.25.10
# (`npm install -g tree-sitter-cli@0.25.10`). It is needed only to regenerate
# tree-sitter-mint/src/parser.c after grammar.js changes.
#
# With MINT_SANDBOX_OFFLINE=1 (a sandbox that reaches GitHub, npm and PyPI but
# not crates.io or release downloads, D003) it also builds from source:
#   tools/tree-sitter-generate   the generator crate of tree-sitter 0.25.10,
#                                the same code the CLI runs, same output
#   zed/.cargo/config.toml       source replacement so `cargo check` and
#                                `cargo test` work for the extension crate on
#                                the host (gitignored)
# Crates come from pinned commits: the cargo-vendor tree in the Firefox
# repository (exact crates.io contents with checksums) and upstream tags for
# the few crates Firefox does not carry. Nothing here is used by a normal
# build; see docs/DECISIONS.md D144.
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$ROOT"
mkdir -p tools

PY_TREE_SITTER=0.27.0
command -v python3 >/dev/null || { echo 'setup-zed-tools: python3 is not on PATH. Install Python 3, then run this script again.' >&2; exit 2; }
if ! PYTHONPATH="$ROOT/tools/python" python3 -c "import tree_sitter, sys; sys.exit(0 if tree_sitter.__version__ == '$PY_TREE_SITTER' else 1)" 2>/dev/null; then
  # Some systems ship Python without pip (Arch and CachyOS: package python-pip).
  if ! python3 -m pip --version >/dev/null 2>&1; then
    cat >&2 <<NOPIP
setup-zed-tools: this Python has no pip (\`python3 -m pip\` fails), so the
Tree-sitter binding (tree-sitter==$PY_TREE_SITTER) cannot be installed into tools/python.
Install pip, then run this script again:
  Arch, CachyOS:   sudo pacman -S python-pip
  Debian, Ubuntu:  sudo apt install python3-pip
  Fedora:          sudo dnf install python3-pip
Nothing was installed or changed.
NOPIP
    exit 2
  fi
  python3 -m pip install --quiet --disable-pip-version-check --upgrade --target tools/python "tree-sitter==$PY_TREE_SITTER"
fi
PYTHONPATH="$ROOT/tools/python" python3 -c "import tree_sitter; print('tree-sitter (Python binding)', tree_sitter.__version__)"

if [[ "${MINT_SANDBOX_OFFLINE:-0}" != 1 ]]; then
  if command -v tree-sitter >/dev/null; then tree-sitter --version; else
    echo 'NOTE: no tree-sitter CLI on PATH; it is needed only to regenerate the parser (npm install -g tree-sitter-cli@0.25.10).'
  fi
  exit 0
fi

# ---- Sandbox only from here ------------------------------------------------
[[ -f tools/env.sh ]] && source tools/env.sh
command -v cargo >/dev/null || { echo 'Run scripts/setup-tools.sh first.' >&2; exit 2; }
WORK=${MINT_ZED_TOOLS_DIR:-/tmp/mint-zed}
mkdir -p "$WORK"

# fetch_at <dir> <owner/repo> <commit> [sparse pattern...]
fetch_at() {
  local dir=$1 repo=$2 sha=$3; shift 3
  if [[ -d "$dir/.git" && "$(git -C "$dir" rev-parse HEAD 2>/dev/null)" == "$sha" ]]; then return; fi
  rm -rf "$dir"; git init -q "$dir"
  git -C "$dir" remote add origin "https://github.com/$repo.git"
  if (($#)); then git -C "$dir" sparse-checkout set --no-cone "$@"; fi
  git -C "$dir" fetch -q --depth 1 --filter=blob:none origin "$sha"
  git -C "$dir" -c advice.detachedHead=false checkout -q FETCH_HEAD
}

# Crates.io packages as vendored by Firefox (third_party/rust, cargo-vendor
# layout). Only the ones the two builds below need are checked out.
FIREFOX_COMMIT=9f5927296df3d987dbbc64de0488b9bba3392eea
FIREFOX_CRATES="adler2 aho-corasick anyhow autocfg bitflags cfg-if crc32fast displaydoc equivalent
  flate2 form_urlencoded hashbrown heck icu_collections icu_locale_core icu_normalizer
  icu_normalizer_data icu_properties icu_properties_data icu_provider id-arena idna idna_adapter
  indexmap itoa leb128fmt litemap log memchr miniz_oxide once_cell percent-encoding
  pin-project-lite pin-utils potential_utf proc-macro2 quote regex regex-automata regex-syntax
  rustc-hash semver serde serde_core serde_derive serde_json shlex simd-adler32 slab smallvec
  stable_deref_trait syn synstructure thiserror thiserror-impl tinystr unicode-ident url
  utf16_iter utf8_iter utf_types writeable yoke yoke-derive zerofrom zerofrom-derive zerotrie
  zerovec zerovec-derive zmij"
patterns=()
for crate in $FIREFOX_CRATES; do patterns+=("/third_party/rust/$crate/"); done
fetch_at "$WORK/firefox" mozilla-firefox/firefox "$FIREFOX_COMMIT" "${patterns[@]}"
VENDOR="$WORK/firefox/third_party/rust"
# Firefox carries local changes in a few vendored crates without updating
# their checksum lists, which a cargo directory source refuses. These copies
# feed a host-side compile check only, so the per-file lists are dropped.
python3 - "$VENDOR" <<'EOF'
import hashlib, json, pathlib, sys
for crate in sorted(pathlib.Path(sys.argv[1]).iterdir()):
    path = crate / ".cargo-checksum.json"
    data = json.loads(path.read_text())
    stale = [name for name, digest in data["files"].items()
             if not (crate / name).exists() or hashlib.sha256((crate / name).read_bytes()).hexdigest() != digest]
    if stale:
        data["files"] = {}
        path.write_text(json.dumps(data))
        print(f"NOTE: {crate.name}: {len(stale)} file(s) differ from the checksum list; list dropped")
EOF

# Upstream sources for crates Firefox does not carry, or carries at a version
# the builds cannot use. Each is pinned to the commit of the named tag.
fetch_at "$WORK/src/tree-sitter" tree-sitter/tree-sitter da6fe9beb4f7f67beb75914ca8e0d48ae48d6406        # v0.25.10
fetch_at "$WORK/src/indoc" dtolnay/indoc 4bfa29fcde487bd57c61db452773fff50f20c819                          # 2.0.5
fetch_at "$WORK/src/topological-sort" gifnksm/topological-sort-rs 77dfea844188db5d275959db0a128b3c0774ca80 # v0.2.2
fetch_at "$WORK/src/streaming-iterator" sfackler/streaming-iterator 69069dc9e46facef6caa79ee48e47420de92633d # 0.1.9
fetch_at "$WORK/src/smallbitvec" servo/smallbitvec 2d1780f953c7325c1e5a999ecbc19231735dc42c               # v2.5.3
fetch_at "$WORK/src/cc" rust-lang/cc-rs 171f8f64698226b88c1971afc50a4b7fcdd3ff74                           # cc-v1.4.5
# tree-sitter-generate needs `url` on Windows only; cargo still resolves it.
mkdir -p "$WORK/src/url-stub/src"
printf '[package]\nname = "url"\nversion = "2.5.4"\nedition = "2021"\n\n[features]\nserde = []\n' > "$WORK/src/url-stub/Cargo.toml"
echo '//! Stub: tree-sitter-generate uses `url` on Windows only.' > "$WORK/src/url-stub/src/lib.rs"

if [[ ! -x tools/tree-sitter-generate ]]; then
  mkdir -p "$WORK/generate/src" "$WORK/generate/.cargo"
  cat > "$WORK/generate/Cargo.toml" <<EOF
[package]
name = "mint-tree-sitter-generate"
version = "0.0.0"
edition = "2021"
publish = false

[workspace]

[[bin]]
name = "tree-sitter-generate"
path = "src/main.rs"

[dependencies]
tree-sitter-generate = { path = "$WORK/src/tree-sitter/cli/generate" }

[patch.crates-io]
indoc = { path = "$WORK/src/indoc" }
topological-sort = { path = "$WORK/src/topological-sort" }
streaming-iterator = { path = "$WORK/src/streaming-iterator" }
smallbitvec = { path = "$WORK/src/smallbitvec" }
cc = { path = "$WORK/src/cc" }
url = { path = "$WORK/src/url-stub" }

[profile.release]
opt-level = 2
debug = false
EOF
  cat > "$WORK/generate/.cargo/config.toml" <<EOF
[source.crates-io]
replace-with = "mint-zed"
[source.mint-zed]
directory = "$VENDOR"
[net]
offline = true
EOF
  cat > "$WORK/generate/src/main.rs" <<'EOF'
//! `tree-sitter generate --abi <abi>` without the rest of the CLI: the same
//! library call, so the same parser.c.
use std::path::Path;

fn main() {
    let mut args = std::env::args().skip(1);
    let (Some(directory), Some(abi)) = (args.next(), args.next().and_then(|v| v.parse::<usize>().ok())) else {
        eprintln!("usage: tree-sitter-generate <grammar directory> <abi>");
        std::process::exit(2);
    };
    if let Err(error) = tree_sitter_generate::generate_parser_in_directory(Path::new(&directory), None, None, abi, None, None) {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
EOF
  (cd "$WORK/generate" && CARGO_TARGET_DIR="$WORK/target-generate" cargo build --release -q 2>&1 | grep -E '^(error|warning: unused)' || true)
  cp "$WORK/target-generate/release/tree-sitter-generate" tools/tree-sitter-generate
fi
echo "tools/tree-sitter-generate: built from tree-sitter v0.25.10 source"

# ---- zed_extension_api 0.7.0 and its dependencies, for a host cargo check ---
fetch_at "$WORK/src/zed" zed-industries/zed c4d75ea6d5887aee82e67888a1ac21e3bf9ccbdb /crates/extension_api/   # zed_extension_api 0.7.0
fetch_at "$WORK/src/wit-bindgen" bytecodealliance/wit-bindgen d8994a329a74f6eb96c080b42765e42af6ef5be6         # v0.41.0
fetch_at "$WORK/src/wasm-tools" bytecodealliance/wasm-tools 3b3e1ac6c309c807a956ffffb8276a621a0a50fa           # v1.227.1
fetch_at "$WORK/src/prettyplease" dtolnay/prettyplease c971184fa8c5ef5a2828196e35bd99469455b46b                # 0.2.37
fetch_at "$WORK/src/unicode-xid" unicode-rs/unicode-xid 0aeadace2aa539b1488266c9a17f5c695c5faace               # 0.2.6
fetch_at "$WORK/src/spdx" EmbarkStudios/spdx 409883c8f92891aebb6ce6d0d64eaf636d13b755                          # 0.10.8
fetch_at "$WORK/src/cargo-auditable" rust-secure-code/cargo-auditable c65785507fa785f21a4971c2914ba3dd30575992 # auditable-serde 0.8.0
fetch_at "$WORK/src/hashbrown" rust-lang/hashbrown b751eef8e99ccf3652046ef4a9e1ec47c1bfb78d                    # v0.15.5
fetch_at "$WORK/src/foldhash" orlp/foldhash 6822931d0ae7cd90accbd176acb65db7e83466cf                           # v0.1.5
fetch_at "$WORK/src/futures-rs" rust-lang/futures-rs 1e052816b09890925cfdfcbe8d390cdaae5e4c38                  # 0.3.31
# The published crate has these two lines resolved; the repository copies inherit
# them from workspace roots that are not checked out.
api="$WORK/src/zed_extension_api"
rm -rf "$api"; cp -r "$WORK/src/zed/crates/extension_api" "$api"
python3 - "$api/Cargo.toml" "$WORK"/src/futures-rs/futures*/Cargo.toml <<'EOF'
import re, sys
for path in sys.argv[1:]:
    text = open(path).read()
    text = text.replace("edition.workspace = true", 'edition = "2021"')
    text = re.sub(r"\n\[lints\]\nworkspace = true\n", "\n", text)
    open(path, "w").write(text)
EOF
mkdir -p zed/.cargo
{
  cat <<EOF
# Generated by scripts/setup-zed-tools.sh (sandbox only, gitignored).
[source.crates-io]
replace-with = "mint-zed"
[source.mint-zed]
directory = "$VENDOR"
[net]
offline = true

[patch.crates-io]
zed_extension_api = { path = "$api" }
wit-bindgen = { path = "$WORK/src/wit-bindgen/crates/guest-rust" }
wit-bindgen-rt = { path = "$WORK/src/wit-bindgen/crates/guest-rust/rt" }
wit-bindgen-rust-macro = { path = "$WORK/src/wit-bindgen/crates/guest-rust/macro" }
wit-bindgen-core = { path = "$WORK/src/wit-bindgen/crates/core" }
wit-bindgen-rust = { path = "$WORK/src/wit-bindgen/crates/rust" }
wit-parser = { path = "$WORK/src/wasm-tools/crates/wit-parser" }
wit-component = { path = "$WORK/src/wasm-tools/crates/wit-component" }
wasm-metadata = { path = "$WORK/src/wasm-tools/crates/wasm-metadata" }
wasmparser = { path = "$WORK/src/wasm-tools/crates/wasmparser" }
wasm-encoder = { path = "$WORK/src/wasm-tools/crates/wasm-encoder" }
prettyplease = { path = "$WORK/src/prettyplease" }
unicode-xid = { path = "$WORK/src/unicode-xid" }
spdx = { path = "$WORK/src/spdx" }
auditable-serde = { path = "$WORK/src/cargo-auditable/auditable-serde" }
hashbrown = { path = "$WORK/src/hashbrown" }
foldhash = { path = "$WORK/src/foldhash" }
topological-sort = { path = "$WORK/src/topological-sort" }
EOF
  for crate in futures futures-core futures-util futures-channel futures-io futures-sink futures-task futures-macro futures-executor; do
    echo "$crate = { path = \"$WORK/src/futures-rs/$crate\" }"
  done
} > zed/.cargo/config.toml
echo "zed/.cargo/config.toml: zed_extension_api 0.7.0 resolves from $WORK"
