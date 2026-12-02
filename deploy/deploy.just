# Deployment recipes. In the project's justfile:  import 'deploy/deploy.just'

# Each project has its own age key, ~/.config/sops/age/<name>.txt, and every
# recipe (sops, ship, restore drill) uses it. Set SOPS_AGE_KEY_FILE to override.
export SOPS_AGE_KEY_FILE := env("SOPS_AGE_KEY_FILE", home_directory() / ".config/sops/age" / (name + ".txt"))

# check, test, build, push, deploy and verify; with a tag, redeploy that image (rollback)
ship env="production" tag="":
    deploy/ship.sh {{env}} {{tag}}

# edit the encrypted secrets of an environment in $EDITOR
secrets env="production":
    sops edit deploy/{{env}}.secrets.env

# build the image locally without shipping it
image:
    docker build --build-arg SERVICE={{name}} -t {{name}}:local .

# prove the backup of an environment can be restored (touches nothing live)
restore-drill env="production":
    deploy/restore-drill.sh {{env}}
