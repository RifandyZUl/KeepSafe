// Helpers shared by fault-drill.mjs and load.mjs. Both target a running Docker
// Compose stack of `compose.yaml`; COMPOSE_PROJECT_NAME and BASE_URL select it.
import { execFileSync } from 'node:child_process';
import { randomUUID } from 'node:crypto';

export const BASE = process.env.BASE_URL ?? 'http://localhost:8088';
const PROJECT = process.env.COMPOSE_PROJECT_NAME ?? 'keepsafe';
const PASSWORD = randomUUID();
const PDF = Buffer.from(
  '%PDF-1.7\n1 0 obj\n<< /Type /Catalog >>\nendobj\n% padding padding padding\n' +
    'trailer\n<< /Root 1 0 R >>\nstartxref\n0\n%%EOF\n',
);

export const container = (service) => `${PROJECT}-${service}-1`;
export const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

export function docker(...args) {
  return execFileSync('docker', args, { encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] }).trim();
}

export function psql(sql) {
  return docker('exec', container('postgres'), 'psql', '-U', 'keepsafe', '-d', 'keepsafe', '-At', '-c', sql);
}

export function call(method, path, { cookie, json, raw, headers = {} } = {}) {
  return fetch(`${BASE}/api/v1${path}`, {
    method,
    headers: {
      origin: BASE,
      ...(cookie && { cookie }),
      ...(json && { 'content-type': 'application/json' }),
      ...headers,
    },
    body: json ? JSON.stringify(json) : raw,
    signal: AbortSignal.timeout(20_000),
  });
}

/** Poll until `probe` returns something truthy; returns it, or null on timeout. */
export async function until(probe, timeoutMs) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    const value = await probe();
    if (value) return value;
    await sleep(500);
  }
  return null;
}

/** Register, verify, and sign in a fresh account; returns its session cookie. */
export async function newSession(label) {
  const email = `${label}-${Date.now()}@example.test`;
  const registered = await call('POST', '/auth/register', { json: { email, password: PASSWORD } });
  if (registered.status !== 202) throw new Error(`register: HTTP ${registered.status}`);
  // The API sends the mail after it has answered.
  const token = await until(
    () =>
      docker('exec', container('api'), 'sh', '-c', 'grep -lF -- "$1" /data/mail/*.eml | xargs -r cat', 'sh', email)
        .match(/token=(\w+)/)?.[1],
    10_000,
  );
  if (!token) throw new Error('verification mail did not arrive');
  await call('POST', '/auth/verify-email', { json: { token, password: PASSWORD } });
  const login = await call('POST', '/auth/login', { json: { email, password: PASSWORD } });
  if (login.status !== 200) throw new Error(`login: HTTP ${login.status}`);
  return login.headers.getSetCookie()[0].split(';')[0];
}

export async function reserveDocument(cookie, title) {
  const response = await call('POST', '/documents', {
    cookie,
    headers: { 'idempotency-key': crypto.randomUUID() },
    json: { title, category: 'receipt' },
  });
  return (await response.json()).id;
}

export function uploadPdf(cookie, id) {
  return call('PUT', `/documents/${id}/content`, {
    cookie,
    headers: { 'x-file-name': 'uji.pdf', 'content-type': 'application/pdf' },
    raw: PDF,
  });
}

export async function documentStatus(cookie, id) {
  return (await (await call('GET', `/documents/${id}/status`, { cookie })).json()).status;
}
