#!/usr/bin/env bash
# Deploy target: bunny.net Magic Containers. Called by deploy/ship.sh.
#
# The app is named <service>-<env> and is created on the first deploy, then
# updated in place. With SQLite (DEPLOY_BACKUP=litestream) it runs as ONE
# instance in ONE region with a persistent volume at /data: each instance gets
# its own blank volume, so a second instance would be a second, empty
# database. With the database outside the container (DEPLOY_BACKUP=none:
# Bunny Database, Postgres) there is no volume and the container is stateless.
#
#   DEPLOY_BUNNY_API_KEY      account API key (in the encrypted secrets file)
#   DEPLOY_BUNNY_REGION       region id, e.g. DE (see `bunny.sh regions`)
#   DEPLOY_BUNNY_REGISTRY_ID  image registry id; empty: the account's own for that image,
#                             or bunny's public one (`bunny.sh registry` says which)
#   DEPLOY_BUNNY_VOLUME_GB    size of the /data volume, default 1 (can grow, never shrink);
#                             only with DEPLOY_BACKUP=litestream
#
# API: https://api.bunny.net/mc (reference: bunny.net/docs/magic-containers/api-reference)
set -euo pipefail
get() { sed -n "s/^$1=//p" "$SHIP_ALL_ENV" | tail -n 1; }
die() { printf 'bunny: %s\n' "$*" >&2; exit 1; }

key=$(get DEPLOY_BUNNY_API_KEY); [ -n "$key" ] || die "DEPLOY_BUNNY_API_KEY is missing from the secrets file"
api=https://api.bunny.net/mc

# call METHOD PATH [JSON-FILE]  -> body on stdout; fails with bunny's message.
call() {
  local out code
  out=$(mktemp)
  code=$(curl -sS -o "$out" -w '%{http_code}' -X "$1" "$api$2" \
    -H "AccessKey: $key" -H 'Accept: application/json' \
    ${3:+-H 'Content-Type: application/json' --data-binary "@$3"})
  if [ "${code:0:1}" != 2 ]; then
    printf 'bunny: %s %s answered %s: %s\n' "$1" "$2" "$code" "$(head -c 2000 "$out")" >&2
    rm -f "$out"; return 1
  fi
  cat "$out"; rm -f "$out"
}

app_name() { echo "$SHIP_SERVICE-$SHIP_ENV"; }
app_id() { call GET "/apps?perPage=1000" | jq -r --arg n "$(app_name)" '[.items[]? | select(.name == $n) | .id][0] // empty'; }

# The registry of the account that holds the image: the one logged in as the
# image's owner, else the public one of the same host.
registry_id() {
  local host owner
  host=$(sed -nE 's|^([^/]+\.[^/]+)/.*$|\1|p' <<<"$SHIP_IMAGE"); host=${host:-docker.io}
  owner=$(sed -E 's|^([^/]+\.[^/]+/)?([^/]+)/.*$|\2|' <<<"$SHIP_IMAGE")
  call GET /registries | jq -r --arg h "$host" --arg o "$owner" '
    [.items[]? | select(.hostName == $h)] | (map(select(.userName == $o)) + map(select(.isPublic)))[0].id // empty'
}

# The container definition, as JSON, from the env file ship.sh prepared.
container_json() { # $1 = include the fields that only exist at creation (true|false)
  local registry namespace name
  registry=$(get DEPLOY_BUNNY_REGISTRY_ID); registry=${registry:-$(registry_id)}
  [ -n "$registry" ] || die "no image registry in the account for $SHIP_IMAGE: add it in bunny's dashboard (Image Registries)"
  # docker.io/acme/akela -> namespace acme, name akela
  namespace=$(sed -E 's|^([^/]+\.[^/]+/)?([^/]+)/.*$|\2|' <<<"$SHIP_IMAGE")
  name=${SHIP_IMAGE##*/}
  jq -n --rawfile env "$SHIP_CONTAINER_ENV" --arg registry "$registry" --arg ns "$namespace" --arg name "$name" \
        --arg tag "$SHIP_TAG" --arg backup "$SHIP_BACKUP" --argjson create "$1" '
    def probe(path; code): { httpGet: { request: { path: path, portNumber: 8080 }, response: { expectedStatusCode: code } },
                             initialDelaySeconds: 2, periodSeconds: 10, timeoutSeconds: 7, failureThreshold: 3 };
    {
      imageRegistryId: $registry, imageNamespace: $ns, imageName: $name, imageTag: $tag,
      imagePullPolicy: "always",
      entryPoint: (if $backup == "litestream"
                   then { commandArray: ["litestream"], argumentsArray: ["replicate"] }
                   else { commandArray: ["/app/server"], argumentsArray: [] } end),
      probes: {
        # /health checks every connection; /healthz only that the process answers.
        # Liveness must not depend on the database: a restart does not repair it.
        startup:   (probe("/health"; "ok") + { failureThreshold: 30, periodSeconds: 5 }),
        readiness: probe("/health"; "ok"),
        liveness:  probe("/healthz"; "noContent")
      },
      environmentVariables: (
        [ $env | split("\n")[] | select(test("^[A-Za-z_][A-Za-z0-9_]*=")) | capture("^(?<name>[^=]+)=(?<value>.*)$") ]
        # The bunny CDN is the proxy in front of the container.
        + [ { name: "CLIENT_IP_HEADER", value: "x-forwarded-for" } ]
        | unique_by(.name)
      )
    }
    + (if $create then {
        name: "app",
        volumeMounts: (if $backup == "litestream" then [ { name: "data", mountPath: "/data" } ] else [] end),
        endpoints: [ { displayName: "web", cdn: { isSslEnabled: false, portMappings: [ { containerPort: 8080 } ] } } ]
      } else {} end)'
}

# The body that creates the app on the first deploy (`render` prints it).
create_json() {
  local region size c
  region=$(get DEPLOY_BUNNY_REGION); [ -n "$region" ] || die "DEPLOY_BUNNY_REGION is missing (list them with: deploy/targets/bunny.sh regions)"
  size=$(get DEPLOY_BUNNY_VOLUME_GB); size=${size:-1}
  c=$(mktemp)
  container_json true >"$c"
  jq -n --arg name "$(app_name)" --arg region "$region" --argjson size "$size" --arg backup "$SHIP_BACKUP" --slurpfile c "$c" '{
    name: $name, runtimeType: "shared",
    autoScaling: { min: 1, max: 1 },
    regionSettings: { allowedRegionIds: [$region], requiredRegionIds: [$region], maxAllowedRegions: 1 },
    # Room for in-flight requests plus the final backup sync.
    terminationGracePeriodSeconds: 45,
    rollingUpdateFailurePolicy: "rollback",
    volumes: (if $backup == "litestream" then [ { name: "data", size: $size } ] else [] end),
    containerTemplates: $c
  }'
  rm -f "$c"
}

