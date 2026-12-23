#!/usr/bin/env bash
# Ship this project to one environment, from this machine.
#
#   deploy/ship.sh <env>          check, test, build, push, deploy, verify
#   deploy/ship.sh <env> <tag>    deploy an image that was already pushed
#                                 (this is the rollback)
#
# Reads deploy/<env>.env (plain, committed) and deploy/<env>.secrets.env
# (encrypted with sops, committed). Variables named DEPLOY_* configure this
# script; every other variable is passed to the container.
set -euo pipefail
cd "$(dirname "$0")/.."

env_name=${1:?usage: deploy/ship.sh <env> [tag]}
existing_tag=${2:-}
plain=deploy/$env_name.env
secrets=deploy/$env_name.secrets.env

say() { printf '\n==> %s\n' "$*"; }
die() { printf 'ship: %s\n' "$*" >&2; exit 1; }
need() { command -v "$1" >/dev/null || die "$1 is not installed"; }

[ -f "$plain" ] || die "$plain does not exist"
need docker; need git; need curl; need jq

# --- configuration ---------------------------------------------------------
work=$(mktemp -d "${XDG_RUNTIME_DIR:-/tmp}/ship.XXXXXX")   # RAM-backed where possible
chmod 700 "$work"
trap 'rm -rf "$work"' EXIT

cp "$plain" "$work/all.env"
if [ -f "$secrets" ]; then
  need sops
  # Never printed, never written outside the 0700 temp dir, removed on exit.
  sops decrypt --input-type dotenv --output-type dotenv "$secrets" >"$work/secrets.env" \
    || die "cannot decrypt $secrets (is your age key in place? see the secrets reference)"
  printf '\n' >>"$work/all.env"
  cat "$work/secrets.env" >>"$work/all.env"
fi
get() { sed -n "s/^$1=//p" "$work/all.env" | tail -n 1; }
# What the container receives: everything except DEPLOY_*, comments and blanks.
grep -Ev '^(DEPLOY_[A-Z0-9_]*=|#|[[:space:]]*$)' "$work/all.env" >"$work/container.env" || true

service=$(get DEPLOY_SERVICE);  [ -n "$service" ] || die "DEPLOY_SERVICE is missing in $plain"
image=$(get DEPLOY_IMAGE);      [ -n "$image" ]   || die "DEPLOY_IMAGE is missing in $plain"
target=$(get DEPLOY_TARGET);    [ -n "$target" ]  || die "DEPLOY_TARGET is missing in $plain"
url=$(get DEPLOY_URL)           # may be empty on a first ship to a target that assigns the address
backup=$(get DEPLOY_BACKUP);    backup=${backup:-litestream}
[ -x "deploy/targets/$target.sh" ] || die "unknown DEPLOY_TARGET '$target' (no deploy/targets/$target.sh)"

# /metrics describes the service's internals and is served on the public URL
# (that is how the monitoring stack reaches it), so it must ask for a token.
if [ "$(get METRICS_ENABLED)" != false ] && [ -z "$(get METRICS_TOKEN)" ]; then
  die "METRICS_TOKEN is missing: 'just infra-apply' makes it, or put this project's own (openssl rand -hex 32) in $secrets (or set METRICS_ENABLED=false)"
fi

# Test-only knobs must never reach a deployment (the server also rejects
# values above the default access lifetime, but not shipping them at all is
# the rule).
if [ -n "$(get TEST_ACCESS_TOKEN_TTL_SECS)" ]; then
  die "TEST_ACCESS_TOKEN_TTL_SECS is for tests only: remove it from $plain and $secrets"
fi

case $backup in
  litestream)
    for v in BACKUP_S3_ENDPOINT BACKUP_S3_REGION BACKUP_S3_BUCKET BACKUP_S3_PATH \
             BACKUP_S3_ACCESS_KEY_ID BACKUP_S3_SECRET_ACCESS_KEY; do
      [ -n "$(get $v)" ] || die "DEPLOY_BACKUP=litestream needs $v"
    done ;;
  none)
    # The data lives in a managed database (Postgres, or libSQL such as Bunny
    # Database) that keeps its own backups; the container keeps nothing.
    get DATABASE_URL | grep -Eq '^(postgres(ql)?|libsql|https?)://' \
      || die "DEPLOY_BACKUP=none is only for a database outside the container (DATABASE_URL postgres://, libsql:// or https://): a SQLite volume without backup is one disk failure from gone" ;;
  *) die "DEPLOY_BACKUP must be litestream or none" ;;
esac

# --- build -----------------------------------------------------------------
if [ -n "$existing_tag" ]; then
  tag=$existing_tag
  say "Redeploying existing image $image:$tag (no checks, no build)"
  docker pull -q "$image:$tag" >/dev/null 2>&1 || die "$image:$tag is not in the registry"
