# syntax=docker/dockerfile:1
# One image per project: the server binary on a distroless base, non-root,
# plus the Litestream binary so the same image can run with or without
# continuous SQLite backup (see deploy/litestream.yml). The frontend, when
# the project has one in web/, is built first and compiled INTO the server
# binary (hub-frontend skill): there is no web server and no second image.
#
#   docker build --build-arg SERVICE=<name> -f docker/Dockerfile -t <name> .
#
# Dependency and build caches live in BuildKit cache mounts, so a rebuild on
# the same machine only recompiles what changed.
ARG RUST_VERSION=1.100.0
ARG NODE_VERSION=22
ARG LITESTREAM_VERSION=0.5.18

FROM litestream/litestream:${LITESTREAM_VERSION} AS litestream

# The frontend: web/ -> web/dist (static files). Checks and tests are not run
# here; `just ship` ran them before this build started. A project without
# web/ gets an empty web/dist and this stage costs nothing.
FROM node:${NODE_VERSION}-bookworm-slim AS web
WORKDIR /src
ENV CI=true
# pnpm, at the version web/package.json names in "packageManager".
RUN corepack enable
COPY . .
RUN --mount=type=cache,target=/pnpm-store \
    if [ -f web/package.json ]; then \
      cd web \
      && pnpm config set store-dir /pnpm-store \
      && pnpm install --frozen-lockfile \
      && pnpm build; \
    else \
      mkdir -p web/dist; \
    fi

FROM rust:${RUST_VERSION}-slim-bookworm AS build
WORKDIR /src
# Downloads resume from the cache mount, so a flaky connection only costs a retry.
ENV CARGO_NET_RETRY=10
# A project's rust-toolchain.toml pins the full version (1.100.0, the name of
# this image's toolchain) and lists rustfmt and clippy; installing them in a
# cached layer keeps rustup from downloading them on every build.
RUN rustup component add rustfmt clippy
COPY . .
# The service crate embeds this folder (rust-embed) and its build script
# rebuilds the crate when the files change.
COPY --from=web /src/web/dist web/dist
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked -p service \
 && cp target/release/server /server \
 && mkdir /data

FROM gcr.io/distroless/cc-debian12:nonroot
ARG SERVICE
# The database lives on the /data volume, never in an image layer.
ENV DATABASE_URL=sqlite:/data/${SERVICE}.db \
    HUB_DB_PATH=/data/${SERVICE}.db \
    HTTP_ADDR=0.0.0.0:8080
COPY --from=litestream /usr/local/bin/litestream /usr/local/bin/litestream
COPY --from=build /server /app/server
COPY deploy/litestream.yml /etc/litestream.yml
# Owned by the runtime user so a fresh named volume is writable.
COPY --from=build --chown=nonroot:nonroot /data /data
# The working directory is / so that every backend default written as ./data/...
# (local file storage, the generated auth key) lands on the /data volume too.
WORKDIR /
VOLUME /data
EXPOSE 8080
USER nonroot
# Without backup: the server alone. With backup, the deployment overrides the
# entrypoint with:  litestream replicate   (which restores a missing database,
# starts /app/server as its child and replicates until it exits).
ENTRYPOINT ["/app/server"]
