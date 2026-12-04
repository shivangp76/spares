#!/usr/bin/env bash
# Gets what the comparison of Weavon with pandoc needs (see README.md), into $WEAVON_EVAL_DIR
# (~/.cache/weavon-eval by default):
#
# - pandoc of the server's version (`PANDOC_VERSION` in scripts/setup_vps.sh) as `server`, and of the
#   version Weavon follows as `base`, from pandoc's releases;
# - Weavon's source at REF (its latest release by default), its CLI as `compat/pandoc` (Weavon
#   behaves as pandoc when called `pandoc`), and its WebAssembly module, which needs a rustup
#   toolchain with the `wasm32-unknown-unknown` target;
# - versions.json, which the other scripts read.
#
#   scripts/weavon_eval/setup.sh [REF]
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
eval_dir=${WEAVON_EVAL_DIR:-$HOME/.cache/weavon-eval}
mkdir -p "$eval_dir"
cd "$eval_dir"

# Downloaded source goes in a directory of its own
if [[ ! -d src/weavon/.git ]]; then
  mkdir -p src
  git clone -q https://github.com/weavon/weavon src/weavon
fi
git -C src/weavon fetch -q --tags origin
ref=${1:-$(git -C src/weavon tag --sort=-v:refname | head -n1)}
echo "==> Weavon $ref"
git -C src/weavon checkout -q "$ref"
commit=$(git -C src/weavon rev-parse HEAD)

CARGO_TARGET_DIR="$eval_dir/target" cargo install --locked --quiet \
  --path src/weavon/crates/weavon-cli --root "$eval_dir/bin"
mkdir -p compat
ln -sf ../bin/bin/weavon compat/pandoc
base_version=$(compat/pandoc --version | sed -n 's/^pandoc //p' | head -n1)

# Homebrew's cargo can come first on PATH and has no wasm target: use rustup's stable
toolchain=$(rustup run stable rustc --print sysroot)/bin
rustup target add --toolchain stable wasm32-unknown-unknown >/dev/null
PATH="$toolchain:$PATH" RUSTC="$toolchain/rustc" CARGO_TARGET_DIR="$eval_dir/target-wasm" \
  "$toolchain/cargo" build --release --locked --quiet \
  --manifest-path src/weavon/crates/weavon-wasm/Cargo.toml --target wasm32-unknown-unknown
wasm="$eval_dir/target-wasm/wasm32-unknown-unknown/release/weavon_wasm.wasm"

server_version=$(sed -n 's/^PANDOC_VERSION="\(.*\)"$/\1/p' "$here/../setup_vps.sh")
case "$(uname -s)-$(uname -m)" in
Darwin-arm64) asset() { echo "pandoc-$1-arm64-macOS.zip"; } ;;
Darwin-x86_64) asset() { echo "pandoc-$1-x86_64-macOS.zip"; } ;;
Linux-aarch64) asset() { echo "pandoc-$1-linux-arm64.tar.gz"; } ;;
Linux-x86_64) asset() { echo "pandoc-$1-linux-amd64.tar.gz"; } ;;
*)
  echo "No pandoc release for $(uname -s)-$(uname -m)" >&2; exit 1
  ;;
esac
for pair in "server:$server_version" "base:$base_version"; do
  name=${pair%%:*} version=${pair#*:}
  if [[ ! -x "pandoc-$version/bin/pandoc" ]]; then
    echo "==> pandoc $version"
    file=$(asset "$version")
    tmp=$(mktemp -d)
    curl -fsSL -o "$tmp/$file" "https://github.com/jgm/pandoc/releases/download/$version/$file"
    case "$file" in
    *.zip) unzip -q "$tmp/$file" -d "$tmp" ;;
    *) tar -xzf "$tmp/$file" -C "$tmp" ;;
    esac
    mkdir -p "pandoc-$version/bin"
    mv "$(find "$tmp" -name pandoc -type f -perm -u+x | head -n1)" "pandoc-$version/bin/pandoc"
    rm -rf "$tmp"
  fi
  ln -sfn "pandoc-$version/bin/pandoc" "$name"
done

cat >versions.json <<EOF
{"server": "$server_version", "base": "$base_version", "weavon": "$ref", "commit": "$commit", "wasm": "$wasm"}
EOF
cat versions.json
echo "Next: python3 -I $here/collect.py"
