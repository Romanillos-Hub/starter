#!/usr/bin/env bash
# Run a command with every backing service the tests use, in throwaway
# containers shared by all tests (they use their own ids) and removed on exit:
# Postgres, libSQL (libsql-server is the open-source server behind Bunny
# Database) and an S3-compatible server (versitygw stands in for Bunny
# Storage's S3 API). The tests find them through the TEST_* variables below;
# without them the Postgres, libSQL and S3 cases print a skip notice.
#
#   script/with-services.sh <project-name> <command> [args...]
#
# Used by `just backend-test` and `just coverage`. Ports can be moved with
# TEST_PG_PORT, TEST_LIBSQL_PORT and TEST_S3_PORT.
set -euo pipefail
name=${1:?usage: with-services.sh <project-name> <command> [args...]}
shift
# db:postgres:begin
pg_port=${TEST_PG_PORT:-25432}
# db:postgres:end
# db:libsql:begin
libsql_port=${TEST_LIBSQL_PORT:-28080}
# db:libsql:end
s3_port=${TEST_S3_PORT:-29000}

stop=()
trap 'if [ ${#stop[@]} -gt 0 ]; then docker stop "${stop[@]}" >/dev/null; fi' EXIT
# db:postgres:begin
docker run --rm -d --name "$name-test-pg" -p "$pg_port:5432" -e POSTGRES_PASSWORD=test postgres:17 >/dev/null
stop+=("$name-test-pg")
# db:postgres:end
# db:libsql:begin
# In memory: the suites commit from many tests at once, and a disk sync per
# commit keeps the single write lock long enough for some to give up.
docker run --rm -d --name "$name-test-libsql" --tmpfs /var/lib/sqld -p "$libsql_port:8080" ghcr.io/tursodatabase/libsql-server:v0.24.33 >/dev/null
stop+=("$name-test-libsql")
until curl -sf "http://127.0.0.1:$libsql_port/health" >/dev/null; do sleep 0.2; done
export LIBSQL_TEST_URL=http://127.0.0.1:$libsql_port
# db:libsql:end
# db:postgres:begin
# -h 127.0.0.1: wait for the real server, not the temporary one
# Postgres runs during init (the first tests would fail against it).
until docker exec "$name-test-pg" pg_isready -h 127.0.0.1 -U postgres >/dev/null 2>&1; do sleep 0.2; done
export TEST_POSTGRES_URL=postgres://postgres:test@localhost:$pg_port/postgres
# db:postgres:end
docker run --rm -d --name "$name-test-s3" -p "127.0.0.1:$s3_port:7070" \
    -e ROOT_ACCESS_KEY=testkey -e ROOT_SECRET_KEY=testsecret \
    --entrypoint sh versity/versitygw:v1.11.0 -c 'mkdir -p /data/test && exec versitygw posix /data' >/dev/null
stop+=("$name-test-s3")
until curl -s -o /dev/null "http://127.0.0.1:$s3_port/"; do sleep 0.2; done
export TEST_S3_ENDPOINT=http://127.0.0.1:$s3_port TEST_S3_BUCKET=test \
    TEST_S3_ACCESS_KEY_ID=testkey TEST_S3_SECRET_ACCESS_KEY=testsecret

"$@"
