#!/usr/bin/env bash
# Installs the push gate (scripts/ci/push_gate.sh) in this clone, so that a push moving `main`
# goes ahead only once the checks pass on it. Run it once per clone, and again after changing
# push_gate.sh:
#
#   scripts/ci/install_push_gate.sh            # install, or update
#   scripts/ci/install_push_gate.sh --remove   # uninstall
#
# It copies the gate to `.git/spares-ci/git`, points jj's `git.executable-path` at it in the
# repository's jj config (shared by all its workspaces), and copies it to `.git/hooks/pre-push`
# for plain `git push`. It copies rather than links so that the gate keeps working whatever the
# main checkout has checked out.
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
git_dir=$(cd "$here" && jj --ignore-working-copy git root)
gate=$git_dir/spares-ci/git
hook=$git_dir/hooks/pre-push

if [[ "${1:-}" == --remove ]]; then
  (cd "$here" && jj --ignore-working-copy config unset --repo git.executable-path) || true
  rm -f "$gate"
  if [[ -f "$hook" ]] && grep -q 'The push gate' "$hook"; then rm "$hook"; fi
  echo "Removed the push gate"
  exit 0
fi

if [[ -e "$hook" ]] && ! grep -q 'The push gate' "$hook"; then
  echo "$hook is a hook of your own: not replacing it (the gate still covers jj's pushes)" >&2
else
  mkdir -p "$(dirname "$hook")"
  install -m 755 "$here/push_gate.sh" "$hook"
fi
mkdir -p "$(dirname "$gate")"
install -m 755 "$here/push_gate.sh" "$gate"
(cd "$here" && jj --ignore-working-copy config set --repo git.executable-path "$gate")
echo "Installed the push gate: $gate (jj) and $hook (git)"
