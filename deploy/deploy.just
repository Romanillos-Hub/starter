# Deployment recipes. In the project's justfile:  import 'deploy/deploy.just'

# Each project has its own age key, ~/.config/sops/age/<name>.txt, and every
# recipe (sops, ship, restore drill) uses it. Set SOPS_AGE_KEY_FILE to override.
export SOPS_AGE_KEY_FILE := env("SOPS_AGE_KEY_FILE", home_directory() / ".config/sops/age" / (name + ".txt"))

# check, test, build, push, deploy and verify; with a tag, redeploy that image (rollback)
ship env="production" tag="":
    deploy/ship.sh {{env}} {{tag}}

# go back to the version shipped before (or <tag>), keeping all data; refuses across a migration it cannot run on
rollback env="production" tag="":
    deploy/rollback.sh {{env}} {{tag}}

# what `just rollback` would do (changes nothing)
rollback-plan env="production" tag="":
    deploy/rollback.sh {{env}} {{tag}} --plan

# edit the encrypted secrets of an environment in $EDITOR
secrets env="production":
    sops edit deploy/{{env}}.secrets.env

# build the image locally without shipping it
image:
    docker build --build-arg SERVICE={{name}} -f docker/Dockerfile -t {{name}}:local .

# prove the backup of an environment can be restored (touches nothing live)
restore-drill env="production":
    deploy/restore-drill.sh {{env}}

# what differs between deploy/bunny.toml and the bunny.net account (changes nothing)
infra-plan env="production":
    python3 -I -B script/bunny-apply.py --plan --env {{env}}

# create what deploy/bunny.toml declares and the account lacks (never deletes), and fill in the empty secrets and address it can get; `just infra-apply production --fix-drift` also changes the settings that differ
infra-apply env="production" *args:
    python3 -I -B script/bunny-apply.py --apply --env {{env}} {{args}}

# offline tests of the infra and rollback tooling
infra-test:
    python3 -I -B script/test_bunny_apply.py
    python3 -I -B script/test_migrations.py
