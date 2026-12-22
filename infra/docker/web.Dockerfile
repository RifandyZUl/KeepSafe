# syntax=docker/dockerfile:1
#
# KeepSafe web (SvelteKit, adapter-node) image. Build from the repository root:
#   docker build -f infra/docker/web.Dockerfile -t keepsafe-web .

FROM node:26-slim AS builder
WORKDIR /app

COPY apps/web/package.json apps/web/package-lock.json ./
RUN npm ci --no-audit --no-fund

COPY apps/web ./
# adapter-node output is self-contained under ./build.
RUN npm run build

FROM node:26-slim AS runner

ENV NODE_ENV=production \
    HOST=0.0.0.0 \
    PORT=3000

WORKDIR /app
COPY --from=builder --chown=node:node /app/build ./build
COPY --from=builder --chown=node:node /app/package.json ./package.json

# Runtime only needs `node build`. Drop npm/corepack so the image carries no
# package manager (and no vulnerable transitive dependencies bundled by it).
USER root
RUN rm -rf /usr/local/lib/node_modules/npm \
           /usr/local/lib/node_modules/corepack \
           /usr/local/bin/npm /usr/local/bin/npx /usr/local/bin/corepack

USER node
EXPOSE 3000

# adapter-node reads ORIGIN, PUBLIC_BASE_URL, and API_INTERNAL_URL at runtime.
CMD ["node", "build"]
