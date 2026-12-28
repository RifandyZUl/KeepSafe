#!/usr/bin/env bash
# Runs every part of the demo. If one stops, the container stops and the host restarts it.
set -euo pipefail
trap exit TERM

: "${PUBLIC_BASE_URL:?set PUBLIC_BASE_URL to the public https:// address}"
export PUBLIC_BASE_URL ORIGIN=$PUBLIC_BASE_URL API_INTERNAL_URL=http://127.0.0.1:8081/api/v1
# Not a secret: the login page shows it to every visitor.
export DEMO_PASSWORD=lihat-lihat-keepsafe

# Reachable from inside this container only, hence no password.
POSTGRES_USER=keepsafe POSTGRES_HOST_AUTH_METHOD=trust docker-entrypoint.sh postgres \
  -c listen_addresses=127.0.0.1 -c shared_buffers=32MB -c max_connections=40 &
until pg_isready -qh 127.0.0.1 -U keepsafe; do sleep 0.5; done

backend() {
  env DATABASE_URL=postgres://keepsafe@127.0.0.1:5432/keepsafe MIGRATIONS_DIR=/app/migrations \
    BIND_ADDR=127.0.0.1:8081 COOKIE_SECURE=true TRUST_PROXY_HOPS=1 \
    SCANNER_MODE=builtin STORAGE_LOCAL_PATH=/data/storage MAIL_FILE_DIR=/data/mail \
    MAX_LOGIN_ATTEMPTS_PER_EMAIL=100000 "$@" # everybody shares one account
}
backend RUN_MIGRATIONS=true gosu keepsafe keepsafe-api &
until (exec 3<>/dev/tcp/127.0.0.1/8081) 2>/dev/null; do sleep 0.5; done # migrated and listening
backend RUN_MIGRATIONS=false gosu keepsafe keepsafe-worker &
HOST=127.0.0.1 PORT=3000 gosu keepsafe node build &

# Open the door only once the sample data is there, then rebuild it daily.
gosu keepsafe node seed.mjs
while sleep 1d; do gosu keepsafe node seed.mjs; done &
gosu keepsafe caddy run --config /app/Caddyfile &

wait -n
exit 1
