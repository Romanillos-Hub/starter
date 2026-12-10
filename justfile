# The starter's tasks. `just check && just test` is the definition of done.
# `just` is not installed everywhere: `pacman -S just` or `cargo install just`.
name := "starter"
pg_port := env("TEST_PG_PORT", "55432")
s3_port := env("TEST_S3_PORT", "59000")
# db:libsql:begin
libsql_port := env("TEST_LIBSQL_PORT", "58080")
# db:libsql:end

# Frontend (hub-frontend), ship/secrets/restore (hub-devops) and the local
# environments with hot reload (hub-starter): dev, dev-down, prod-local.
import 'web/web.just'
import 'deploy/deploy.just'
import 'dev/dev.just'

default: check

# Everything that must pass before a change is done.
check: fmt-check lint features toolchain infra-test web-check

fmt-check:
    cargo fmt --all --check

# Also the dependency rule (domain <- app <- adapter/port <- service): each
# layer is a crate, so a forbidden import does not compile.
lint:
    cargo clippy --workspace --all-targets -- -D warnings

# Every Dockerfile builds with exactly the Rust of rust-toolchain.toml.
toolchain:
    ./scripts/check-toolchain.sh

# Every scenario in features/ has a test that points at it.
features:
    python3 -I scripts/check-features.py

# Everything, on memory and every database backend this project keeps:
# SQLite on temp files, Postgres and libSQL in throwaway containers; file
# storage on memory, a temp folder and an S3-compatible server (versitygw).
test: backend-test web-test

# Each container is shared by all tests (they use their own ids) and removed
# on exit. libsql-server is the open-source server behind Bunny Database;
# versitygw stands in for Bunny Storage's S3 API.
backend-test:
    #!/usr/bin/env bash
    set -euo pipefail
    stop=()
    trap 'if [ ${#stop[@]} -gt 0 ]; then docker stop "${stop[@]}" >/dev/null; fi' EXIT
    # db:postgres:begin
    docker run --rm -d --name {{name}}-test-pg -p {{pg_port}}:5432 -e POSTGRES_PASSWORD=test postgres:17 >/dev/null
    stop+=({{name}}-test-pg)
    # db:postgres:end
    # db:libsql:begin
    docker run --rm -d --name {{name}}-test-libsql -p {{libsql_port}}:8080 ghcr.io/tursodatabase/libsql-server:v0.24.33 >/dev/null
    stop+=({{name}}-test-libsql)
    until curl -sf http://127.0.0.1:{{libsql_port}}/health >/dev/null; do sleep 0.2; done
    export LIBSQL_TEST_URL=http://127.0.0.1:{{libsql_port}}
    # db:libsql:end
    # db:postgres:begin
    # -h 127.0.0.1: wait for the real server, not the temporary one
    # Postgres runs during init (the first tests would fail against it).
    until docker exec {{name}}-test-pg pg_isready -h 127.0.0.1 -U postgres >/dev/null 2>&1; do sleep 0.2; done
    export TEST_POSTGRES_URL=postgres://postgres:test@localhost:{{pg_port}}/postgres
    # db:postgres:end
    docker run --rm -d --name {{name}}-test-s3 -p 127.0.0.1:{{s3_port}}:7070 \
        -e ROOT_ACCESS_KEY=testkey -e ROOT_SECRET_KEY=testsecret \
        --entrypoint sh versity/versitygw:v1.11.0 -c 'mkdir -p /data/test && exec versitygw posix /data' >/dev/null
    stop+=({{name}}-test-s3)
    until curl -s -o /dev/null http://127.0.0.1:{{s3_port}}/; do sleep 0.2; done
    export TEST_S3_ENDPOINT=http://127.0.0.1:{{s3_port}} TEST_S3_BUCKET=test \
        TEST_S3_ACCESS_KEY_ID=testkey TEST_S3_SECRET_ACCESS_KEY=testsecret
    if cargo nextest --version >/dev/null 2>&1; then
        cargo nextest run --workspace
    else
        cargo test --workspace
    fi

# Fast loop: memory and SQLite only (Postgres, libSQL and S3 cases print a
# skip notice unless TEST_POSTGRES_URL / LIBSQL_TEST_URL / TEST_S3_BUCKET are
# already set).
test-quick:
    cargo test --workspace
