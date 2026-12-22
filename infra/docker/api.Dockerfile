# syntax=docker/dockerfile:1
#
# KeepSafe API image. Build from the repository root:
#   docker build -f infra/docker/api.Dockerfile -t keepsafe-api .

FROM rust:1.100-slim-bookworm AS builder
WORKDIR /src

# Cache dependency compilation: copy manifests and sources, then build.
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY apps/api ./apps/api
COPY apps/worker ./apps/worker
COPY migrations ./migrations

RUN cargo build --release --locked -p keepsafe-api

FROM debian:bookworm-slim AS runner

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 --create-home --home-dir /app keepsafe \
    && mkdir -p /data/storage /data/mail \
    && chown -R keepsafe:keepsafe /data

COPY --from=builder /src/target/release/keepsafe-api /usr/local/bin/keepsafe-api
COPY --from=builder /src/migrations /app/migrations

WORKDIR /app
USER 10001
ENV BIND_ADDR=0.0.0.0:8080 \
    MIGRATIONS_DIR=/app/migrations
EXPOSE 8080

HEALTHCHECK --interval=15s --timeout=3s --start-period=15s --retries=3 \
    CMD curl -fsS http://127.0.0.1:8080/api/v1/health/live >/dev/null || exit 1

ENTRYPOINT ["/usr/local/bin/keepsafe-api"]
