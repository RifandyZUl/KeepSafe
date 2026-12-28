// Fills the public demo with sample data. start.sh runs it at every start and daily, so
// "expires in 7 days" stays true. It deletes everything the demo account owns first, and
// talks to the API directly, behind the read-only rule of the Caddyfile.
import { randomUUID } from 'node:crypto';
import { readdirSync, readFileSync } from 'node:fs';
import { setTimeout as sleep } from 'node:timers/promises';

const { API_INTERNAL_URL: API, PUBLIC_BASE_URL: ORIGIN, DEMO_PASSWORD } = process.env;
const MAIL = '/data/mail';
const login = { email: 'demo@example.com', password: DEMO_PASSWORD };
const DAY = 86_400_000;

// name, description, bought (days from today), price, shop, warranty end (days), provider
const ITEMS = [
  ['Laptop kerja 14 inci', 'Dipakai untuk kerja harian.', -351, '12499000', 'Toko Elektronik Contoh', 14, 'Garansi resmi distributor'],
  ['Kulkas dua pintu', 'Dapur, kapasitas 300 liter.', -335, '5250000', 'Rumah Elektronik Demo', 30, 'Garansi servis toko'],
  ['Mesin cuci 8 kg', 'Bukaan depan.', -200, '3890000', 'Rumah Elektronik Demo', 530, 'Garansi motor'],
  ['Kamera mirrorless', 'Termasuk lensa kit.', -358, '9750000', 'Studio Contoh', 7, 'Garansi resmi'],
  ['Kipas angin berdiri', 'Kamar tamu.', -500, '425000', 'Toko Elektronik Contoh', -135, 'Garansi toko'],
  ['Sepeda lipat', 'Rangka aluminium.', -60, '2800000', 'Toko Sepeda Demo', 305, 'Garansi rangka'],
];

let cookie = '';
async function call(method, path, { json, raw, headers = {} } = {}) {
  const response = await fetch(`${API}${path}`, {
    method,
    headers: { origin: ORIGIN, cookie, ...(json && { 'content-type': 'application/json' }), ...headers },
    body: json ? JSON.stringify(json) : raw,
  });
  if (!response.ok) {
    throw Object.assign(new Error(`${method} ${path}: HTTP ${response.status}`), { status: response.status });
  }
  return response;
}
const post = async (path, json, headers) => (await call('POST', path, { json, headers })).json();

async function until(what, check) {
  for (let i = 0; i < 60; i++) {
    const value = await check();
    if (value) return value;
    await sleep(1000);
  }
  throw new Error(`timed out: ${what}`);
}

function samplePdf(title) {
  const text = `BT /F1 18 Tf 60 760 Td (${title}) Tj 0 -30 Td /F1 12 Tf (Dokumen contoh untuk demo KeepSafe.) Tj ET`;
  const objects = [
    '<< /Type /Catalog /Pages 2 0 R >>',
    '<< /Type /Pages /Kids [3 0 R] /Count 1 >>',
    '<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>',
    `<< /Length ${text.length} >>\nstream\n${text}\nendstream`,
    '<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>',
  ];
  let pdf = '%PDF-1.4\n';
  const offsets = objects.map((body, i) => {
    const at = pdf.length;
    pdf += `${i + 1} 0 obj\n${body}\nendobj\n`;
    return `${String(at).padStart(10, '0')} 00000 n \n`;
  });
  const xref = pdf.length;
  pdf += `xref\n0 6\n0000000000 65535 f \n${offsets.join('')}trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n${xref}\n%%EOF\n`;
  return Buffer.from(pdf);
}

async function signIn() {
  const response = await call('POST', '/auth/login', { json: login });
  cookie = response.headers.getSetCookie()[0].split(';')[0];
}

async function createAccount() {
  await call('POST', '/auth/register', { json: login });
  // The API answers first and mails afterwards. Only this account can register.
  const token = await until('verification mail', () =>
    readdirSync(MAIL).map((file) => readFileSync(`${MAIL}/${file}`, 'utf8').match(/token=(\w+)/)?.[1]).find(Boolean),
  );
  await call('POST', '/auth/verify-email', { json: { token, password: DEMO_PASSWORD } });
}

async function clear(path) {
  for (;;) {
    const { items } = await (await call('GET', path)).json();
    if (!items.length) return;
    for (const { id } of items) await call('DELETE', `${path}/${id}`);
  }
}

async function rebuild() {
  const day = (offset) => new Date(Date.now() + 7 * 3_600_000 + offset * DAY).toISOString().slice(0, 10);
  await clear('/documents');
  await clear('/items');
  for (const [name, description, bought, price, merchant, end, provider] of ITEMS) {
    const item = await post('/items', { name, description, purchased_on: day(bought), price, currency: 'IDR', merchant });
    await post('/warranties', {
      item_id: item.id, provider, start_date: day(bought), end_date: day(end), terms: 'Berlaku untuk kerusakan pabrik.',
    });
    const title = `Nota ${name.toLowerCase()}`;
    const document = await post('/documents', { title, category: 'receipt', item_id: item.id }, { 'idempotency-key': randomUUID() });
    await call('PUT', `/documents/${document.id}/content`, {
      raw: samplePdf(title), headers: { 'x-file-name': 'nota-contoh.pdf', 'content-type': 'application/pdf' },
    });
    await until(`scan of ${title}`, async () =>
      (await (await call('GET', `/documents/${document.id}/status`)).json()).status === 'available',
    );
  }
}

try {
  await signIn();
} catch (error) {
  if (error.status !== 401) throw error;
  await createAccount();
  await signIn();
}
await rebuild();
await call('POST', '/auth/logout');
console.log('demo data rebuilt');
