#!/usr/bin/env bash
# Runs spares' checks in the checkout this script is in, the ones GitHub Actions ran on every
# push before they moved here:
#
#   scripts/ci/check.sh [--browsers "chromium webkit firefox"] [--no-e2e]
#
# 1. Rust: `cargo test` and `cargo clippy` over the workspace (without spares_wasm), then
#    spares_core's own tests and the server and CLI without the `language-tools` feature, which
#    the workspace's tests turn on.
# 2. spares_wasm checked for wasm32-unknown-unknown.
# 3. The web app's unit tests, eslint and `tsc -b`.
# 4. The end-to-end tests, unless `--no-e2e`: `bun run build`, the browser's Markdown rendering
#    against the server's (pandocWasm.test.ts), then `bun run e2e` and e2e/language_tools.ts in
#    each browser of `--browsers` (chromium by default; `SPARES_CI_BROWSERS` sets it too).
#
# It stops at the first failure. To check a commit rather than your working copy, and to have
# pushes to main run it, use scripts/ci/check_rev.sh, which runs this in a workspace of its own.
#
# Needs bun, Homebrew's LLVM on macOS (`brew install llvm`) or clang and llvm-ar on Linux, the
# Typst CLI at the version in Cargo.lock (render tests), and pandoc and LaTeX for the e2e tests.
# On Linux it also wants bubblewrap, which renders run in.
set -euo pipefail

browsers=${SPARES_CI_BROWSERS:-chromium}
e2e=true
while [[ $# -gt 0 ]]; do
  case $1 in
  --browsers)
    browsers=$2; shift 2
    ;;
  --no-e2e)
    e2e=false; shift
    ;;
  *)
    echo "Usage: $0 [--browsers \"chromium webkit firefox\"] [--no-e2e]" >&2; exit 2
    ;;
  esac
done

root=$(cd "$(dirname "$0")/../.." && pwd)
cd "$root"
export CARGO_PROFILE_TEST_DEBUG=0 CARGO_PROFILE_DEV_DEBUG=0

step() { printf '\n==> %s\n' "$*"; }

# Render tests compare against the Typst CLI, so it must be the version spares links
want_typst=$(python3 -c 'import tomllib; print(next(p["version"] for p in tomllib.load(open("Cargo.lock", "rb"))["package"] if p["name"] == "typst"))')
have_typst=$(typst --version 2>/dev/null | awk '{print $2}' || true)
if [[ "$have_typst" != "$want_typst" ]]; then
  echo "Render tests need the Typst CLI $want_typst on PATH (found ${have_typst:-none})" >&2
  exit 1
fi

# What clang compiles SQLite's C for wasm with: Apple's clang can't target it
if [[ -z "${CC_wasm32_unknown_unknown:-}" ]]; then
  if [[ "$(uname)" == Darwin ]]; then
    for llvm in /opt/homebrew/opt/llvm/bin /usr/local/opt/llvm/bin; do
      if [[ -x "$llvm/clang" ]]; then
        export CC_wasm32_unknown_unknown=$llvm/clang AR_wasm32_unknown_unknown=$llvm/llvm-ar
        break
      fi
    done
  else
    export CC_wasm32_unknown_unknown=clang AR_wasm32_unknown_unknown=llvm-ar
  fi
fi

step "cargo test"
cargo test --locked --workspace --exclude spares_wasm
step "cargo clippy"
cargo clippy --locked --workspace --exclude spares_wasm --all-targets
step "Without the language-tools feature"
cargo test --locked -p spares_core --lib
cargo check --locked -p spares_server -p spares_cli --no-default-features --all-targets
step "spares_wasm for wasm32-unknown-unknown"
cargo check --locked -p spares_wasm --target wasm32-unknown-unknown

cd spares_frontend/frontend
step "Web app: install, unit tests, lint, tsc"
bun install --frozen-lockfile
bun run test
bun run lint
npx tsc -b

if [[ "$e2e" == false ]]; then
  step "Passed (end-to-end tests skipped)"
  exit 0
fi

# pandoc-wasm.ts asks GitHub's API for a release, which allows few requests without a token
if [[ -z "${GITHUB_TOKEN:-}" ]] && command -v gh >/dev/null; then
  GITHUB_TOKEN=$(gh auth token 2>/dev/null || true)
  export GITHUB_TOKEN
fi
step "cargo build (the server the e2e tests start)"
(cd "$root" && cargo build --locked -p spares_server -p spares_cli)
step "bun run build"
bun run build
step "Browser and server Markdown rendering"
bun test ./src/local/pandocWasm.test.ts
for browser in $browsers; do
  bunx playwright-core install "$([[ $browser == chromium ]] && echo chromium-headless-shell || echo "$browser")"
  step "e2e in $browser"
  bun run e2e "$browser"
  step "Dictionary lookup on markdown-language-tools cards in $browser"
  bun e2e/language_tools.ts "$browser"
done
step "Passed"
