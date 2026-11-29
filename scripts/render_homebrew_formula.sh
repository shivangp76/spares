#!/usr/bin/env bash
set -euo pipefail

# Renders Formula/spares.rb for shivangp76/homebrew-tap from a release tag/version and SHA256SUMS.txt.
# Usage: scripts/render_homebrew_formula.sh <version> <path-to-SHA256SUMS.txt>

if [[ $# -ne 2 ]]; then
  echo "Usage: $0 <version> <SHA256SUMS.txt>" >&2
  exit 1
fi

VERSION="${1#v}"
SUMS_FILE="$2"

sha_for() {
  local file="$1"
  local sum
  sum="$(awk -v f="$file" '$2 == f || $2 == "*" f { print $1; exit }' "$SUMS_FILE")"
  if [[ -z "$sum" ]]; then
    echo "Missing checksum for $file in $SUMS_FILE" >&2
    exit 1
  fi
  printf '%s' "$sum"
}

SHA_DARWIN_ARM64="$(sha_for "spares-aarch64-apple-darwin.tar.gz")"
SHA_DARWIN_X64="$(sha_for "spares-x86_64-apple-darwin.tar.gz")"
SHA_LINUX_ARM64="$(sha_for "spares-aarch64-unknown-linux-gnu.tar.gz")"
SHA_LINUX_X64="$(sha_for "spares-x86_64-unknown-linux-gnu.tar.gz")"
SHA_FRONTEND="$(sha_for "spares-frontend-dist.tar.gz")"

cat <<EOF
class Spares < Formula
  desc "File-based spaced repetition system built for programmers"
  homepage "https://github.com/shivangp76/spares"
  version "${VERSION}"
  license any_of: ["MIT", "Apache-2.0"]

  on_macos do
    on_arm do
      url "https://github.com/shivangp76/spares/releases/download/v#{version}/spares-aarch64-apple-darwin.tar.gz"
      sha256 "${SHA_DARWIN_ARM64}"
    end
    on_intel do
      url "https://github.com/shivangp76/spares/releases/download/v#{version}/spares-x86_64-apple-darwin.tar.gz"
      sha256 "${SHA_DARWIN_X64}"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/shivangp76/spares/releases/download/v#{version}/spares-aarch64-unknown-linux-gnu.tar.gz"
      sha256 "${SHA_LINUX_ARM64}"
    end
    on_intel do
      url "https://github.com/shivangp76/spares/releases/download/v#{version}/spares-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "${SHA_LINUX_X64}"
    end
  end

  resource "frontend" do
    url "https://github.com/shivangp76/spares/releases/download/v#{version}/spares-frontend-dist.tar.gz"
    sha256 "${SHA_FRONTEND}"
  end

  def install
    bin.install "spares", "spares_server"
    resource("frontend").stage do
      (pkgshare/"frontend").install Dir["*"]
    end
  end

  service do
    run [opt_bin/"spares_server"]
    environment_variables PATH: std_service_path_env
    keep_alive true
    log_path var/"log/spares_server.log"
    error_log_path var/"log/spares_server.log"
  end

  def caveats
    <<~EOS
      Initialize a local host and account once:
        spares host init --user <your-name>

      Start the server in the background with:
        brew services start spares

      The prebuilt web app is installed at:
        #{pkgshare}/frontend
      and is served automatically by spares_server unless frontend_dir is set in host.toml.

      Optional parser tools (Typst is built in and needs nothing extra):
        - Markdown notes: pandoc (>= 3.12.1) and LaTeX (e.g. mactex-no-gui or basictex)
        - LaTeX notes: LaTeX (and inkscape for SVG conversion)
        - Notes repository: git or jj

      Dynamic shell completions (add to your shell rc):
        zsh:  source <(COMPLETE=zsh spares)
        bash: source <(COMPLETE=bash spares)
        fish: COMPLETE=fish spares | source
    EOS
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/spares --version")
    assert_match version.to_s, shell_output("#{bin}/spares_server --version")
    assert_predicate pkgshare/"frontend/index.html", :exist?
  end
end
EOF
