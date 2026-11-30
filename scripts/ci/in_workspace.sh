#!/usr/bin/env bash
# Runs a command in spares' CI workspace with a commit checked out, one run at a time:
#
#   scripts/ci/in_workspace.sh <rev> <command> [args…]
#
# The workspace is a jj workspace named `spares-ci`, in `$SPARES_CI_HOME/workspace`
# (`SPARES_CI_HOME` defaults to ~/.cache/spares-ci). Nobody edits it, so a check there sees
# exactly the commit and none of the changes in your working copies. A run that finds no workspace
# there creates it, filling it with scripts/setup_workspace.sh from the main checkout (the one
# holding .git), and forgets and deletes it when it ends, however it ends (short of SIGKILL). A
# workspace that was there already stays, so its target/ and node_modules keep builds
# incremental: to keep one, create it yourself with
# `jj workspace add --name spares-ci -r main "$SPARES_CI_HOME/workspace"` and
# `scripts/setup_workspace.sh <main checkout>` run in it.
#
# `<command>` runs in the workspace's root, with the commit's own scripts, with
# `SPARES_CI_COMMIT` set to the commit's id and `SPARES_CI_HOME` to the CI home, so what it
# leaves for afterwards goes there rather than in the workspace. Another run waits for this one
# (the lock is `$SPARES_CI_HOME/lock`, freed if its process is gone). Afterwards `@` in a kept
# workspace is left empty on the commit: files the command made that jj tracks are dropped.
set -euo pipefail

if [[ $# -lt 2 ]]; then
  echo "Usage: $0 <rev> <command> [args…]" >&2
  exit 2
fi
rev=$1
shift

ci_home=${SPARES_CI_HOME:-$HOME/.cache/spares-ci}
ws=$ci_home/workspace
git_dir=$(cd "$(dirname "$0")" && git rev-parse --path-format=absolute --git-common-dir 2>/dev/null || true)
if [[ -z "$git_dir" ]]; then
  # A jj workspace has no .git of its own: ask jj where the repository's git store is
  git_dir=$(cd "$(dirname "$0")" && jj --ignore-working-copy git root)
fi
main=$(dirname "$git_dir")
mkdir -p "$ci_home"

lock=$ci_home/lock
waited=false
until mkdir "$lock" 2>/dev/null; do
  holder=$(cat "$lock/pid" 2>/dev/null || true)
  if [[ -n "$holder" ]] && ! kill -0 "$holder" 2>/dev/null; then
    echo "Freeing the lock of process $holder, which has gone" >&2
    rm -rf "$lock"
    continue
  fi
  if [[ "$waited" == false ]]; then
    echo "Waiting for process ${holder:-?}'s run in $ws to finish…" >&2
    waited=true
  fi
  sleep 5
done
echo $$ >"$lock/pid"
# Set once this run has created the workspace, which it then forgets and deletes on its way out
created=false
cleanup() {
  if [[ "$created" == true ]]; then
    echo "Deleting the CI workspace in $ws, which this run created" >&2
    jj -R "$main" --ignore-working-copy workspace forget spares-ci >/dev/null 2>&1 || true
    rm -rf "$ws"
  fi
  rm -rf "$lock"
}
trap cleanup EXIT
# So that Ctrl-C, a closed terminal or a kill still run `cleanup`
trap 'exit 130' INT
trap 'exit 129' HUP
trap 'exit 143' TERM

# `<rev>` means what it does in the workspace it was given in (as of its last snapshot), else in
# the main checkout's
commit=$(jj --ignore-working-copy log --no-graph -r "$rev" -T 'commit_id ++ "\n"' 2>/dev/null ||
  jj -R "$main" --ignore-working-copy log --no-graph -r "$rev" -T 'commit_id ++ "\n"')
if [[ $(wc -l <<<"$commit") -ne 1 ]]; then
  echo "$rev is not one commit" >&2
  exit 2
fi

if [[ ! -d "$ws/.jj" ]]; then
  if [[ -e "$ws" ]]; then
    # Not a workspace, so not one to reuse, and not this script's to delete: say what to do
    echo "$ws is in the way of the CI workspace but isn't one (a run killed while deleting it" >&2
    echo "can leave this): delete it, then run again" >&2
    exit 1
  fi
  # A `spares-ci` the repository still knows of: forget it if its files are gone (say a run was
  # killed after deleting them), but leave one that is in use elsewhere (another SPARES_CI_HOME)
  if known=$(jj -R "$main" --ignore-working-copy workspace root --name spares-ci 2>/dev/null); then
    if [[ -d "$known/.jj" ]]; then
      echo "The CI workspace spares-ci is in $known, not $ws: run with SPARES_CI_HOME=$(dirname "$known")" >&2
      exit 1
    fi
    jj -R "$main" --ignore-working-copy workspace forget spares-ci >&2
  fi
  # jj makes each workspace a git worktree, which forgetting one whose files are gone leaves
  # registered, and a registered worktree there stops `workspace add`
  git --git-dir "$git_dir" worktree prune
  # Nothing was at $ws, so whatever is there from here on is this run's, even if adding fails
  created=true
  jj -R "$main" workspace add --name spares-ci -r "$commit" "$ws" >&2
  "$ws/scripts/setup_workspace.sh" "$main" >&2
else
  # Other sessions rewriting the commit it sat on leave it stale; it has no edits to lose
  jj -R "$ws" workspace update-stale >/dev/null 2>&1 || true
  jj -R "$ws" new "$commit" >&2
fi

# jj leaves submodules alone, so the workspace's svgedit is a clone of its own (sharing the main
# checkout's objects), checked out at the commit the tree points at. setup_workspace.sh copied the
# main checkout's, whose .git names the main checkout's module and doesn't work here.
svgedit=$ws/spares_frontend/frontend/svgedit
want_svgedit=$(git --git-dir "$git_dir" rev-parse "$commit:spares_frontend/frontend/svgedit")
if [[ ! -d "$svgedit/.git" ]]; then
  module=$(git -C "$main/spares_frontend/frontend/svgedit" rev-parse --absolute-git-dir)
  rm -rf "$svgedit/.git" "$ci_home/svgedit-clone"
  mkdir -p "$svgedit"
  git clone -q --no-checkout --shared "$module" "$ci_home/svgedit-clone"
  mv "$ci_home/svgedit-clone/.git" "$svgedit/.git"
  rm -rf "$ci_home/svgedit-clone"
  git -C "$svgedit" remote set-url origin "$(git -C "$main/spares_frontend/frontend/svgedit" remote get-url origin)"
fi
if [[ "$(git -C "$svgedit" rev-parse HEAD 2>/dev/null)" != "$want_svgedit" ]]; then
  git -C "$svgedit" cat-file -e "$want_svgedit^{commit}" 2>/dev/null || git -C "$svgedit" fetch -q origin "$want_svgedit"
  git -C "$svgedit" checkout -q -f --detach "$want_svgedit"
fi

status=0
(cd "$ws" && SPARES_CI_COMMIT=$commit SPARES_CI_HOME=$ci_home "$@") || status=$?

if [[ "$created" == false && -n "$(jj -R "$ws" diff --stat -r @ 2>/dev/null | grep -v '^0 files changed')" ]]; then
  echo "The run changed these tracked files in $ws, which are dropped:" >&2
  jj -R "$ws" diff --stat -r @ >&2
  jj -R "$ws" restore >/dev/null 2>&1
fi
exit $status