case ${1:-} in
  deploy)
    body=$(mktemp); trap 'rm -f "$body"' EXIT
    id=$(app_id)
    if [ -z "$id" ]; then
      echo "Creating Magic Containers app $(app_name) in $(get DEPLOY_BUNNY_REGION)"
      create_json >"$body"
      id=$(call POST /apps "$body" | jq -r .id)
      [ -n "$id" ] && [ "$id" != null ] || die "app creation returned no id"
    else
      app=$(call GET "/apps/$id")
      # Refuse to deploy onto a shape that would split or lose a SQLite database.
      [ "$SHIP_BACKUP" != litestream ] || [ "$(jq -r '.autoScaling.min // 1' <<<"$app")/$(jq -r '.autoScaling.max // 1' <<<"$app")" = 1/1 ] \
        || die "app $(app_name) is scaled beyond one instance; each instance has its own empty volume"
      [ "$SHIP_BACKUP" != litestream ] || [ "$(jq -r '.regionSettings.maxAllowedRegions // 1' <<<"$app")" = 1 ] \
        || die "app $(app_name) may run in more than one region; each region has its own empty volume"
      cid=$(jq -r '[.containerTemplates[] | select(.name == "app") | .id][0] // empty' <<<"$app")
      [ -n "$cid" ] || die "app $(app_name) has no container named 'app'"
      echo "Updating $(app_name) to tag $SHIP_TAG"
      container_json false >"$body"
      call PATCH "/apps/$id/containers/$cid" "$body" >/dev/null
    fi
    ;;

  running-tag)
    # The tag is only "running" once the rollout finished and the pod is ready.
    id=$(app_id); [ -n "$id" ] || exit 0
    app=$(call GET "/apps/$id")
    overview=$(call GET "/apps/$id/overview")
    ready=$(jq -r '[.regions[]?.pods[]? | select(.status == "ready")] | length' <<<"$overview")
    if [ "$(jq -r .status <<<"$app")" = active ] && [ "${ready:-0}" -ge 1 ]; then
      jq -r '[.containerTemplates[] | select(.name == "app") | .imageTag][0] // empty' <<<"$app"
    fi
    ;;

  url)
    # The address bunny assigned, for the first ship before DEPLOY_URL is known.
    id=$(app_id); [ -n "$id" ] || exit 0
    host=$(call GET "/apps/$id" | jq -r '[.containerTemplates[].endpoints[]? | select(.type == "cdn") | .publicHost][0] // empty')
    [ -n "$host" ] && echo "https://${host#https://}"
    ;;

  render)    create_json ;;   # what the first deploy would send; no API call
  status)    id=$(app_id); [ -n "$id" ] || die "no app named $(app_name)"
             call GET "/apps/$id/overview" | jq '{status, desiredInstances, regions: [.regions[]? | {region, status, pods: [.pods[]? | {name, status, message, containers: [.containers[]? | {name, status, image, numberOfRestarts, exitCode, reason}]}]}]}' ;;
  regions)   call GET "/regions?limit=100" | jq -r '.items[]? | "\(.id)\t\(.name)\t\(.group)"' ;;
  registry)  registry_id ;;
  registries) call GET /registries | jq -r '.items[]? | "\(.id)\t\(.displayName)\t\(.hostName // "")\t\(.userName // "")"' ;;
  *) echo "usage: $0 deploy|running-tag|url|status|render|regions|registry|registries" >&2; exit 2 ;;
esac
