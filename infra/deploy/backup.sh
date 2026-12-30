#!/bin/sh
# Database backups in a private S3-compatible bucket.
#   daily           back up now, then once a day (what the service runs)
#   once            back up now
#   restore <file>  replace the database with a backup, e.g. keepsafe-07.dump
#
# The file is named after the day of the month, so about a month of backups is
# kept without any cleanup rule. User files are not included: they stay in their
# own bucket.
set -eu

file=/tmp/keepsafe.dump
url="${S3_ENDPOINT%/}/$BACKUP_S3_BUCKET"

s3() {
  curl -fsS --retry 5 --retry-all-errors --aws-sigv4 "aws:amz:$S3_REGION:s3" \
    --user "$BACKUP_S3_ACCESS_KEY_ID:$BACKUP_S3_SECRET_ACCESS_KEY" "$@"
}

once() {
  # After a crash onto an empty server, an empty dump must not replace a good one.
  if ! psql -Atqc 'SELECT 1 FROM users LIMIT 1' 2>/dev/null | grep -q 1; then
    echo "backup skipped: the database has no users yet"
    return 0
  fi
  pg_dump --format=custom --no-owner --file="$file" || return 1
  pg_restore --list "$file" >/dev/null || return 1
  name="keepsafe-$(date -u +%d).dump"
  hash=$(sha256sum "$file" | cut -d' ' -f1)
  s3 -o /dev/null -H "x-amz-content-sha256: $hash" -T "$file" "$url/$name" || return 1
  echo "backup stored: $name ($(wc -c <"$file") bytes)"
  rm -f "$file"
  # The worker warns by mail when the newest of these is older than two days.
  psql -qc "INSERT INTO audit_events (event_type, outcome) VALUES ('backup.stored', 'success')" || true
}

case "${1:-daily}" in
  daily)
    while :; do
      if once; then
        touch /tmp/last-backup
        sleep 86400
      else
        echo "backup FAILED, trying again in 10 minutes" >&2
        sleep 600
      fi
    done
    ;;
  once) once ;;
  restore)
    name=${2:?usage: restore keepsafe-DD.dump}
    s3 -o "$file" "$url/$name"
    # One transaction: if anything fails, the current data stays.
    pg_restore --clean --if-exists --no-owner --single-transaction --exit-on-error \
      --dbname="$PGDATABASE" "$file"
    rm -f "$file"
    echo "restored: $name"
    ;;
  *)
    echo "usage: backup daily | once | restore keepsafe-DD.dump" >&2
    exit 2
    ;;
esac
