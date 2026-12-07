# The container image of spares_server: a spares host that serves the web app and the sync API.
# An alternative to `spares deploy` / `scripts/setup_vps.sh` for people who run their services in
# containers. See "Running in a container" in spares_frontend/frontend/src/manual/deploying.md.
#
#   docker build -t spares .                                # Typst notes only (750 MB)
#   docker build -t spares:latex --build-arg LATEX=true .   # markdown and LaTeX too (5 GB, not 750 MB)
#
# Build it from a checkout with its submodule (`git clone --recurse-submodules`, or
# `git submodule update --init`): the web app's image occlusion editor is svgedit.

ARG DEBIAN=trixie

# --- The server and the web app ---------------------------------------------------------------
FROM rust:1-${DEBIAN} AS build
# clang and llvm-ar compile SQLite's C for the copy of the collection browsers keep (spares_wasm);
# unzip unpacks pandoc.wasm for a web app built with SPARES_MARKDOWN_CONVERTER=pandoc
RUN apt-get update -q \
    && apt-get install -y -q --no-install-recommends clang llvm unzip \
    && rm -rf /var/lib/apt/lists/*
COPY --from=oven/bun:1 /usr/local/bin/bun /usr/local/bin/bun
RUN rustup target add wasm32-unknown-unknown
WORKDIR /src
COPY . .
RUN test -f spares_frontend/frontend/svgedit/package.json \
    || { echo "svgedit is missing: run git submodule update --init, then build again." >&2; exit 1; }
# The release profile, which a small server can compile. FAT_LTO=true compiles it as `spares
# deploy` does, with fat LTO and one codegen unit: a somewhat faster server, but its link needs
# more than 10 GB of memory. The caches keep downloaded crates and compiled dependencies between
# builds.
ARG FAT_LTO=false
ENV CARGO_PROFILE_RELEASE_DEBUG=false \
    CARGO_PROFILE_RELEASE_STRIP=debuginfo
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    if [ "$FAT_LTO" = true ]; then \
        export CARGO_PROFILE_RELEASE_LTO=fat CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1; \
    fi \
    && cargo build --release --locked -p spares_server \
    && install -D target/release/spares_server /out/bin/spares_server
# The web app's build compiles spares_wasm too, into the same cached target directory
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    --mount=type=cache,target=/root/.bun/install/cache \
    --mount=type=cache,target=/root/.cache/spares-deploy \
    cd spares_frontend/frontend \
    && bun install --frozen-lockfile \
    && bun run build \
    && mkdir -p /out/share/spares \
    && cp -R dist /out/share/spares/frontend

# --- What the server runs ---------------------------------------------------------------------
FROM debian:${DEBIAN}-slim
ARG LATEX=false
# bubblewrap is the sandbox every render runs in; git keeps each account's notes repository; tar,
# gzip and zstd make and read backups, exports and Anki packages; curl is for the health check
RUN apt-get update -q \
    && apt-get install -y -q --no-install-recommends \
        bubblewrap ca-certificates curl git gzip tar tzdata zstd \
    && rm -rf /var/lib/apt/lists/*
# pandoc and LaTeX render markdown and LaTeX notes; Typst notes need neither. pandoc is its
# release rather than Debian's (too old), at the version setup_vps.sh installs (its
# PANDOC_VERSION), so notes render the same as on a VPS or a laptop. setup_vps.sh's packages,
# without what they only recommend (a Java runtime and dozens of fonts), but with the two
# recommended ones notes need: texlive-plain-generic has soul.sty, which markdown notes use, and
# texlive-luatex the lualatex that markdown-language-tools notes in some languages compile with.
RUN --mount=type=bind,from=build,source=/src/scripts/setup_vps.sh,target=/tmp/setup_vps.sh \
    if [ "$LATEX" = true ]; then \
        PANDOC_VERSION="$(sed -n 's/^PANDOC_VERSION="\(.*\)"$/\1/p' /tmp/setup_vps.sh)" \
        && test -n "$PANDOC_VERSION" \
        && apt-get update -q \
        && apt-get install -y -q --no-install-recommends latexmk texlive-latex-recommended \
            texlive-latex-extra texlive-fonts-recommended texlive-xetex texlive-fonts-extra \
            lmodern inkscape texlive-plain-generic texlive-luatex \
        && arch="$(dpkg --print-architecture)" \
        && curl -fsSL -o /tmp/pandoc.deb \
            "https://github.com/jgm/pandoc/releases/download/$PANDOC_VERSION/pandoc-$PANDOC_VERSION-1-$arch.deb" \
        && apt-get install -y -q /tmp/pandoc.deb \
        && rm -rf /tmp/pandoc.deb /var/lib/apt/lists/*; \
    fi
# spares_server finds the web app in ../share/spares/frontend next to it
COPY --from=build /out/ /usr/local/
COPY scripts/docker_entrypoint.sh /usr/local/bin/spares-entrypoint
# The host's root, the volume. A host in a root other than the default one keeps its caches
# (rendered files and the like, all recreated) in `cache` inside it.
ENV SPARES_ROOT=/data \
    RAYON_NUM_THREADS=1 \
    RUST_LOG=info
RUN useradd --create-home --uid 1000 --user-group spares \
    && mkdir -p /data \
    && chown spares:spares /data
USER spares
VOLUME /data
EXPOSE 8080
HEALTHCHECK --interval=30s --timeout=5s --start-period=20s \
    CMD curl -fsS http://127.0.0.1:8080/api/healthcheck >/dev/null || exit 1
ENTRYPOINT ["spares-entrypoint"]
