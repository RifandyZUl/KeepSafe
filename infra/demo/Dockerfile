# syntax=docker/dockerfile:1
#
# The whole public demo in one container: PostgreSQL, API, worker, web and Caddy.
# One small service fits free hosting and can sleep, because nothing talks over the
# network while it is idle. The sample data is disposable. Guide: docs/demo.md
#
#   docker build -f infra/demo/Dockerfile -t keepsafe-demo .

FROM rust:1.100-slim-bookworm AS backend
WORKDIR /src
COPY backend/Cargo.toml backend/Cargo.lock ./
COPY backend/crates ./crates
COPY backend/apps ./apps
COPY backend/migrations ./migrations
RUN cargo build --release --locked -p keepsafe-api -p keepsafe-worker

FROM node:26-bookworm-slim AS web
WORKDIR /app
COPY frontend/package.json frontend/package-lock.json ./
RUN npm ci --no-audit --no-fund
COPY frontend ./
RUN npm run build

FROM caddy:2-alpine AS caddy

FROM postgres:18-bookworm
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates libatomic1 libstdc++6 \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 --create-home --home-dir /app keepsafe \
    && install -d -o keepsafe -g keepsafe /data/storage /data/mail
COPY --from=caddy /usr/bin/caddy /usr/local/bin/
COPY --from=web /usr/local/bin/node /usr/local/bin/
COPY --from=web /app/build /app/build
COPY --from=web /app/package.json /app/
COPY --from=backend /src/target/release/keepsafe-api /src/target/release/keepsafe-worker /usr/local/bin/
COPY --from=backend /src/migrations /app/migrations
COPY infra/demo/Caddyfile infra/demo/roll.sql infra/demo/seed.mjs infra/demo/start.sh /app/
WORKDIR /app
# Outside the base image's volume, whose content a build throws away.
ENV PGDATA=/data/postgres
RUN PUBLIC_BASE_URL=http://localhost bash start.sh bake
ENTRYPOINT ["bash", "/app/start.sh"]
