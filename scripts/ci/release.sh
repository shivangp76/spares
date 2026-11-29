#!/usr/bin/env bash
# Makes a release on this machine: prebuilt CLI and server binaries for Linux and macOS, the web
# app's static bundle and SHA256SUMS.txt, attached to a GitHub Release, then the Homebrew formula
# in shivangp76/homebrew-tap for a stable version:
#
#   scripts/ci/release.sh [--dry-run] <tag> [<rev>]
#
# - `<tag>` is `v<version>`, and every crate's and the web app's version must be `<version>`. A
#   tag with a `-` (`v1.1.0-rc.1`) makes a prerelease and leaves the formula alone.
# - `<rev>` defaults to `main@origin`, and must be on GitHub's `main`. The checks must pass on it
#   first (scripts/ci/check_rev.sh, instant if they have).
# - `--dry-run` builds everything into `$SPARES_CI_HOME/release/<tag>/` and stops there.
#
# It builds in the CI workspace (scripts/ci/in_workspace.sh): macOS's two targets natively and
# Linux's (x86_64 and aarch64, for glibc 2.31 and newer) with cargo-zigbuild. Then
# `gh release create` makes the tag on GitHub at `<rev>` (nothing is pushed from here), and the
# formula update is a commit pushed to the tap with your `gh` credentials. Needs macOS, rustup,
# zig and cargo-zigbuild (`brew install zig`, `cargo install --locked cargo-zigbuild`), bun and
# Homebrew's LLVM, and `gh` signed in.
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
ci_home=${SPARES_CI_HOME:-$HOME/.cache/spares-ci}
targets_mac=(aarch64-apple-darwin x86_64-apple-darwin)
targets_linux=(x86_64-unknown-linux-gnu aarch64-unknown-linux-gnu)

if [[ "${1:-}" == --in-workspace ]]; then
  # Run by in_workspace.sh, in the workspace, holding its lock: builds into $2
  out=$2
  version=$3
  python3 - "$version" <<'PY'
import json, sys, tomllib

expected = sys.argv[1]
root = tomllib.load(open("Cargo.toml", "rb"))
ws_version = root.get("workspace", {}).get("package", {}).get("version")
for crate in ("spares_core", "spares_cli", "spares_server", "spares_frontend", "spares_wasm"):
    v = tomllib.load(open(f"{crate}/Cargo.toml", "rb"))["package"]["version"]
    if isinstance(v, dict) and v.get("workspace"):
        v = ws_version
    if v != expected:
        sys.exit(f"{crate}/Cargo.toml version {v!r} does not match tag v{expected}")
frontend_version = json.load(open("spares_frontend/frontend/package.json"))["version"]
if frontend_version != expected:
    sys.exit(f"package.json version {frontend_version!r} does not match tag v{expected}")
print(f"All versions are {expected}")
PY
  rustup target add "${targets_mac[@]}" "${targets_linux[@]}" wasm32-unknown-unknown
  rm -rf "$out"
  mkdir -p "$out"
  export CARGO_INCREMENTAL=0
  package() {
    local target=$1 stage="$out/spares-$1"
    mkdir -p "$stage"
    cp "target/$target/release/spares" "target/$target/release/spares_server" "$stage/"
    cp README.md LICENSE-MIT LICENSE-APACHE "$stage/"
    tar -czf "$out/spares-$target.tar.gz" -C "$out" "spares-$target"
    rm -rf "$stage"
  }
  for target in "${targets_mac[@]}"; do
    cargo build --locked --release --target "$target" -p spares_cli -p spares_server
    package "$target"
  done
  for target in "${targets_linux[@]}"; do
    cargo zigbuild --locked --release --target "$target.2.31" -p spares_cli -p spares_server
    package "$target"
  done
  for llvm in /opt/homebrew/opt/llvm/bin /usr/local/opt/llvm/bin; do
    if [[ -x "$llvm/clang" ]]; then
      export CC_wasm32_unknown_unknown=$llvm/clang AR_wasm32_unknown_unknown=$llvm/llvm-ar
      break
    fi
  done
  if [[ -z "${GITHUB_TOKEN:-}" ]]; then
    GITHUB_TOKEN=$(gh auth token 2>/dev/null || true)
    export GITHUB_TOKEN
  fi
  (cd spares_frontend/frontend && bun install --frozen-lockfile && bun run build &&
    tar -czf "$out/spares-frontend-dist.tar.gz" dist)
  (cd "$out" && shasum -a 256 ./*.tar.gz | sed 's|  \./|  |' >SHA256SUMS.txt)
  cat "$out/SHA256SUMS.txt"
  exit 0
fi

dry_run=false
args=()
while [[ $# -gt 0 ]]; do
  case $1 in
  --dry-run)
    dry_run=true; shift
    ;;
  -*)
    echo "Usage: $0 [--dry-run] <tag> [<rev>]" >&2; exit 2
    ;;
  *)
    args+=("$1"); shift
    ;;
  esac
done
if [[ ${#args[@]} -lt 1 || ${#args[@]} -gt 2 || "${args[0]}" != v* ]]; then
  echo "Usage: $0 [--dry-run] <tag> [<rev>]" >&2
  exit 2
fi
tag=${args[0]}
rev=${args[1]:-main@origin}
commit=$(jj --ignore-working-copy log --no-graph -r "$rev" -T 'commit_id ++ "\n"')
if [[ $(wc -l <<<"$commit") -ne 1 ]]; then
  echo "$rev is not one commit" >&2
  exit 2
fi
if [[ "$dry_run" == false ]]; then
  jj --ignore-working-copy git fetch >/dev/null
  if [[ -z "$(jj --ignore-working-copy log --no-graph -r "$commit & ::main@origin" -T commit_id)" ]]; then
    echo "$rev isn't on GitHub's main: push it first" >&2
    exit 1
  fi
  if gh release view "$tag" >/dev/null 2>&1; then
    echo "GitHub has a release $tag already" >&2
    exit 1
  fi
fi

"$here/check_rev.sh" "$commit"
out=$ci_home/release/$tag
"$here/in_workspace.sh" "$commit" "$here/release.sh" --in-workspace "$out" "${tag#v}"
if [[ "$dry_run" == true ]]; then
  echo "Built $tag from $commit into $out (--dry-run: not released)"
  exit 0
fi

prerelease=()
[[ "$tag" == *-* ]] && prerelease=(--prerelease)
gh release create "$tag" --target "$commit" --title "$tag" --generate-notes ${prerelease[@]+"${prerelease[@]}"} \
  "$out"/*.tar.gz "$out/SHA256SUMS.txt"
jj --ignore-working-copy git fetch >/dev/null

if [[ "$tag" == *-* ]]; then
  echo "Released $tag (a prerelease, so the Homebrew formula stays as it is)"
  exit 0
fi
tap=$(mktemp -d)
trap 'rm -rf "$tap"' EXIT
gh repo clone shivangp76/homebrew-tap "$tap" -- -q
mkdir -p "$tap/Formula"
"$here/../render_homebrew_formula.sh" "$tag" "$out/SHA256SUMS.txt" >"$tap/Formula/spares.rb"
git -C "$tap" add Formula/spares.rb
if git -C "$tap" diff --cached --quiet; then
  echo "Released $tag; the Homebrew formula was up to date already"
  exit 0
fi
git -C "$tap" commit -q -m "spares ${tag#v}"
git -C "$tap" push -q origin HEAD
echo "Released $tag and updated the Homebrew formula"
