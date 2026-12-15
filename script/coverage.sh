#!/usr/bin/env bash
# Coverage of the Rust workspace (cargo-llvm-cov, against every backend the
# test setup supports) and of the frontend (vitest), then the README badges.
# Raw reports stay under target/coverage and web/coverage (git-ignored); only
# docs/badges/*.svg is committed. Run through `just coverage`, which `just ship`
# also does.
set -euo pipefail
cd "$(dirname "$0")/.."
name=${1:?usage: coverage.sh <project-name>}

command -v cargo-llvm-cov >/dev/null || {
  echo "coverage: cargo-llvm-cov is not installed: cargo install cargo-llvm-cov, then rustup component add llvm-tools-preview" >&2
  exit 1
}
mkdir -p target/coverage

# Rust: the same containers as `just test`. Test code and build scripts are not
# what we measure.
script/with-services.sh "$name" cargo llvm-cov --workspace \
  --ignore-filename-regex '(/tests/|/build\.rs$|libsql_build\.rs$)' \
  --json --summary-only --output-path target/coverage/rust.json
# A browsable report from the same run's data.
cargo llvm-cov report --html --output-dir target/coverage/html \
  --ignore-filename-regex '(/tests/|/build\.rs$|libsql_build\.rs$)' >/dev/null

# Frontend unit tests. From inside web/, so corepack runs the pnpm it pins.
(cd web && pnpm install --frozen-lockfile >/dev/null && pnpm coverage)

python3 -I -B script/badges.py --coverage target/coverage/rust.json web/coverage/coverage-summary.json
