#!/usr/bin/env bash
# Keep ONE database backend (sqlite, libsql or postgres) and delete the other
# two from this project. The in-memory adapters always stay (tests use them).
#
#   scripts/prune-db.sh <sqlite|libsql|postgres>
#
# Run it once, on a fresh copy of the starter. Running it again with the same
# backend changes nothing; asking for a backend that was already pruned fails.
#
# What it deletes, for each backend B that is NOT kept:
#   1. Files: every file under crates/ whose name starts with B (B.rs and
#      B_*.rs: adapters, outbox stores, the libSQL runner, build script and
#      tests). Convention: a file that belongs to one backend is named after it.
#   2. Regions, in every text file of the project (skipping .git, target,
#      node_modules, dist, brand, product): the lines from a marker line
#        // db:B:begin     (Rust)        # db:B:begin    (TOML, YAML, env, just, shell)
#      to the matching `db:B:end`, markers included. A region may name several
#      backends, comma-separated (`db:sqlite,postgres:begin`): it stays if the
#      kept backend is one of them. Regions nest. An end marker may also trail
#      the last line of its region (rustfmt moves it there after a `}`).
#      The marker lines of the kept backend's regions are removed; their
#      content stays.
#   3. Enable lines: a line whose content starts (after indentation) with
#        # db:B:enable <text>     or     // db:B:enable <text>
#      becomes `<text>` (same indentation) when B is kept, and is deleted
#      otherwise. Names may be a comma-separated list here too. This keeps one
#      configuration active in the template while the others wait commented.
#   4. Migrations: migrations/postgres unless postgres is kept;
#      migrations/sqlite only when postgres is kept (libsql reuses it).
#
# Then it runs `cargo fmt --all` if cargo is installed (removed regions can
# leave two blank lines in a row) and fails if any marker is left.
set -euo pipefail

keep="${1:-}"
case "$keep" in
  sqlite | libsql | postgres) ;;
  *)
    echo "usage: $0 <sqlite|libsql|postgres>" >&2
    exit 2
    ;;
esac

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"

marker_re='db:[a-z,]+:(begin|end|enable)'
self="scripts/prune-db.sh"

# Files of every text file that carries a marker (this script excluded).
marked_files() {
  grep -rlIE "$marker_re" . \
    --exclude-dir=.git --exclude-dir=target --exclude-dir=node_modules \
    --exclude-dir=dist --exclude-dir=brand --exclude-dir=product \
    | sed 's|^\./||' | grep -vxF "$self" || true
}

# A backend whose own files are gone was pruned by an earlier run.
if [ ! -e "crates/kit/src/outbox/$keep.rs" ]; then
  echo "prune-db: '$keep' is not in this project (already pruned?)" >&2
  exit 1
fi

backends=(sqlite libsql postgres)

# 1. Files named after a removed backend.
for b in "${backends[@]}"; do
  [ "$b" = "$keep" ] && continue
  find crates -type f \( -name "$b.rs" -o -name "${b}_*.rs" \) -print -delete \
    | sed 's/^/prune-db: deleted /'
done
find crates -type d -empty -delete

# 2 + 3. Regions and enable lines.
prune_file() {
  local file="$1" tmp
  tmp="$(mktemp)"
  if ! awk -v keep="$keep" -v file="$file" '
    function kept(names,    n, parts, i) {
      n = split(names, parts, ",")
      for (i = 1; i <= n; i++) if (parts[i] == keep) return 1
      return 0
    }
    function fail(msg) {
      printf "prune-db: %s:%d: %s\n", file, NR, msg > "/dev/stderr"
      failed = 1
      exit 1
    }
    function open_region(names) {
      depth++
      stack[depth] = names
      dropping[depth] = !kept(names)
      if (dropping[depth]) drop++
    }
    function close_region(names) {
      if (depth == 0) fail("db:" names ":end without a begin")
      if (stack[depth] != names) fail("db:" names ":end closes db:" stack[depth] ":begin")
      if (dropping[depth]) drop--
      depth--
    }
    # A marker alone on its line.
    /^[ \t]*(#|\/\/)[ \t]*db:[a-z,]+:(begin|end)[ \t]*$/ {
      names = $0
      sub(/^[ \t]*(#|\/\/)[ \t]*db:/, "", names)
      is_begin = (names ~ /:begin[ \t]*$/)
      sub(/:(begin|end)[ \t]*$/, "", names)
      if (is_begin) open_region(names); else close_region(names)
      next
    }
    # An end marker trailing the last line of its region.
    /[^ \t].*[ \t](#|\/\/)[ \t]*db:[a-z,]+:end[ \t]*$/ {
      content = $0
      sub(/[ \t]*(#|\/\/)[ \t]*db:[a-z,]+:end[ \t]*$/, "", content)
      names = $0
      sub(/^.*db:/, "", names)
      sub(/:end[ \t]*$/, "", names)
      if (drop == 0) print content
      close_region(names)
      next
    }
    # An enable line.
    /^[ \t]*(#|\/\/) db:[a-z,]+:enable / {
      if (drop > 0) next
      indent = $0
      sub(/[^ \t].*$/, "", indent)
      rest = $0
      sub(/^[ \t]*(#|\/\/) db:/, "", rest)
      names = rest
      sub(/:enable .*$/, "", names)
      text = rest
      sub(/^[a-z,]+:enable /, "", text)
      if (kept(names)) print indent text
      next
    }
    /db:[a-z,]+:(begin|end|enable)/ {
      if (drop == 0) fail("marker not at the start or end of its line: " $0)
    }
    drop == 0 { print }
    END {
      if (!failed && depth != 0) {
        printf "prune-db: %s: db:%s:begin is never closed\n", file, stack[depth] > "/dev/stderr"
        exit 1
      }
    }
  ' "$file" >"$tmp"; then
    rm -f "$tmp"
    return 1
  fi
  # Overwrite in place (keeps the file mode, e.g. executable scripts).
  cat "$tmp" >"$file"
  rm -f "$tmp"
}

status=0
while IFS= read -r file; do
  [ -n "$file" ] || continue
  prune_file "$file" || status=1
done < <(marked_files)
[ "$status" -eq 0 ] || exit 1

# 4. Migrations.
if [ "$keep" != postgres ] && [ -d migrations/postgres ]; then
  rm -rf migrations/postgres
  echo "prune-db: deleted migrations/postgres"
fi
if [ "$keep" = postgres ] && [ -d migrations/sqlite ]; then
  rm -rf migrations/sqlite
  echo "prune-db: deleted migrations/sqlite"
fi

if [ -f Cargo.toml ] && command -v cargo >/dev/null 2>&1; then
  cargo fmt --all
fi

left="$(marked_files)"
if [ -n "$left" ]; then
  echo "prune-db: markers are left in:" >&2
  echo "$left" | sed 's/^/  /' >&2
  exit 1
fi
echo "prune-db: kept $keep"
