#!/bin/sh
# The container image's entrypoint (see the Dockerfile). With arguments it runs spares_server
# with them, e.g. `host add-user <name>`. Without, it serves the host in $SPARES_ROOT, first
# creating it if it isn't one yet and SPARES_ADMIN and SPARES_ADMIN_PASSWORD_FILE are set:
#
#   SPARES_ADMIN                 the first account's name, an admin
#   SPARES_ADMIN_ID              its id, which names its directory [default: the name]. Give it
#                                the id of your account on another host to move it here.
#   SPARES_ADMIN_PASSWORD_FILE   a file whose first line is its password, e.g. a compose secret
set -eu

root="${SPARES_ROOT:?SPARES_ROOT is not set}"

if [ $# -gt 0 ]; then
  exec spares_server "$@"
fi

if [ ! -f "$root/accounts.sqlite" ]; then
  if [ -n "${SPARES_ADMIN:-}" ] && [ -n "${SPARES_ADMIN_PASSWORD_FILE:-}" ]; then
    echo "Creating the host in $root, with the account $SPARES_ADMIN"
    # Every address, as the container's port is published to reach it; its token isn't needed
    spares_server host init --user "$SPARES_ADMIN" --user-id "${SPARES_ADMIN_ID:-$SPARES_ADMIN}" \
      --bind 0.0.0.0:8080 --password-stdin --print-token <"$SPARES_ADMIN_PASSWORD_FILE" >/dev/null
  else
    cat >&2 <<EOF
$root is not a spares host yet. Create it with your account, which asks for its password:

    docker compose run --rm spares host init --user <name> --bind 0.0.0.0:8080

or set SPARES_ADMIN and SPARES_ADMIN_PASSWORD_FILE to create it on the next start.
EOF
    exit 1
  fi
fi

# A host made elsewhere (spares host restore, or host.toml copied from a laptop) listens only on
# the container's loopback, which nothing outside it reaches
if grep -qE '^bind = "(127\.|localhost|\[::1\])' "$root/host.toml" 2>/dev/null; then
  echo "warning: host.toml's bind ($(grep -E '^bind = ' "$root/host.toml")) is only reachable from" \
    "inside the container. Set it to \"0.0.0.0:8080\"." >&2
fi

# Renders run in bubblewrap, which needs user namespaces and to mount /proc (see compose.yaml's
# security_opt). Tried as renders run it.
if ! grep -qE '^sandbox = "none"' "$root/host.toml" 2>/dev/null &&
  ! error="$(bwrap --unshare-all --die-with-parent --new-session --dev /dev --proc /proc \
    --tmpfs /tmp --ro-bind /usr /usr --symlink usr/bin /bin --symlink usr/lib /lib true 2>&1)"; then
  echo "warning: the render sandbox (bubblewrap) can't run here ($error), so markdown, LaTeX and" \
    "Typst renders on this host will fail. Run the container with --security-opt" \
    "seccomp=unconfined --security-opt apparmor=unconfined --security-opt" \
    "systempaths=unconfined, as compose.yaml does, or, if every account on the host trusts the" \
    "others, set sandbox = \"none\" under [render] in host.toml." >&2
  if [ "$(cat /proc/sys/kernel/apparmor_restrict_unprivileged_userns 2>/dev/null)" = 1 ]; then
    echo "warning: this host allows user namespaces only to programs an AppArmor profile lets" \
      "(Ubuntu 23.10 or newer). Load scripts/apparmor/spares-container from the spares" \
      "repository and use --security-opt apparmor=spares-container instead of" \
      "apparmor=unconfined: the file says how." >&2
  fi
fi

exec spares_server
