#!/usr/bin/env bash
# Runs `cargo xtask check` (xtask/src/check.rs) on a commit, in the CI workspace (scripts/ci/in_workspace.sh), unless
# its tree has passed already:
#
#   scripts/ci/check_rev.sh [--browsers "chromium webkit firefox"] [--force] [<rev>]
#
# `<rev>` defaults to `@-`, and means what it does in the workspace you run it in. A tree that
# passes is remembered in `$SPARES_CI_HOME/passed/<tree id>/` (one file for the checks without
# a browser and one per browser), so checking it again, or pushing it, is instant; `--force`
# checks it anyway. Keying on the tree, not the commit, means a commit still counts once jj has
# signed it on push or it has been rebased without changes. The run's output also goes to
# `$SPARES_CI_HOME/logs/<commit>.log`.
#
# The push gate (scripts/ci/push_gate.sh) runs this on every commit a push would move main to.
# A full run takes 10–20 minutes, so to push from a shell with a time limit (an agent's), run
# this first, then push.
set -euo pipefail

browsers=${SPARES_CI_BROWSERS:-chromium}
force=false
rev=@-
while [[ $# -gt 0 ]]; do
  case $1 in
  --browsers)
    browsers=$2; shift 2
    ;;
  --force)
    force=true; shift
    ;;
  -*)
    echo "Usage: $0 [--browsers \"chromium webkit firefox\"] [--force] [<rev>]" >&2; exit 2
    ;;
  *)
    rev=$1; shift
    ;;
  esac
done

here=$(cd "$(dirname "$0")" && pwd)
ci_home=${SPARES_CI_HOME:-$HOME/.cache/spares-ci}
git_dir=$(jj --ignore-working-copy git root 2>/dev/null || (cd "$here" && jj --ignore-working-copy git root) )
commit=$(jj --ignore-working-copy log --no-graph -r "$rev" -T 'commit_id ++ "\n"' 2>/dev/null ||
  (cd "$here" && jj --ignore-working-copy log --no-graph -r "$rev" -T 'commit_id ++ "\n"') )
if [[ $(wc -l <<<"$commit") -ne 1 ]]; then
  echo "$rev is not one commit" >&2
  exit 2
fi
tree=$(git --git-dir "$git_dir" rev-parse "$commit^{tree}")
passed=$ci_home/passed/$tree

passed_already() {
  [[ -e "$passed/base" ]] || return 1
  for browser in $browsers; do
    [[ -e "$passed/$browser" ]] || return 1
  done
}

summary=$(git --git-dir "$git_dir" log -1 --format='%h %s' "$commit")
if [[ "$force" == false ]] && passed_already; then
  echo "Checks passed already on $summary (tree ${tree:0:12})" >&2
  exit 0
fi

mkdir -p "$ci_home/logs"
log=$ci_home/logs/$commit.log
echo "Checking $summary in $ci_home/workspace (browsers: $browsers; log: $log)" >&2
start=$(date +%s)
if "$here/in_workspace.sh" "$commit" cargo xtask check --browsers "$browsers" 2>&1 | tee "$log" >&2; then
  mkdir -p "$passed"
  touch "$passed/base"
  for browser in $browsers; do
    touch "$passed/$browser"
  done
  echo "Checks passed on $summary in $((($(date +%s) - start) / 60)) min" >&2
else
  echo "Checks FAILED on $summary: see $log" >&2
  exit 1
fi
