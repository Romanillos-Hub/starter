# The starter's tasks. `just check && just test` is the definition of done.
# `just` is not installed everywhere: `pacman -S just` or `cargo install just`.
name := "starter"

# Frontend (hub-frontend), ship/secrets/restore (hub-devops) and the local
# environments with hot reload (hub-starter): dev, dev-down, prod-local.
import 'web/web.just'
import 'deploy/deploy.just'
import 'dev/dev.just'

default: check

# Run `just check` before every push (.githooks/pre-push).
hooks:
    git config core.hooksPath .githooks
    @echo "git hooks enabled: pushing now runs just check"

# Everything that must pass before a change is done.
check: fmt-check lint deny features migrations toolchain infra-test web-check

fmt-check:
    cargo fmt --all --check

# Also the dependency rule (domain <- app <- adapter/port <- service): each
# layer is a crate, so a forbidden import does not compile.
lint:
    cargo clippy --workspace --all-targets -- -D warnings

# Licences, advisories, bans and sources of the dependencies (deny.toml).
deny:
    #!/usr/bin/env bash
    if cargo deny --version >/dev/null 2>&1; then
        cargo deny check
    else
        echo "deny: cargo-deny is not installed, so licences and advisories were NOT checked."
        echo "deny: install it with: cargo install cargo-deny --locked"
    fi

# Every migration that the previous version could not run on says so, so a
# rollback never crosses it (script/migrations.py).
migrations:
    python3 -I -B script/migrations.py check

# Every Dockerfile builds with exactly the Rust of rust-toolchain.toml.
toolchain:
    ./script/check-toolchain.sh

# Every scenario in features/ has a test that points at it.
features:
    python3 -I -B script/check-features.py

# Everything, on memory and every database backend this project keeps:
# SQLite on temp files, Postgres and libSQL in throwaway containers; file
# storage on memory, a temp folder and an S3-compatible server (versitygw).
test: backend-test web-test

# The containers are described in script/with-services.sh.
backend-test:
    script/with-services.sh {{name}} just _nextest

_nextest:
    #!/usr/bin/env bash
    set -euo pipefail
    if cargo nextest --version >/dev/null 2>&1; then
        cargo nextest run --workspace
    else
        cargo test --workspace
    fi

# Coverage of the Rust workspace (cargo-llvm-cov, every backend) and the
# frontend (vitest); rewrites the badges in docs/badges/ (committed).
coverage:
    script/coverage.sh {{name}}

# Fast loop: memory and SQLite only (Postgres, libSQL and S3 cases print a
# skip notice unless TEST_POSTGRES_URL / LIBSQL_TEST_URL / TEST_S3_BUCKET are
# already set).
test-quick:
    cargo test --workspace
