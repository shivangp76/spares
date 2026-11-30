#!/usr/bin/env bash
# Builds the demo (the web app with example notes and no host; see
# spares_frontend/frontend/demo/build.ts) from a commit, tests it in Chromium, and publishes it to
# GitHub Pages by force-pushing it as the only commit of the `gh-pages` branch:
#
#   scripts/ci/deploy_demo.sh [--no-push] [<rev>]
#
# `<rev>` defaults to `main@origin`, so the demo shows what is on GitHub (its Settings name the
# commit). It builds in the CI workspace (scripts/ci/in_workspace.sh), so your working copies
# don't matter; `--no-push` stops before publishing, leaving the build in
# `$SPARES_CI_HOME/dist-demo` (`bun demo/serve.ts <dir>` serves it as Pages does). The demo's made-up reviews are dated from the build, so it is rebuilt
# weekly to keep cards due (the launchd job in ~/data/scripts/spares-ci on the maintainer's
# laptop).
#
# GitHub serves the branch once Settings → Pages → Source is "Deploy from a branch", `gh-pages`,
# `/`. Needs what `cargo xtask check` does, plus LaTeX with luatexja and the Japanese and Chinese fonts.
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)

if [[ "${1:-}" == --in-workspace ]]; then
  # Run by in_workspace.sh, in the workspace, holding its lock
  push=$2
  if [[ "$(uname)" == Darwin && -z "${CC_wasm32_unknown_unknown:-}" ]]; then
    for llvm in /opt/homebrew/opt/llvm/bin /usr/local/opt/llvm/bin; do
      if [[ -x "$llvm/clang" ]]; then
        export CC_wasm32_unknown_unknown=$llvm/clang AR_wasm32_unknown_unknown=$llvm/llvm-ar
        break
      fi
    done
  fi
  if [[ -z "${GITHUB_TOKEN:-}" ]] && command -v gh >/dev/null; then
    GITHUB_TOKEN=$(gh auth token 2>/dev/null || true)
    export GITHUB_TOKEN
  fi
  # The commit the demo's Settings name (vite.config.ts's demoBuildInfo)
  export GITHUB_SHA=$SPARES_CI_COMMIT
  cargo build --locked -p spares_cli -p spares_server
  cd spares_frontend/frontend
  bun install --frozen-lockfile
  bun run build-demo
  bunx playwright-core install chromium-headless-shell
  bun e2e/demo.ts chromium
  if [[ "$push" == false ]]; then
    # Out of the workspace, which in_workspace.sh deletes if this run created it
    rm -rf "$SPARES_CI_HOME/dist-demo"
    cp -R dist-demo "$SPARES_CI_HOME/dist-demo"
    echo "Built and tested the demo in $SPARES_CI_HOME/dist-demo; not publishing it (--no-push)"
    exit 0
  fi
  git_dir=$(jj --ignore-working-copy git root)
  remote=$(git --git-dir "$git_dir" remote get-url origin)
  pages=$(mktemp -d)
  trap 'rm -rf "$pages"' EXIT
  cp -R dist-demo/. "$pages"
  # Pages would run Jekyll over the branch otherwise, which leaves out files starting with `_`
  touch "$pages/.nojekyll"
  git -C "$pages" init -q
  git -C "$pages" add -A
  git -C "$pages" -c user.name="$(git --git-dir "$git_dir" config user.name)" \
    -c user.email="$(git --git-dir "$git_dir" config user.email)" \
    commit -q -m "Demo built from $SPARES_CI_COMMIT"
  # One commit, replaced each time, so old builds don't pile up in the repository
  git -C "$pages" push -q -f "$remote" HEAD:refs/heads/gh-pages
  echo "Published the demo built from $SPARES_CI_COMMIT to gh-pages"
  exit 0
fi

push=true
rev=main@origin
while [[ $# -gt 0 ]]; do
  case $1 in
  --no-push)
    push=false; shift
    ;;
  -*)
    echo "Usage: $0 [--no-push] [<rev>]" >&2; exit 2
    ;;
  *)
    rev=$1; shift
    ;;
  esac
done
exec "$here/in_workspace.sh" "$rev" "$here/deploy_demo.sh" --in-workspace "$push"
