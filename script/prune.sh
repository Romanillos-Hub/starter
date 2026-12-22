#!/usr/bin/env bash
# Keep what a new project chose and delete the rest: ONE database backend
# (sqlite, libsql or postgres) and ONE kind (app, or site = public site + app).
# The in-memory adapters always stay (tests use them).
#
#   script/prune.sh --db <sqlite|libsql|postgres> --kind <app|site>
#
# Run it once, on a fresh copy of the starter (new-project.sh does, then
# deletes it). Running it again with the same choices changes nothing; asking
# for something that was already pruned fails.
#
# Two groups of markers, same rules: `db:` (backends) and `kind:` (app, site).
# For each value V of a group that is NOT kept:
#   1. Files.
#      db:   every file or folder under crates/ named after V: V.rs, V_*.rs,
#            *_V_*.rs and V/ (each backend's adapters,
#            crates/adapter/src/<entity>/<entity>_V_<role>.rs; outbox stores,
#            the libSQL runner and build script).
#            Convention: what belongs to one backend is named after it.
#      kind: the paths listed in KIND_PATHS below (kind=app deletes the
#            public site: site/, its port, the contact message in domain,
#            app and adapter, its stylesheet, the dev proxy...; kind=site
#            deletes the app's own front page).
#   2. Regions, in every text file of the project (skipping .git, target,
#      node_modules, dist, brand, product): the lines from a marker line
#        // db:V:begin     (Rust, TS)    # db:V:begin    (TOML, YAML, env, just, shell, Caddyfile)
#      to the matching `db:V:end`, markers included (`kind:` likewise). A
#      region may name several values, comma-separated (`db:sqlite,postgres:begin`):
#      it stays if the kept value is one of them. Regions nest, also across
#      groups. An end marker may also trail the last line of its region
#      (rustfmt moves it there after a `}`). The marker lines of the kept
#      value's regions are removed; their content stays.
#   3. Enable lines: a line whose content starts (after indentation) with
#        # db:V:enable <text>     or     // db:V:enable <text>
#      becomes `<text>` (same indentation) when V is kept, and is deleted
#      otherwise. Names may be a comma-separated list here too. This keeps one
#      configuration active in the template while the others wait commented.
#   4. Migrations: db/migration/postgres unless postgres is kept;
#      db/migration/sqlite only when postgres is kept (libsql reuses it).
#
# Then it runs `cargo fmt --all` if cargo is installed (removed regions can
# leave two blank lines in a row) and fails if any marker is left. Nothing
# formats web/ here (node_modules may not exist yet), so in TS/CSS the blank
# line that separates a region from its neighbours goes INSIDE the region,
# after `begin`: then removing it leaves no stray blank line for Biome.
set -euo pipefail

usage() {
  echo "usage: $0 --db <sqlite|libsql|postgres> --kind <app|site>" >&2
  exit 2
}
db=
kind=
while [ "$#" -gt 0 ]; do
  case "$1" in
    --db) db="${2:-}"; shift 2 || usage ;;
    --kind) kind="${2:-}"; shift 2 || usage ;;
    *) usage ;;
  esac
done
case "$db" in sqlite | libsql | postgres) ;; *) usage ;; esac
case "$kind" in app | site) ;; *) usage ;; esac

# What only the public site needs (kind=site); deleted for kind=app.
KIND_PATHS_site=(
  site
  crates/port/src/site
  crates/port/src/site.rs
  crates/port/askama.toml
  crates/port/tests/it/site.rs
  crates/port/tests/it/fixture/site
  crates/domain/src/contact.rs
  crates/app/src/command/send_contact_message.rs
  crates/app/tests/it/command/send_contact_message.rs
  api/openapi/site.yaml
  web/src/api/site.d.ts
  web/src/features/site
  web/src/site.css
  web/e2e/site.spec.ts
  dev/Caddyfile
)
# What only an app-only project needs (kind=app); deleted for kind=site,
# where the public site is the front door.
KIND_PATHS_app=(
  web/src/features/landing
)

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"

marker_re='(db|kind):[a-z,]+:(begin|end|enable)'
self="script/prune.sh"

# Files of every text file that carries a marker (this script excluded).
marked_files() {
  grep -rlIE "$marker_re" . \
    --exclude-dir=.git --exclude-dir=target --exclude-dir=node_modules \
    --exclude-dir=dist --exclude-dir=brand --exclude-dir=product \
    | sed 's|^\./||' | grep -vxF "$self" || true
}

# A choice whose own files are gone was pruned by an earlier run.
if [ ! -e "crates/common/src/outbox/outbox_${db}_store.rs" ]; then
  echo "prune: database '$db' is not in this project (already pruned?)" >&2
  exit 1
