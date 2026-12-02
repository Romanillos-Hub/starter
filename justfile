# The starter's tasks. `just check && just test` is the definition of done.
# `just` is not installed everywhere: `pacman -S just` or `cargo install just`.
name := "starter"
pg_port := env("TEST_PG_PORT", "55432")

# Frontend (hub-frontend), ship/secrets/restore (hub-devops) and the local
# environments with hot reload (hub-starter): dev, dev-down, prod-local.
import 'web/web.just'
import 'deploy/deploy.just'
import 'dev/dev.just'

default: check

# Everything that must pass before a change is done.
check: fmt-check lint layers features web-check

fmt-check:
    cargo fmt --all --check

lint:
    cargo clippy --workspace --all-targets -- -D warnings

# The dependency rule: domain <- app <- ports/adapters.
layers:
    ./scripts/check-layers.sh

# Every scenario in features/ has a test that points at it.
features:
    python3 -I scripts/check-features.py

# Everything, on memory, SQLite and a throwaway Postgres container.
test: backend-test web-test

backend-test:
    #!/usr/bin/env bash
    set -euo pipefail
    docker run --rm -d --name {{name}}-test-pg -p {{pg_port}}:5432 -e POSTGRES_PASSWORD=test postgres:17 >/dev/null
    trap 'docker stop {{name}}-test-pg >/dev/null' EXIT
    # -h 127.0.0.1: wait for the real server, not the temporary one
    # Postgres runs during init (the first tests would fail against it).
    until docker exec {{name}}-test-pg pg_isready -h 127.0.0.1 -U postgres >/dev/null 2>&1; do sleep 0.2; done
    export TEST_POSTGRES_URL=postgres://postgres:test@localhost:{{pg_port}}/postgres
    if cargo nextest --version >/dev/null 2>&1; then
        cargo nextest run --workspace
    else
        cargo test --workspace
    fi

# Fast loop: memory and SQLite only (Postgres cases print a skip notice).
test-quick:
    cargo test --workspace
