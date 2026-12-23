#!/usr/bin/env bash
# Boot compose.prod.yaml against local stand-ins and run the smoke test over
# HTTPS. Removes its own containers and volumes on exit.
set -euo pipefail
cd "$(dirname "$0")/.."

export MSYS_NO_PATHCONV=1 # Git Bash would rewrite container paths such as /data
export COMPOSE_PROJECT_NAME=keepsafe-rehearsal
export PUBLIC_HOST=localhost
export DATABASE_URL=postgres://keepsafe:rehearsal@postgres:5432/keepsafe
export S3_BUCKET=keepsafe-private S3_REGION=us-east-1 S3_ENDPOINT=http://s3:7070 S3_FORCE_PATH_STYLE=true
export S3_ACCESS_KEY_ID=rehearsal S3_SECRET_ACCESS_KEY=rehearsal-secret
export CLAMAV_ADDR=clamav:3310
export RESEND_API_KEY=re_rehearsal MAIL_FROM='KeepSafe <no-reply@example.com>'
compose() { docker compose -f infra/deploy/compose.prod.yaml -f infra/deploy/compose.rehearsal.yaml "$@"; }

cleanup() {
  status=$?
  if [ "$status" -ne 0 ]; then compose logs --tail=60 api worker edge s3 s3-bucket resend || true; fi
  compose down -v
  rm -rf var/rehearsal-mail var/rehearsal-ca.crt
}
trap cleanup EXIT

mkdir -p var/rehearsal-mail
chmod 777 var/rehearsal-mail
compose up -d --build
for _ in $(seq 1 60); do
  curl -kfsS https://localhost/api/v1/health/ready >/dev/null 2>&1 && break
  sleep 2
done
# Wait for the scanner too, otherwise the first uploads are only retried later.
for _ in $(seq 1 60); do
  [ "$(docker inspect -f '{{.State.Health.Status}}' "$COMPOSE_PROJECT_NAME-clamav-1")" = healthy ] && break
  sleep 2
done
compose exec -T edge cat /data/caddy/pki/authorities/local/root.crt > var/rehearsal-ca.crt

NODE_EXTRA_CA_CERTS=var/rehearsal-ca.crt BASE_URL=https://localhost MAIL_DIR=var/rehearsal-mail \
  COOKIE_NAME=__Host-keepsafe_session node scripts/smoke.mjs
