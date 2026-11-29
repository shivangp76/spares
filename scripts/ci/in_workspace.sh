#!/usr/bin/env bash
# Runs a command in spares' CI workspace with a commit checked out, one run at a time:
#
#   scripts/ci/in_workspace.sh <rev> <command> [args…]
#
# The workspace is a jj workspace named `spares-ci`, in `$SPARES_CI_HOME/workspace`
# (`SPARES_CI_HOME` defaults to ~/.cache/spares-ci). It stays between runs, so its target/ and
# node_modules keep builds incremental, and nobody edits it, so a check there sees exactly the
# commit and none of the changes in your working copies. The first run fills it with
# scripts/setup_workspace.sh from the main checkout (the one holding .git).
#
# `<command>` runs in the workspace's root, with the commit's own scripts, and with
# `SPARES_CI_COMMIT` set to the commit's id. Another run waits for this one (the lock is
# `$SPARES_CI_HOME/lock`, freed if its process is gone). Afterwards `@` there is left empty
# on the commit: files the command made that jj tracks are dropped.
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
trap 'rm -rf "$lock"' EXIT

# `<rev>` means what it does in the workspace it was given in (as of its last snapshot), else in
# the main checkout's
commit=$(jj --ignore-working-copy log --no-graph -r "$rev" -T 'commit_id ++ "\n"' 2>/dev/null ||
  jj -R "$main" --ignore-working-copy log --no-graph -r "$rev" -T 'commit_id ++ "\n"')
if [[ $(wc -l <<<"$commit") -ne 1 ]]; then
  echo "$rev is not one commit" >&2
  exit 2
fi

if [[ ! -d "$ws/.jj" ]]; then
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
(cd "$ws" && SPARES_CI_COMMIT=$commit "$@") || status=$?

if [[ -n "$(jj -R "$ws" diff --stat -r @ 2>/dev/null | grep -v '^0 files changed')" ]]; then
  echo "The run changed these tracked files in $ws, which are dropped:" >&2
  jj -R "$ws" diff --stat -r @ >&2
  jj -R "$ws" restore >/dev/null 2>&1
fi
exit $status
