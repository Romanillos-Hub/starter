#!/usr/bin/env bash
# Go back to the version shipped before the running one, keeping every row
# written since.
#
#   deploy/rollback.sh <env>            the previous version
#   deploy/rollback.sh <env> <tag>      that version
#   deploy/rollback.sh <env> [<tag>] --plan    only say what it would do
#
# Nothing in the database is undone: the previous image runs on it as it is.
# script/migrations.py lists the migrations in between and refuses when one
# of them is one the previous version cannot live with (or the previous
# version is too old to start on a newer database). Then this is
# deploy/ship.sh <env> <tag>: the same deploy and health check as any ship.
set -euo pipefail
cd "$(dirname "$0")/.."

env_name=${1:?usage: deploy/rollback.sh <env> [tag] [--plan]}
shift
tag=; plan=
for arg in "$@"; do
  case $arg in
    --plan) plan=1 ;;
    *) tag=$arg ;;
  esac
done

# The deploy history is the deploy/<env>/* tags; another machine may have
# shipped since this clone last fetched.
if git remote get-url origin >/dev/null 2>&1; then
  git fetch -q origin "refs/tags/deploy/$env_name/*:refs/tags/deploy/$env_name/*" 2>/dev/null \
    || printf 'rollback: WARNING: could not fetch the deploy tags; using the ones here\n' >&2
fi

status=0
target=$(python3 -I -B script/migrations.py rollback-plan --env "$env_name" ${tag:+--to "$tag"}) || status=$?
[ "$status" = 0 ] || exit "$status"
if [ -n "$plan" ]; then
  printf 'rollback: would ship %s to %s (run it without --plan)\n' "$target" "$env_name" >&2
  exit 0
fi
exec deploy/ship.sh "$env_name" "$target"
