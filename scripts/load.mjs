#!/usr/bin/env node
// Load measurement for the PostgreSQL rate limiter against a running Compose
// stack: latency/throughput of rejected logins (every request upserts the same
// bucket row, the limiter's worst case) and their effect on normal reads and on
// the database pool. Closed-loop clients on the same machine as the stack, so
// the numbers compare phases; they are not a capacity figure for production.
//
//   COMPOSE_PROJECT_NAME=keepsafe-drill BASE_URL=http://localhost:8090 node scripts/load.mjs
// Env: SECONDS_PER_PHASE (10), READERS (10), ATTACKERS (50)
import { randomUUID } from 'node:crypto';
import { call, newSession, psql, sleep } from './stack.mjs';

const seconds = Number(process.env.SECONDS_PER_PHASE ?? 10);
const readers = Number(process.env.READERS ?? 10);
const attackers = Number(process.env.ATTACKERS ?? 50);

const cookie = await newSession('load');
const read = () => call('GET', '/items', { cookie });
const attack = () =>
  call('POST', '/auth/login', { json: { email: 'flood@example.test', password: randomUUID() } });

async function drive(request, clients, end) {
  const times = [];
  const statuses = {};
  await Promise.all(
    Array.from({ length: clients }, async () => {
      while (performance.now() < end) {
        const start = performance.now();
        const status = await request().then(async (r) => (await r.arrayBuffer(), r.status), () => 'error');
        times.push(performance.now() - start);
        statuses[status] = (statuses[status] ?? 0) + 1;
      }
    }),
  );
  times.sort((a, b) => a - b);
  const at = (q) => Math.round(times[Math.floor(times.length * q)]);
  return { rps: Math.round(times.length / seconds), p50: at(0.5), p95: at(0.95), p99: at(0.99), statuses: JSON.stringify(statuses) };
}

async function phase(name, jobs) {
  const end = performance.now() + seconds * 1000;
  let active = 0;
  const sampler = (async () => {
    while (performance.now() < end) {
      active = Math.max(active, Number(psql("SELECT count(*) FROM pg_stat_activity WHERE state = 'active' AND pid <> pg_backend_pid() AND datname = 'keepsafe'")));
      await sleep(1000);
    }
  })();
  const rows = await Promise.all(jobs.map(([label, request, clients]) => drive(request, clients, end).then((r) => ({ fase: name, beban: `${label} x${clients}`, ...r }))));
  await sampler;
  return rows.map((row) => ({ ...row, 'koneksi DB aktif (maks)': active }));
}

// Exhaust the per-IP window first so the flood phases measure rejections only.
for (let i = 0; i < 2000; i += 1) if ((await attack()).status === 429) break;

const rows = [
  ...(await phase('baca saja', [['GET /items', read, readers]])),
  ...(await phase('banjir login', [['POST /auth/login', attack, attackers]])),
  ...(await phase('keduanya', [['GET /items', read, readers], ['POST /auth/login', attack, attackers]])),
];
console.table(rows);
// Anything but 200 for readers and 429 for the flood invalidates the run.
const unexpected = rows.filter((r) => !/^\{"(200|429)":\d+\}$/.test(r.statuses));
if (unexpected.length > 0) {
  console.error('Ada status di luar dugaan; hasil tidak sah.');
  process.exitCode = 1;
}
