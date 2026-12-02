#!/usr/bin/env bash
# The Rust version in every Dockerfile (ARG RUST_VERSION) must be exactly the
# channel in rust-toolchain.toml. The image tag `rust:1.100` moves to the
# latest patch release (1.100.1); if the toolchain file pins 1.100.0, rustup
# downloads a whole second toolchain on every build (seen 2026-12-02).
set -euo pipefail
cd "$(dirname "$0")/.."
want=$(sed -n 's/^channel *= *"\(.*\)"/\1/p' rust-toolchain.toml)
[ -n "$want" ] || { echo "check-toolchain: no channel in rust-toolchain.toml" >&2; exit 1; }
status=0
while IFS= read -r file; do
  have=$(sed -n 's/^ARG RUST_VERSION=//p' "$file")
  [ -z "$have" ] && continue
  if [ "$have" != "$want" ]; then
    echo "check-toolchain: $file has RUST_VERSION=$have, rust-toolchain.toml has $want" >&2
    status=1
  fi
done < <(find . -name '*Dockerfile' -not -path './target/*' -not -path '*/node_modules/*')
[ $status = 0 ] && echo "check-toolchain: every Dockerfile uses Rust $want"
exit $status
