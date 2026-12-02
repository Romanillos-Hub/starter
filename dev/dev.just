# Local environments. In the project's justfile:  import 'dev/dev.just'

# development with hot reload (the addresses are at the top of compose.yaml)
dev:
    DEV_UID=$(id -u) DEV_GID=$(id -g) docker compose up --build

# stop the development environment (add -v to the command to wipe its data)
dev-down:
    docker compose down

# the production image locally (addresses at the top of compose.prod.yaml)
prod-local:
    docker compose -f compose.prod.yaml up --build

prod-local-down:
    docker compose -f compose.prod.yaml down -v

# kind:site:begin
# Chrome and Firefox resolve *.localhost by themselves; Safari and older tools
# need these lines in /etc/hosts.
# the lines /etc/hosts needs for the dev hosts (only Safari and older tools do)
hosts:
    @printf '127.0.0.1 starter.localhost www.starter.localhost app.starter.localhost\n'
# kind:site:end
