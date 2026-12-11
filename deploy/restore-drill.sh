#!/usr/bin/env bash
# Prove that an environment's backup can be restored: download it into a
# throwaway Docker volume, run SQLite's full integrity check, report, clean up.
# Touches nothing in the running deployment. A backup that has never been
# restored is a hope, not a backup: run this after the first ship and monthly.
#
#   deploy/restore-drill.sh <env>
set -euo pipefail
cd "$(dirname "$0")/.."
env_name=${1:?usage: deploy/restore-drill.sh <env>}
plain=deploy/$env_name.env
secrets=deploy/$env_name.secrets.env
die() { printf 'restore-drill: %s\n' "$*" >&2; exit 1; }
[ -f "$plain" ] || die "$plain does not exist"

work=$(mktemp -d "${XDG_RUNTIME_DIR:-/tmp}/drill.XXXXXX"); chmod 700 "$work"
volume=restore-drill-$$
trap 'rm -rf "$work"; docker volume rm -f "$volume" >/dev/null 2>&1 || true' EXIT

cp "$plain" "$work/all.env"
if [ -f "$secrets" ]; then
  printf '\n' >>"$work/all.env"
  sops decrypt --input-type dotenv --output-type dotenv "$secrets" >>"$work/all.env" || die "cannot decrypt $secrets"
fi
if [ "$(sed -n 's/^DEPLOY_BACKUP=//p' "$work/all.env" | tail -n 1)" = none ]; then
  echo "$env_name keeps its data in a managed database (DEPLOY_BACKUP=none): restore it with the provider's tools; there is no Litestream backup to drill."
  exit 0
fi
grep -E '^BACKUP_S3_[A-Z_]+=' "$work/all.env" >"$work/backup.env" || die "no BACKUP_S3_* variables for $env_name"
version=$(sed -n 's/^ARG LITESTREAM_VERSION=//p' docker/Dockerfile)

echo "==> Restoring the $env_name backup into a throwaway volume"
# shellcheck disable=SC2086  # RESTORE_DRILL_DOCKER_ARGS is a list of extra docker arguments
docker run --rm ${RESTORE_DRILL_DOCKER_ARGS:-} --env-file "$work/backup.env" -e HUB_DB_PATH=/restore/drill.db \
  -v "$PWD/deploy/litestream.yml:/etc/litestream.yml:ro" -v "$volume:/restore" \
  "litestream/litestream:$version" restore -integrity-check full /restore/drill.db \
  || die "restore failed: the $env_name backup is NOT usable"
size=$(docker run --rm -v "$volume:/restore:ro" --entrypoint sh "litestream/litestream:$version" -c 'wc -c </restore/drill.db')
[ "${size:-0}" -gt 0 ] || die "restore produced an empty file"
echo "==> Restore drill passed: $env_name backup restored ($size bytes) and passed the full integrity check"
