# Development image for the Rust server: toolchain + watchexec. The source is
# bind-mounted at /src; nothing is copied in. Build output, the cargo registry
# and the service's ./data live in named volumes owned by the host user, so
# the container never writes root-owned files into the repository.
ARG RUST_VERSION=1.100.0
FROM rust:${RUST_VERSION}-slim-bookworm
ARG UID=1000
ARG GID=1000
ARG WATCHEXEC_VERSION=2.3.2
RUN apt-get update && apt-get install -y --no-install-recommends curl ca-certificates xz-utils \
 && curl -fsSL "https://github.com/watchexec/watchexec/releases/download/v${WATCHEXEC_VERSION}/watchexec-${WATCHEXEC_VERSION}-x86_64-unknown-linux-gnu.tar.xz" \
    | tar -xJ --strip-components=1 -C /usr/local/bin "watchexec-${WATCHEXEC_VERSION}-x86_64-unknown-linux-gnu/watchexec" \
 && rm -rf /var/lib/apt/lists/* \
 # The project's rust-toolchain.toml lists these; without them rustup would
 # download them into the container on every start.
 && rustup component add rustfmt clippy \
 && groupadd -g "$GID" dev 2>/dev/null || true \
 && useradd -m -u "$UID" -g "$GID" dev 2>/dev/null || true \
 # Mount points of the named volumes, pre-created so Docker gives a fresh
 # volume this ownership.
 && mkdir -p /cargo/registry /cargo/git /target /state/data \
 && chown -R "$UID:$GID" /cargo /target /state
# CARGO_HOME holds only the download caches here; the toolchain itself stays
# in /usr/local/rustup and its proxies in /usr/local/cargo/bin (on PATH).
ENV CARGO_HOME=/cargo \
    CARGO_TARGET_DIR=/target \
    CARGO_NET_RETRY=10
USER ${UID}:${GID}
# The service resolves its defaults (./data/starter.db, the generated auth
# key, ./data/files) against the working directory: a named volume.
WORKDIR /state
