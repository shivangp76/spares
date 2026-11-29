#!/usr/bin/env bash
# The push gate: a push that would move a remote's `main` goes ahead only once spares' checks
# have passed on the commit it moves `main` to (scripts/ci/check_rev.sh, which runs them if they
# haven't). Installed by scripts/ci/install_push_gate.sh, as both
#
# - the `git` jj runs (`git.executable-path` in the repository's jj config): jj never runs git's
#   hooks (it pushes with `--no-verify`), so this sees `git push` itself, and passes every other
#   git command, and pushes that leave `main` alone, straight to git; and
# - git's pre-push hook, for a plain `git push`.
#
# `SPARES_PUSH_UNCHECKED=1 jj git push …` skips the checks, for when main must move now (say so
# in the commit message or to whoever reviews). The installed copy is in `.git/spares-ci/`;
# after changing this file, run the installer again (the gate says so when they differ).
set -uo pipefail

self=${BASH_SOURCE[0]}
git_dir=$(cd "$(dirname "$self")/.." && pwd)
main=$(dirname "$git_dir")

# The commits pushes in `$@` (`<src>:<dst>` refspecs) would move main to
targets_of_refspecs() {
  local spec src dst
  for spec in "$@"; do
    spec=${spec#+}
    src=${spec%%:*}
    dst=${spec#*:}
    if [[ "$dst" == refs/heads/main && -n "$src" && "$spec" == *:* ]]; then
      git --git-dir "$git_dir" rev-parse --verify --quiet "$src^{commit}"
    fi
  done
}

gate() {
  local commit check status=0
  [[ $# -gt 0 ]] || return 0
  if [[ "${SPARES_PUSH_UNCHECKED:-}" == 1 ]]; then
    echo "push gate: SPARES_PUSH_UNCHECKED=1, so main moves without checks" >&2
    return 0
  fi
  # The checks script of the workspace pushing, else of the main checkout
  check=$(jj --ignore-working-copy workspace root 2>/dev/null)/scripts/ci/check_rev.sh
  [[ -x "$check" ]] || check=$main/scripts/ci/check_rev.sh
  if [[ ! -x "$check" ]]; then
    echo "push gate: no scripts/ci/check_rev.sh in $PWD or $main to check main with" >&2
    echo "(SPARES_PUSH_UNCHECKED=1 pushes without checks)" >&2
    return 1
  fi
  if ! git --git-dir "$git_dir" show "$1:scripts/ci/push_gate.sh" 2>/dev/null | cmp -s - "$self"; then
    echo "push gate: the installed gate differs from scripts/ci/push_gate.sh in the commit pushed:" >&2
    echo "run scripts/ci/install_push_gate.sh to update it" >&2
  fi
  for commit in "$@"; do
    echo "push gate: this push moves main to $(git --git-dir "$git_dir" log -1 --format='%h %s' "$commit")" >&2
    "$check" "$commit" || status=1
  done
  if [[ $status -ne 0 ]]; then
    echo "push gate: main stays where it is (SPARES_PUSH_UNCHECKED=1 pushes anyway)" >&2
  fi
  return $status
}

if [[ "$(basename "$self")" == pre-push ]]; then
  # git's hook: stdin has `<local ref> <local sha> <remote ref> <remote sha>` per ref
  targets=()
  while read -r _ local_sha remote_ref _; do
    if [[ "$remote_ref" == refs/heads/main && "$local_sha" != 0000000000000000000000000000000000000000 ]]; then
      targets+=("$local_sha")
    fi
  done
  gate ${targets[@]+"${targets[@]}"}
  exit $?
fi

# jj's git: `git [-c k=v | --git-dir d]… push [options] -- <remote> <refspec>…`
args=("$@")
i=0
while [[ $i -lt ${#args[@]} ]]; do
  case ${args[$i]} in
    -c | --git-dir | -C) i=$((i + 2)) ;;
    -*) i=$((i + 1)) ;;
    *) break ;;
  esac
done
if [[ "${args[$i]:-}" == push ]]; then
  j=$((i + 1))
  while [[ $j -lt ${#args[@]} && "${args[$j]}" != -- ]]; do j=$((j + 1)); done
  # After `--`: the remote, then refspecs
  if [[ $j -lt ${#args[@]} ]]; then
    targets=()
    while read -r commit; do
      [[ -n "$commit" ]] && targets+=("$commit")
    done < <(targets_of_refspecs "${args[@]:$((j + 2))}")
    gate ${targets[@]+"${targets[@]}"} || exit 1
  fi
fi
exec git "$@"
