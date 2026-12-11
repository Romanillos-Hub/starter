# Development image for the frontend: Node + pnpm at the version
# web/package.json pins. The source is bind-mounted at /src; node_modules and
# the pnpm store are named volumes owned by the host user.
ARG NODE_VERSION=22
FROM node:${NODE_VERSION}-bookworm-slim
ARG PNPM_VERSION=10.33.4
ARG UID=1000
ARG GID=1000
RUN npm install -g "pnpm@${PNPM_VERSION}" \
 && mkdir -p /src/web/node_modules /pnpm-store \
 && chown -R "$UID:$GID" /src /pnpm-store
# pnpm reads its store location from npm_config_store_dir (PNPM_STORE_DIR
# is ignored, and the store then lands in the bind-mounted repository).
ENV npm_config_store_dir=/pnpm-store CI=true
USER ${UID}:${GID}
WORKDIR /src/web