else
  if [ -n "$(git status --porcelain)" ]; then
    die "uncommitted changes: commit first, so the image tag names exactly what is running"
  fi
  branch=$(get DEPLOY_BRANCH)
  if [ -n "$branch" ] && [ "$(git branch --show-current)" != "$branch" ]; then
    die "$env_name ships from branch '$branch', but this is '$(git branch --show-current)'"
  fi
  tag=$(git rev-parse --short=12 HEAD)
  need just
  say "just check && just test"
  just check
  just test
  say "Building $image:$tag"
  docker build --platform linux/amd64 --build-arg SERVICE="$service" \
    --label org.opencontainers.image.revision="$(git rev-parse HEAD)" \
    -f docker/Dockerfile -t "$image:$tag" .
  say "Pushing $image:$tag"
  docker push "$image:$tag"
fi

# --- infrastructure drift (read-only, never blocks) -------------------------
# deploy/bunny.toml is the desired state of the bunny.net account. Planning
# changes nothing; `just infra-apply` is the only thing that creates.
if [ "$target" = bunny ] && [ -f deploy/bunny.toml ]; then
  say "Infrastructure plan (deploy/bunny.toml)"
  python3 -I -B script/bunny-apply.py --plan --env "$env_name" --env-file "$work/all.env" \
    || printf 'ship: WARNING: infrastructure differs from deploy/bunny.toml, or could not be read (just infra-apply)\n' >&2
fi

# --- deploy ----------------------------------------------------------------
say "Deploying to $env_name ($target)"
export SHIP_ENV=$env_name SHIP_SERVICE=$service SHIP_IMAGE=$image SHIP_TAG=$tag \
       SHIP_URL=$url SHIP_BACKUP=$backup SHIP_ALL_ENV=$work/all.env \
       SHIP_CONTAINER_ENV=$work/container.env
"deploy/targets/$target.sh" deploy
if [ -z "$url" ]; then
  url=$("deploy/targets/$target.sh" url || true)
  [ -n "$url" ] || die "DEPLOY_URL is not set and the target did not report an address"
  printf 'ship: the platform assigned %s; set DEPLOY_URL (and AUTH_ISSUER) in %s (bunny: just infra-apply %s --fix-drift does it)\n' "$url" "$plain" "$env_name"
fi

# --- verify ----------------------------------------------------------------
say "Waiting for $url/health"
deadline=$(( $(date +%s) + ${SHIP_HEALTH_TIMEOUT:-300} ))
status=
while [ "$(date +%s)" -lt "$deadline" ]; do
  # 200 means ok or degraded (a non-critical connection is down); 503 is down.
  # Both must hold: the new tag is the one running, and it answers healthy.
  # (During a rollout the old version may still be the one answering.)
  running=$("deploy/targets/$target.sh" running-tag || true)
  if [ "$running" = "$tag" ] && body=$(curl -fsS --max-time 5 "$url/health" 2>/dev/null); then
    status=$(jq -r .status <<<"$body" 2>/dev/null || true)
    if [ "$status" = ok ] || [ "$status" = degraded ]; then break; fi
  fi
  status=
  sleep 3
done
if [ "$status" != ok ] && [ "$status" != degraded ]; then
  die "$url/health did not answer ok in time. Running tag: ${running:-unknown}. Roll back with: deploy/ship.sh $env_name <previous-tag>"
fi
[ "$running" = "$tag" ] || die "health is $status but the running tag is '${running:-unknown}', not '$tag'"
[ "$status" = ok ] || printf 'ship: WARNING: /health is degraded: %s\n' "$body" >&2

# Deploy history lives in git: one tag per ship, on the commit that is running.
if git rev-parse -q --verify "$tag^{commit}" >/dev/null 2>&1; then
  git_tag="deploy/$env_name/$(date -u +%Y%m%d-%H%M%S)"
  git tag "$git_tag" "$tag"
  if git remote get-url origin >/dev/null 2>&1; then
    git push -q origin "$git_tag" || printf 'ship: WARNING: could not push tag %s\n' "$git_tag" >&2
  fi
fi
# Refresh the README badges (docs/badges), in a project that has them. The image is already built from the
# commit, so a failure here only warns; the changed SVGs are for the next commit.
if [ -z "$existing_tag" ] && just --summary | grep -qw coverage; then
  say "Refreshing coverage badges"
  just coverage || printf 'ship: WARNING: coverage badges not refreshed (just coverage)\n' >&2
  git diff --quiet -- docs/badges || printf 'ship: docs/badges changed: commit them\n'
fi
say "Shipped $image:$tag to $env_name ($url, health: $status)"
