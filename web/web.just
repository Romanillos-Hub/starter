# Frontend recipes. In the project's justfile:
#
#   import 'web/web.just'
#   check: fmt-check lint layers openapi-check web-check
#   test:  (the backend tests) web-test
#
# `just ship` runs `just check && just test` and nothing else stands between
# a change and production (hub-devops), so the frontend's gates must hang
# from those two recipes.

# install exactly what the lockfile says
web-install:
    pnpm --dir web install --frozen-lockfile

# regenerate API types (from api/openapi/), the theme (from brand/tokens.css) and the brand symbol (from brand/marks/)
web-gen: web-install
    pnpm --dir web gen

# stale generated files, lint, types, structure rules, translations
web-check: web-install
    pnpm --dir web check

# unit tests, then the browser tests against the real server with the built frontend
web-test: web-install
    pnpm --dir web test
    pnpm --dir web build
    web/scripts/with-e2e-db.sh {{name}} pnpm --dir web e2e

# screenshots of the main screens in light and dark, desktop and phone, to look at (not compared)
web-screens dir="web/test-results/screens": web-install
    pnpm --dir web build
    SCREENS_DIR="$(realpath -m {{dir}})" web/scripts/with-e2e-db.sh {{name}} pnpm --dir web e2e screens

# Vite on :5173, forwarding /api and /oauth to the server on :8080 (run `just dev` beside it)
web-dev: web-install
    pnpm --dir web dev
