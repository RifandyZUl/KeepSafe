#!/usr/bin/env node
// Local restore drill against the Docker Compose stack.
//
// 1. Takes a compressed pg_dump of the application database.
// 2. Restores it into a scratch database and compares row counts per table.
// 3. Copies the storage volume into a scratch volume and compares SHA-256
//    manifests of every object.
// 4. Removes the scratch database/volume and writes a JSON report.
//
// This proves the restore steps work locally. It does NOT replace provider
// backups, PITR, off-site copies, or a staging rehearsal against managed
// services. Usage: node scripts/restore-drill.mjs
// Optional env: PG_CONTAINER, PG_USER, PG_DB, RESTORE_DB, STORAGE_VOLUME,
// RESTORE_VOLUME, BACKUP_DIR, HELPER_IMAGE.

import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, writeFileSync, statSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { randomBytes } from 'node:crypto';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const env = process.env;

const pgContainer = env.PG_CONTAINER ?? 'keepsafe-postgres-1';
const pgUser = env.PG_USER ?? 'keepsafe';
const pgDb = env.PG_DB ?? 'keepsafe';
const restoreDb = env.RESTORE_DB ?? `keepsafe_restore_drill_${randomBytes(3).toString('hex')}`;
const storageVolume = env.STORAGE_VOLUME ?? 'keepsafe_storage-data';
const restoreVolume = env.RESTORE_VOLUME ?? `keepsafe_storage_restore_${randomBytes(3).toString('hex')}`;
// The dump holds personal data: mkdtemp gives a private folder nobody can prepare in advance.
const backupDir = resolve(env.BACKUP_DIR ?? mkdtempSync(join(tmpdir(), 'keepsafe-restore-drill-')));
const helperImage = env.HELPER_IMAGE ?? 'caddy:2-alpine';

const startedAt = new Date();
const t0 = Date.now();

function run(command, args, options = {}) {
  return execFileSync(command, args, {
    encoding: 'utf8',
    stdio: ['ignore', 'pipe', 'pipe'],
    maxBuffer: 64 * 1024 * 1024,
    ...options,
  }).trim();
}

function psql(database, sql) {
  return run('docker', [
    'exec', pgContainer,
    'psql', '-U', pgUser, '-d', database, '-v', 'ON_ERROR_STOP=1', '-At', '-c', sql,
  ]);
}

function storageManifest(volume) {
  const script =
    'cd /data 2>/dev/null || exit 0; ' +
    'find . -type f | LC_ALL=C sort | while IFS= read -r f; do sha256sum "$f"; done';
  const output = run('docker', [
    'run', '--rm', '-v', `${volume}:/data:ro`, helperImage, 'sh', '-c', script,
  ]);
  const entries = new Map();
  for (const line of output.split(/\r?\n/)) {
    if (!line.trim()) continue;
    const [hash, ...rest] = line.trim().split(/\s+/);
    entries.set(rest.join(' '), hash);
  }
  return entries;
}

function compareMaps(left, right) {
  const differences = [];
  for (const [key, value] of left) {
    if (!right.has(key)) differences.push(`missing in restore: ${key}`);
    else if (right.get(key) !== value) differences.push(`hash differs: ${key}`);
  }
  for (const key of right.keys()) {
    if (!left.has(key)) differences.push(`unexpected in restore: ${key}`);
  }
  return differences;
}

const report = {
  started_at: startedAt.toISOString(),
  source: { container: pgContainer, database: pgDb, storage_volume: storageVolume },
  backup_dir: backupDir,
  database: {},
  storage: {},
  ok: false,
};

let scratchDbCreated = false;
let scratchVolumeCreated = false;
let failure = null;

