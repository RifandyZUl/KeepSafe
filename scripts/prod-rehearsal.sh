#!/usr/bin/env bash
# Boot compose.prod.yaml against local stand-ins, run the smoke test over HTTPS,
# then restore a backup. Removes its own containers and volumes on exit.
set -euo pipefail
cd "$(dirname "$0")/.."

export MSYS_NO_PATHCONV=1 # Git Bash would rewrite container paths such as /data
export COMPOSE_PROJECT_NAME=keepsafe-rehearsal
export PUBLIC_HOST=localhost
export POSTGRES_PASSWORD=rehearsal
export S3_BUCKET=keepsafe-private S3_REGION=us-east-1 S3_ENDPOINT=http://s3:7070 S3_FORCE_PATH_STYLE=true
export S3_ACCESS_KEY_ID=rehearsal S3_SECRET_ACCESS_KEY=rehearsal-secret
export BACKUP_S3_BUCKET=keepsafe-backup BACKUP_S3_ACCESS_KEY_ID=rehearsal BACKUP_S3_SECRET_ACCESS_KEY=rehearsal-secret
export CONTACT_EMAIL=halo@example.com ALLOW_REGISTRATION=true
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

curl -kfsS https://localhost/legal/privacy | grep -q "$CONTACT_EMAIL" || { echo 'CONTACT_EMAIL is not shown'; exit 1; }

# The app must not own the database server, and the operator commands must work.
[ "$(compose exec -T postgres psql -U keepsafe -Atc 'SELECT rolsuper FROM pg_roles WHERE rolname = current_user')" = f ]
compose exec -T api keepsafe-api invite undangan@example.com | grep -q 'https://localhost/reset-password?token='
compose exec -T api keepsafe-api reset-2fa undangan@example.com

# Backup, lose everything, restore. An empty database must never be uploaded.
rows() { compose exec -T postgres psql -U keepsafe -Atc 'SELECT (SELECT count(*) FROM users), (SELECT count(*) FROM file_objects)'; }
compose stop api worker backup
before=$(rows)
compose run --rm -T backup once
compose exec -T postgres psql -U keepsafe -qc 'TRUNCATE users CASCADE'
compose run --rm -T backup once | grep 'no users yet'
compose run --rm -T backup restore "keepsafe-$(date -u +%d).dump"
after=$(rows)
[ "$before" = "$after" ] || { echo "restore differs: $before -> $after"; exit 1; }
compose up -d --no-deps api worker
for _ in $(seq 1 30); do
  curl -kfsS https://localhost/api/v1/health/ready >/dev/null 2>&1 && break
  sleep 1
done
curl -kfsS https://localhost/api/v1/health/ready >/dev/null
echo "backup and restore ok ($after)"