fi
if [ "$kind" = site ] && [ ! -d crates/port/src/site ]; then
  echo "prune: kind 'site' is not in this project (already pruned?)" >&2
  exit 1
fi

backends=(sqlite libsql postgres)

# 1. Files and folders named after a removed backend; paths of a removed kind.
for b in "${backends[@]}"; do
  [ "$b" = "$db" ] && continue
  find crates -path '*/target' -prune -o -type d -name "$b" -print \
    | while IFS= read -r dir; do rm -rf "$dir"; echo "prune: deleted $dir"; done
  find crates -path '*/target' -prune -o -type f \( -name "$b.rs" -o -name "${b}_*.rs" -o -name "*_${b}_*.rs" \) -print \
    | while IFS= read -r file; do rm -f "$file"; echo "prune: deleted $file"; done
done
if [ "$kind" = app ]; then removed=("${KIND_PATHS_site[@]}"); else removed=("${KIND_PATHS_app[@]}"); fi
for path in "${removed[@]}"; do
  if [ -e "$path" ]; then
    rm -rf "$path"
    echo "prune: deleted $path"
  fi
done
find crates -type d -empty -delete

# 2 + 3. Regions and enable lines.
# One pass per group over a file: `group` is db or kind, `keep` its value.
prune_file() {
  local file="$1" group="$2" keep="$3" tmp
  tmp="$(mktemp)"
  if ! awk -v keep="$keep" -v group="$group" -v file="$file" '
    function kept(names,    n, parts, i) {
      n = split(names, parts, ",")
      for (i = 1; i <= n; i++) if (parts[i] == keep) return 1
      return 0
    }
    function fail(msg) {
      printf "prune: %s:%d: %s\n", file, NR, msg > "/dev/stderr"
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
      if (depth == 0) fail(group ":" names ":end without a begin")
      if (stack[depth] != names) fail(group ":" names ":end closes " group ":" stack[depth] ":begin")
      if (dropping[depth]) drop--
      depth--
    }
    BEGIN {
      alone = "^[ \t]*(#|//)[ \t]*" group ":[a-z,]+:(begin|end)[ \t]*$"
      trailing = "[^ \t].*[ \t](#|//)[ \t]*" group ":[a-z,]+:end[ \t]*$"
      enable = "^[ \t]*(#|//) " group ":[a-z,]+:enable "
      any = group ":[a-z,]+:(begin|end|enable)"
    }
    # A marker alone on its line.
    $0 ~ alone {
      names = $0
      sub("^[ \t]*(#|//)[ \t]*" group ":", "", names)
      is_begin = (names ~ /:begin[ \t]*$/)
      sub(/:(begin|end)[ \t]*$/, "", names)
      if (is_begin) open_region(names); else close_region(names)
      next
    }
    # An end marker trailing the last line of its region.
    $0 ~ trailing {
      content = $0
      sub("[ \t]*(#|//)[ \t]*" group ":[a-z,]+:end[ \t]*$", "", content)
      names = $0
      sub("^.*" group ":", "", names)
      sub(/:end[ \t]*$/, "", names)
      if (drop == 0) print content
      close_region(names)
      next
    }
    # An enable line.
    $0 ~ enable {
      if (drop > 0) next
      indent = $0
      sub(/[^ \t].*$/, "", indent)
      rest = $0
      sub("^[ \t]*(#|//) " group ":", "", rest)
      names = rest
      sub(/:enable .*$/, "", names)
      text = rest
      sub(/^[a-z,]+:enable /, "", text)
      if (kept(names)) print indent text
      next
    }
    $0 ~ any {
      if (drop == 0) fail("marker not at the start or end of its line: " $0)
    }
    drop == 0 { print }
    END {
      if (!failed && depth != 0) {
        printf "prune: %s: %s:%s:begin is never closed\n", file, group, stack[depth] > "/dev/stderr"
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
  prune_file "$file" db "$db" || status=1
  prune_file "$file" kind "$kind" || status=1
done < <(marked_files)
[ "$status" -eq 0 ] || exit 1

# 4. Migrations.
if [ "$db" != postgres ] && [ -d db/migration/postgres ]; then
  rm -rf db/migration/postgres
  echo "prune: deleted db/migration/postgres"
fi
if [ "$db" = postgres ] && [ -d db/migration/sqlite ]; then
  rm -rf db/migration/sqlite
  echo "prune: deleted db/migration/sqlite"
fi

if [ -f Cargo.toml ] && command -v cargo >/dev/null 2>&1; then
  cargo fmt --all
fi

left="$(marked_files)"
if [ -n "$left" ]; then
  echo "prune: markers are left in:" >&2
  echo "$left" | sed 's/^/  /' >&2
  exit 1
fi
echo "prune: kept database $db, kind $kind"