try {
  mkdirSync(backupDir, { recursive: true });
  const dumpFile = join(backupDir, 'keepsafe.dump');

  // 1. Backup (inside the container, then copied to the host).
  run('docker', [
    'exec', pgContainer, 'sh', '-c',
    `pg_dump -U ${pgUser} -Fc -d ${pgDb} -f /tmp/keepsafe-drill.dump`,
  ]);
  run('docker', ['cp', `${pgContainer}:/tmp/keepsafe-drill.dump`, dumpFile]);
  run('docker', ['exec', pgContainer, 'rm', '-f', '/tmp/keepsafe-drill.dump']);
  const dumpBytes = statSync(dumpFile).size;
  if (dumpBytes === 0) throw new Error('dump file is empty');

  // 2. Restore into a scratch database.
  psql('postgres', `DROP DATABASE IF EXISTS "${restoreDb}"`);
  psql('postgres', `CREATE DATABASE "${restoreDb}"`);
  scratchDbCreated = true;
  run('docker', ['cp', dumpFile, `${pgContainer}:/tmp/keepsafe-restore.dump`]);
  run('docker', [
    'exec', pgContainer, 'pg_restore', '-U', pgUser, '-d', restoreDb,
    '--no-owner', '--exit-on-error', '/tmp/keepsafe-restore.dump',
  ]);
  run('docker', ['exec', pgContainer, 'rm', '-f', '/tmp/keepsafe-restore.dump']);
  psql('postgres', `ALTER DATABASE "${restoreDb}" OWNER TO ${pgUser}`);

  // 3. Compare row counts for every table in the public schema.
  const tables = psql(pgDb, "SELECT table_name FROM information_schema.tables WHERE table_schema='public' ORDER BY table_name")
    .split(/\r?\n/)
    .filter(Boolean);
  const mismatches = [];
  let totalRows = 0;
  for (const table of tables) {
    const sourceCount = Number(psql(pgDb, `SELECT count(*) FROM "${table}"`));
    const restoredCount = Number(psql(restoreDb, `SELECT count(*) FROM "${table}"`));
    totalRows += sourceCount;
    if (sourceCount !== restoredCount) {
      mismatches.push(`${table}: source=${sourceCount} restored=${restoredCount}`);
    }
  }
  report.database = {
    dump_bytes: dumpBytes,
    tables: tables.length,
    total_rows: totalRows,
    mismatched_tables: mismatches,
  };

  // 4. Copy the storage volume into a scratch volume and compare manifests.
  const sourceManifest = storageManifest(storageVolume);
  run('docker', ['volume', 'create', restoreVolume]);
  scratchVolumeCreated = true;
  run('docker', [
    'run', '--rm',
    '-v', `${storageVolume}:/from:ro`,
    '-v', `${restoreVolume}:/to`,
    helperImage, 'sh', '-c', 'if [ -d /from ]; then cp -a /from/. /to/; fi',
  ]);
  const restoredManifest = storageManifest(restoreVolume);
  const storageDifferences = compareMaps(sourceManifest, restoredManifest);
  report.storage = {
    objects: sourceManifest.size,
    restored_objects: restoredManifest.size,
    differences: storageDifferences,
  };

  const ok = mismatches.length === 0 && storageDifferences.length === 0;
  report.ok = ok;
  if (!ok) {
    failure = new Error(
      `drill mismatch: ${mismatches.length} table(s), ${storageDifferences.length} storage difference(s)`,
    );
  }
} catch (error) {
  failure = error;
  report.error = error.message;
} finally {
  if (scratchVolumeCreated) {
    try { run('docker', ['volume', 'rm', '-f', restoreVolume]); } catch { /* best effort */ }
  }
  if (scratchDbCreated) {
    try { psql('postgres', `DROP DATABASE IF EXISTS "${restoreDb}"`); } catch { /* best effort */ }
  }
}

report.duration_ms = Date.now() - t0;
report.finished_at = new Date().toISOString();
writeFileSync(join(backupDir, 'restore-drill-report.json'), `${JSON.stringify(report, null, 2)}\n`);

console.log(JSON.stringify(report, null, 2));
if (failure) {
  console.error(`RESTORE DRILL FAILED: ${failure.message}`);
  process.exit(1);
}
console.log(
  `RESTORE DRILL OK: ${report.database.tables} tables / ${report.database.total_rows} rows and ` +
    `${report.storage.objects} storage objects restored identically in ${report.duration_ms} ms`,
);
