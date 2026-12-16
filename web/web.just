# Frontend recipes. In the project's justfile:
#
#   import 'web/web.just'
#   check: fmt-check lint openapi-check web-check
#   test:  (the backend tests) web-test
#
# `just ship` runs `just check && just test` and nothing else stands between
# a change and production (hub-devops), so the frontend's gates must hang
# from those two recipes.

# Every recipe enters web/ before calling pnpm (never `pnpm --dir web`): corepack
# picks the version from the package.json of the folder it starts in, and the
# repository root has none, so it would run its global default and be refused.

# install exactly what the lockfile says
web-install:
    cd web && pnpm install --frozen-lockfile

# regenerate API types (from api/openapi/), the theme (from brand/tokens.css) and the brand symbol (from brand/marks/)
web-gen: web-install
    cd web && pnpm gen

# stale generated files, lint, types, structure rules, translations
web-check: web-install
    cd web && pnpm check

# unit tests, then the browser tests against the real server with the built frontend
web-test: web-install
    cd web && pnpm test
    cd web && pnpm build
    cd web && scripts/with-e2e-db.sh {{name}} pnpm e2e

# screenshots of the main screens in light and dark, desktop and phone, to look at (not compared)
web-screens dir="web/test-results/screens": web-install
    cd web && pnpm build
    export SCREENS_DIR="$(realpath -m {{dir}})" && cd web && scripts/with-e2e-db.sh {{name}} pnpm e2e screens

# Vite on :5173, forwarding /api and /oauth to the server on :8080 (run `just dev` beside it)
web-dev: web-install
    cd web && pnpm dev
