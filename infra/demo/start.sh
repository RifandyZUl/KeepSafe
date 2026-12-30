#!/usr/bin/env bash
# Runs every part of the demo. If one stops, the container stops and the host restarts it.
# `start.sh bake` runs while the image is built: it fills the database and stops. The host
# runs several copies of the image and sends one visitor to any of them, so all copies
# must hold the same rows, ids and session.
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
sql() { psql -qh 127.0.0.1 -U keepsafe -v ON_ERROR_STOP=1 -1 "$@"; }

backend() {
  env DATABASE_URL=postgres://keepsafe@127.0.0.1:5432/keepsafe MIGRATIONS_DIR=/app/migrations \
    BIND_ADDR=127.0.0.1:8081 COOKIE_SECURE=true TRUST_PROXY_HOPS=1 \
    SCANNER_MODE=builtin STORAGE_LOCAL_PATH=/data/storage MAIL_FILE_DIR=/data/mail \
    SESSION_IDLE_MINUTES=240 MAX_LOGIN_ATTEMPTS_PER_EMAIL=100000 "$@" # everybody shares one account
}

# Only the seed signs up.
[[ ${1-} == bake ]] && export ALLOW_REGISTRATION=true || sql -f roll.sql
backend RUN_MIGRATIONS=true gosu keepsafe keepsafe-api &
until (exec 3<>/dev/tcp/127.0.0.1/8081) 2>/dev/null; do sleep 0.5; done # migrated and listening
backend RUN_MIGRATIONS=false gosu keepsafe keepsafe-worker &

if [[ ${1-} == bake ]]; then
  gosu keepsafe node seed.mjs
  # The Caddyfile swaps every visitor's session for this one.
  sql -c "CREATE TABLE demo AS SELECT (now() AT TIME ZONE 'Asia/Jakarta')::date AS day" \
    -c "INSERT INTO sessions (user_id, token_hash, expires_at) SELECT id, sha256('demo'), now() FROM users"
  gosu postgres pg_ctl stop -m fast # does not wait for the API and worker to let go
  exit
fi

HOST=127.0.0.1 PORT=3000 gosu keepsafe node build &
while sleep 1h; do sql -f roll.sql; done &
gosu keepsafe caddy run --config /app/Caddyfile &

wait -n
exit 1
