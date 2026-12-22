# syntax=docker/dockerfile:1
#
# KeepSafe background worker image. Build from the repository root:
#   docker build -f infra/docker/worker.Dockerfile -t keepsafe-worker .

FROM rust:1.100-slim-bookworm AS builder
WORKDIR /src

COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY apps/api ./apps/api
COPY apps/worker ./apps/worker
COPY migrations ./migrations

RUN cargo build --release --locked -p keepsafe-worker

FROM debian:bookworm-slim AS runner

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 --create-home --home-dir /app keepsafe \
    && mkdir -p /data/storage /data/mail \
    && chown -R keepsafe:keepsafe /data

COPY --from=builder /src/target/release/keepsafe-worker /usr/local/bin/keepsafe-worker
COPY --from=builder /src/migrations /app/migrations

WORKDIR /app
USER 10001
ENV MIGRATIONS_DIR=/app/migrations

ENTRYPOINT ["/usr/local/bin/keepsafe-worker"]
