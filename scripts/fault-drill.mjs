#!/usr/bin/env node
// Fault injection against a running local Compose stack: PostgreSQL down,
// storage unwritable, and the worker killed. Checks that the API fails closed
// and that everything recovers without manual repair.
//
// It interrupts the stack it targets. Use a separate project, for example:
//   COMPOSE_PROJECT_NAME=keepsafe-drill KEEPSAFE_PORT=8090 \
//     PUBLIC_BASE_URL=http://localhost:8090 docker compose up -d --build
//   COMPOSE_PROJECT_NAME=keepsafe-drill BASE_URL=http://localhost:8090 \
//     node scripts/fault-drill.mjs
import { randomUUID } from 'node:crypto';
import {
  call, container, docker, documentStatus, newSession, psql, reserveDocument, until, uploadPdf,
} from './stack.mjs';

function check(name, ok, extra = '') {
  console.log(`${ok ? 'PASS' : 'FAIL'}  ${name}${extra !== '' ? `  [${extra}]` : ''}`);
  if (!ok) process.exitCode = 1;
}
const statusOf = async (path) => (await call('GET', path).catch(() => ({ status: 0 }))).status;
const ready = () => until(async () => (await statusOf('/health/ready')) === 200, 60_000);
const available = (cookie, id, ms) =>
  until(async () => (await documentStatus(cookie, id)) === 'available', ms);

const cookie = await newSession('fault');
const item = await call('POST', '/items', { cookie, json: { name: 'Sebelum gangguan' } });
const itemId = (await item.json()).id;

console.log('\n# PostgreSQL mati');
docker('stop', container('postgres'));
try {
  check('liveness tetap 200', (await statusOf('/health/live')) === 200);
  const notReady = await statusOf('/health/ready');
  check('readiness 503', notReady === 503, notReady);
  const denied = await call('GET', '/items', { cookie });
  const body = await denied.text();
  check('data tidak dilayani', denied.status >= 400, denied.status);
  check('galat tidak membocorkan detail SQL', !/sqlx|postgres|SELECT/i.test(body));
  const login = await call('POST', '/auth/login', { json: { email: 'x@example.test', password: randomUUID() } });
  check('login gagal tertutup (429/5xx)', login.status === 429 || login.status >= 500, login.status);
} finally {
  docker('start', container('postgres'));
}
check('API pulih tanpa restart', await ready());
const kept = await call('GET', `/items/${itemId}`, { cookie });
check('sesi dan data utuh', kept.status === 200, kept.status);

console.log('\n# Storage tidak dapat diakses');
const storageDoc = await reserveDocument(cookie, 'Storage mati');
const mode = docker('exec', container('api'), 'stat', '-c', '%a', '/data/storage');
docker('exec', '-u', '0', container('api'), 'chmod', '000', '/data/storage');
try {
  const notReady = await statusOf('/health/ready');
  check('readiness 503', notReady === 503, notReady);
  const refused = await uploadPdf(cookie, storageDoc);
  check('unggahan ditolak 5xx', refused.status >= 500, refused.status);
} finally {
  docker('exec', '-u', '0', container('api'), 'chmod', mode, '/data/storage');
}
check('API pulih', await ready());
const retried = await uploadPdf(cookie, storageDoc);
check('unggah ulang dokumen yang sama diterima', retried.status === 202, retried.status);
check('worker (setelah DB putus) memproses sampai available', await available(cookie, storageDoc, 30_000));

console.log('\n# Worker mati');
docker('kill', container('worker'));
const workerDoc = await reserveDocument(cookie, 'Worker mati');
try {
  await uploadPdf(cookie, workerDoc);
  // State left by a worker that died right after claiming the job.
  psql(
    "UPDATE outbox_events SET attempts = 1, locked_until = now() + interval '8 seconds' " +
      "WHERE processed_at IS NULL AND event_type = 'scan.requested'",
  );
  const early = await call('GET', `/documents/${workerDoc}/content`, { cookie });
  check('berkas belum dipindai tidak dapat diunduh', early.status === 409, early.status);
} finally {
  docker('start', container('worker'));
}
check('pekerjaan yatim diambil ulang sampai available', await available(cookie, workerDoc, 40_000));
docker('stop', container('worker'));
const exit = docker('inspect', '-f', '{{.State.ExitCode}}', container('worker'));
docker('start', container('worker'));
check('worker berhenti tertib saat SIGTERM', exit === '0', `exit ${exit}`);
const pending = psql('SELECT count(*) FROM outbox_events WHERE dead_at IS NOT NULL');
check('tidak ada pekerjaan dead-letter', pending === '0', pending);
