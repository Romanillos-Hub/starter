# Local environments. In the project's justfile:  import 'dev/dev.just'

# development with hot reload: app on :5173, server on :8080, mail on :8025
dev:
    DEV_UID=$(id -u) DEV_GID=$(id -g) docker compose up --build

# stop the development environment (add -v to the command to wipe its data)
dev-down:
    docker compose down

# the production image locally, with Litestream backing up to a local S3: :8081
prod-local:
    docker compose -f compose.prod.yaml up --build

prod-local-down:
    docker compose -f compose.prod.yaml down -v
