#!/usr/bin/env bash
# Run a command (the browser tests) with the databases their three servers
# need, the project's own kind of database, each empty, removed on exit.
#
#   web/scripts/with-e2e-db.sh <name> <command...>
#
# playwright.config.ts reads E2E_DATABASE_URL_MAIN, _FRESH and _SHORT;
# without them (SQLite) each server gets a fresh file under web/.e2e/.
set -euo pipefail
name=${1:?usage: with-e2e-db.sh <name> <command...>}
shift
stop=()
trap 'if [ ${#stop[@]} -gt 0 ]; then docker stop "${stop[@]}" >/dev/null; fi' EXIT

# db:libsql:begin
# libsql-server, the open-source server behind Bunny Database: one per
# test server, so the "first run" server starts from an empty database.
libsql() { # <which> <port>
  docker run --rm -d --name "$name-e2e-libsql-$1" -p "127.0.0.1:$2:8080" \
    ghcr.io/tursodatabase/libsql-server:v0.24.33 >/dev/null
  stop+=("$name-e2e-libsql-$1")
}
main_port=${E2E_LIBSQL_MAIN_PORT:-58091}
fresh_port=${E2E_LIBSQL_FRESH_PORT:-58092}
short_port=${E2E_LIBSQL_SHORT_PORT:-58093}
libsql main "$main_port"
libsql fresh "$fresh_port"
libsql short "$short_port"
for port in "$main_port" "$fresh_port" "$short_port"; do
  until curl -sf "http://127.0.0.1:$port/health" >/dev/null; do sleep 0.2; done
done
export E2E_DATABASE_URL_MAIN=http://127.0.0.1:$main_port
export E2E_DATABASE_URL_FRESH=http://127.0.0.1:$fresh_port
export E2E_DATABASE_URL_SHORT=http://127.0.0.1:$short_port
# db:libsql:end
# db:postgres:enable # One Postgres with three databases, one per test server.
# db:postgres:enable pg_port=${E2E_PG_PORT:-55433}
# db:postgres:enable docker run --rm -d --name "$name-e2e-pg" -p "127.0.0.1:$pg_port:5432" -e POSTGRES_PASSWORD=test postgres:17 >/dev/null
# db:postgres:enable stop+=("$name-e2e-pg")
# db:postgres:enable # -h 127.0.0.1: wait for the real server, not the one Postgres runs during init.
# db:postgres:enable until docker exec "$name-e2e-pg" pg_isready -h 127.0.0.1 -U postgres >/dev/null 2>&1; do sleep 0.2; done
# db:postgres:enable docker exec "$name-e2e-pg" psql -U postgres -qc 'CREATE DATABASE fresh' >/dev/null
# db:postgres:enable docker exec "$name-e2e-pg" psql -U postgres -qc 'CREATE DATABASE short' >/dev/null
# db:postgres:enable export E2E_DATABASE_URL_MAIN=postgres://postgres:test@127.0.0.1:$pg_port/postgres
# db:postgres:enable export E2E_DATABASE_URL_FRESH=postgres://postgres:test@127.0.0.1:$pg_port/fresh
# db:postgres:enable export E2E_DATABASE_URL_SHORT=postgres://postgres:test@127.0.0.1:$pg_port/short

"$@"
