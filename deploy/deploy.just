# Deployment recipes. In the project's justfile:  import 'deploy/deploy.just'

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
