# syntax=docker/dockerfile:1
#
# KeepSafe backend images. One build stage compiles both binaries:
#   docker build --target api    -t keepsafe-api    backend
#   docker build --target worker -t keepsafe-worker backend

FROM rust:1.101-slim-bookworm@sha256:caa025454039d15b7ee1b7b546feda744fd691614fb9a9299c92b33459e0d7de AS builder
WORKDIR /src

COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY apps ./apps
COPY migrations ./migrations

# The cache mount keeps downloaded crates when a build is interrupted or re-run.
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    cargo build --release --locked -p keepsafe-api -p keepsafe-worker

FROM debian:bookworm-slim@sha256:8fc23199a66929a35c183c2592c022cd5a99f07fd512fc0e1b9cee4b7329fe2c AS base

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 --create-home --home-dir /app keepsafe \
    && mkdir -p /data/storage /data/mail \
    && chown -R keepsafe:keepsafe /data

COPY --from=builder /src/migrations /app/migrations

WORKDIR /app
ENV MIGRATIONS_DIR=/app/migrations
# A fixed threshold makes glibc return each 19 MiB password-hash buffer to the system;
# by default it keeps one per thread, close to 1 GB after a burst of sign-ins.
ENV MALLOC_MMAP_THRESHOLD_=1048576

FROM base AS worker

COPY --from=builder /src/target/release/keepsafe-worker /usr/local/bin/keepsafe-worker

USER 10001
ENTRYPOINT ["/usr/local/bin/keepsafe-worker"]

FROM base AS api

# curl serves the health check only.
RUN apt-get update \
    && apt-get install -y --no-install-recommends curl \
    && rm -rf /var/lib/apt/lists/*

COPY --from=builder /src/target/release/keepsafe-api /usr/local/bin/keepsafe-api

USER 10001
ENV BIND_ADDR=0.0.0.0:8080
EXPOSE 8080

HEALTHCHECK --interval=15s --timeout=3s --start-period=15s --retries=3 \
    CMD curl -fsS http://127.0.0.1:8080/api/v1/health/live >/dev/null || exit 1

ENTRYPOINT ["/usr/local/bin/keepsafe-api"]
