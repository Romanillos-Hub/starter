#!/usr/bin/env bash
# Deploy target: a Linux server you manage (for example a Hetzner VPS) running
# Docker, with the hub proxy stack in front. Called by deploy/ship.sh.
#
#   DEPLOY_SSH=user@host   the server; unset means this machine's Docker
#
# Nothing is copied to the server: compose runs here and talks to the remote
# Docker over SSH, so secrets only ever exist in the container's environment.
set -euo pipefail
get() { sed -n "s/^$1=//p" "$SHIP_ALL_ENV" | tail -n 1; }

ssh_target=$(get DEPLOY_SSH)
[ -z "$ssh_target" ] || export DOCKER_HOST="ssh://$ssh_target"
project="$SHIP_SERVICE-$SHIP_ENV"

case $1 in
  deploy)
    # The proxy always listens on 80/443, so the site is scheme://host with
    # any port dropped (a port only appears when a test maps the proxy elsewhere).
    site=$(sed -E 's|^([a-z]+://[^:/]+).*|\1|' <<<"$SHIP_URL")
    if [ "$SHIP_BACKUP" = litestream ]; then entrypoint="litestream replicate"; else entrypoint=/app/server; fi
    APP_IMAGE="$SHIP_IMAGE:$SHIP_TAG" APP_ENTRYPOINT=$entrypoint APP_ENV_FILE=$SHIP_CONTAINER_ENV \
      APP_SITE=$site \
      docker compose -p "$project" -f deploy/compose.yaml up -d --pull always --remove-orphans
    ;;
  running-tag)
    id=$(docker compose -p "$project" -f deploy/compose.yaml ps -q app 2>/dev/null | head -n 1)
    [ -n "$id" ] && docker inspect -f '{{.Config.Image}}' "$id" | sed 's/.*://'
    ;;
  url) ;;   # a server has no assigned address: DEPLOY_URL is required
  *) echo "usage: $0 deploy|running-tag|url" >&2; exit 2 ;;
esac
