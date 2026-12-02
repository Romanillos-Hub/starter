#!/usr/bin/env bash
# Enforce the dependency rule (domain <- app <- ports/adapters) by scanning
# imports. This is the hub's equivalent of Go's go-cleanarch; run it in
# `just check` and in CI.
#
#   check-layers.sh [SRC_DIR ...]
#
# With no arguments it checks every directory under the current one that
# contains a `domain/` folder (or domain.rs) next to an `app/` folder (or app.rs).
# Exit status: 0 clean, 1 violations found.
set -euo pipefail

if [ "$#" -gt 0 ]; then
  roots=("$@")
else
  mapfile -t roots < <(find . \( -type d -name domain -o -type f -name domain.rs \) \
    -not -path '*/target/*' -not -path '*/.git/*' \
    -exec sh -c '[ -e "$(dirname "$1")/app" ] || [ -e "$(dirname "$1")/app.rs" ]' _ {} \; \
    -exec dirname {} \; | sort -u)
fi

if [ "${#roots[@]}" -eq 0 ]; then
  echo "check-layers: no domain/ + app/ layout found" >&2
  exit 1
fi

status=0

# check <root> <layer> <regex of what that layer must not mention> <why>
check() {
  local root=$1 layer=$2 forbidden=$3 why=$4
  local paths=()
  [ -d "$root/$layer" ] && paths+=("$root/$layer")
  [ -f "$root/$layer.rs" ] && paths+=("$root/$layer.rs")
  [ "${#paths[@]}" -eq 0 ] && return 0
  local hits
  # Ignore comment lines so prose may mention other layers.
  hits=$(grep -rnE --include='*.rs' "$forbidden" "${paths[@]}" | grep -vE '^[^:]+:[0-9]+:\s*//' || true)
  if [ -n "$hits" ]; then
    echo "LAYER VIOLATION in $layer/: $why"
    echo "$hits" | sed 's/^/  /'
    status=1
  fi
}

for root in "${roots[@]}"; do
  check "$root" domain \
    '\bcrate::(app|ports|adapters)\b|\b(sqlx|libsql|axum|tower|tower_http|reqwest|tokio|hyper)::' \
    'domain is pure business logic: no outer layers, no I/O or framework crates'
  check "$root" app \
    '\bcrate::(ports|adapters)\b|\b(sqlx|libsql|axum|tower_http|reqwest|hyper)::' \
    'app orchestrates through traits: no ports, adapters, database or HTTP crates'
  check "$root" ports \
    '\bcrate::adapters\b|\b(sqlx|libsql)::' \
    'ports call the app layer; they never reach adapters or the database'
  check "$root" adapters \
    '\bcrate::ports\b|\baxum::' \
    'adapters implement app/domain traits; they never depend on ports'
done

[ "$status" -eq 0 ] && echo "check-layers: ok (${#roots[@]} module tree(s))"
exit "$status"
