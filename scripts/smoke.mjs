// Smoke test end-to-end untuk stack lokal.
//
// Prasyarat (lihat README "Menjalankan secara lokal"):
//   - API di :8080 dengan MAIL_DRIVER=file, SCANNER_MODE=builtin, STORAGE_DRIVER=local
//   - worker berjalan (memproses outbox: email verifikasi, pemindaian, pengingat)
//   - frontend di :4173 (`npm run preview`), yang mem-proxy /api/v1 ke API
//
// Pemakaian:
//   node scripts/smoke.mjs
//   BASE_URL=http://localhost:4173 MAIL_DIR=./var/mail node scripts/smoke.mjs
//
// Skrip ini membuat akun uji baru setiap kali dijalankan dan tidak menghapusnya.
import { readdirSync, readFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const BASE = process.env.BASE_URL ?? 'http://localhost:4173';
const ORIGIN = process.env.ORIGIN ?? BASE;
const REPO_ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const MAIL_DIR = process.env.MAIL_DIR ?? join(REPO_ROOT, 'var', 'mail');

const COOKIE_NAME = process.env.COOKIE_NAME ?? 'keepsafe_session';

const results = [];
function check(name, cond, extra = '') {
  results.push({ name, ok: Boolean(cond), extra });
  console.log(`${cond ? 'PASS' : 'FAIL'}  ${name}${extra ? `  [${extra}]` : ''}`);
  if (!cond) process.exitCode = 1;
}

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// Poll the file mailer directory until a message addressed to `email` appears.
// The worker processes the outbox asynchronously (poll interval up to 2s by default).
async function waitForMail(email, timeoutMs = 20000) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    let files = [];
    try {
      files = readdirSync(MAIL_DIR).filter((f) => f.endsWith('.eml'));
    } catch {
      files = [];
    }
    for (const f of files.sort().reverse()) {
      const content = readFileSync(join(MAIL_DIR, f), 'utf8');
      if (content.includes(email)) return content;
    }
    await sleep(300);
  }
  return null;
}

async function form(path, fields, cookie) {
  const body = new URLSearchParams(fields).toString();
  const headers = {
    'content-type': 'application/x-www-form-urlencoded',
    origin: ORIGIN,
    accept: 'text/html'
  };
  if (cookie) headers.cookie = cookie;
  return fetch(`${BASE}${path}`, {
    method: 'POST',
    headers,
    body,
    redirect: 'manual'
  });
}

async function call(method, path, { cookie, json, headers = {}, raw } = {}) {
  const h = { origin: ORIGIN, accept: 'application/json', ...headers };
  if (cookie) h.cookie = cookie;
  let body;
  if (json !== undefined) {
    h['content-type'] = 'application/json';
    body = JSON.stringify(json);
  } else if (raw !== undefined) {
    body = raw;
  }
  return fetch(`${BASE}${path}`, { method, headers: h, body, redirect: 'manual' });
}

const email = `smoke-${Date.now()}@example.com`;
const password = 'frasa sandi uji yang panjang sekali 2026';
const pdf = Buffer.concat([
  Buffer.from('%PDF-1.7\n1 0 obj\n<< /Type /Catalog >>\nendobj\n% padding padding padding\n'),
  Buffer.from('trailer\n<< /Root 1 0 R >>\nstartxref\n0\n%%EOF\n')
]);

// ---------------------------------------------------------------- public SSR
{
  const res = await fetch(`${BASE}/`);
  const html = await res.text();
  check('landing 200', res.status === 200);
  check('landing SSR content', html.includes('Bukti kepemilikan yang rapi'));
  check('landing X-Frame-Options', res.headers.get('x-frame-options') === 'DENY');
  check('landing CSP present', (res.headers.get('content-security-policy') || '').includes("default-src 'self'"));
  check('landing cache-control', res.headers.get('cache-control') === 'private, no-store');
  check('landing content-language? html lang=id', html.includes('<html lang="id"'));
  const noindex = res.headers.get('x-robots-tag');
  check('landing indexable (no x-robots-tag)', !noindex, String(noindex));
  // find a built css asset and fetch it
  const m = html.match(/\/_app\/immutable\/[^"']+\.css/);
  check('landing references built css', Boolean(m));
  if (m) {
    const css = await fetch(`${BASE}${m[0]}`);
    check('built css 200', css.status === 200);
  }
}
for (const path of ['/legal/privacy', '/legal/terms', '/login', '/register', '/forgot-password', '/reset-password', '/verify-email']) {
  const res = await fetch(`${BASE}${path}`);
  const html = await res.text();
  check(`GET ${path} 200`, res.status === 200, String(res.status));
  if (path === '/legal/privacy') {
    check('privacy draft mentions placeholder', html.includes('placeholder'));
    check('privacy noindex header', (res.headers.get('x-robots-tag') || '').includes('noindex') === false);
  }
  if (path === '/login') check('login page noindex header', (res.headers.get('x-robots-tag') || '').includes('noindex'));
  if (path === '/register') check('register SSR copy', html.includes('Mulai arsip pribadi Anda'));
}

// ---------------------------------------------------------- gate on /app
{
  const res = await fetch(`${BASE}/app/items?search=x`, { redirect: 'manual' });
  check('/app unauthenticated redirects 303', res.status === 303, String(res.status));
  check('/app redirect location', res.headers.get('location') === '/login?next=%2Fapp%2Fitems%3Fsearch%3Dx', res.headers.get('location') || '');
}

// -------------------------------------------------------------- register (SSR form action)
{
  const res = await form('/register', {
    email,
    password,
    confirm_password: 'beda',
    timezone: 'Asia/Jakarta'
  });
  const html = await res.text();
  check('register action rejects mismatched confirmation', res.status === 422 && html.includes('Konfirmasi kata sandi tidak sama'), String(res.status));

  const ok = await form('/register', { email, password, confirm_password: password, timezone: 'Asia/Jakarta' });
  const okHtml = await ok.text();
  check('register action succeeds', ok.status === 200 && okHtml.includes('Periksa kotak masuk Anda'), String(ok.status));
}

// ---------------------------------------------------------------- verify email
let token = null;
{
  const found = await waitForMail(email);
  check('verification email written to file mailer (by worker)', Boolean(found));
  if (found) {
    const m = found.match(/verify-email\?token=([A-Za-z0-9_\-%]+)/);
    check('verification email contains link', Boolean(m));
    token = m ? decodeURIComponent(m[1]) : null;
    check('verification email does not contain the plaintext password', !found.includes(password));
  }
}
{
  const unverifiedLogin = await form('/login', { email, password, next: '/app' });
  const html = await unverifiedLogin.text();
  check('login before verification refused', unverifiedLogin.status !== 303 && html.includes('Belum terverifikasi') || html.includes('verifikasi'), String(unverifiedLogin.status));

  const verify = await call('POST', '/api/v1/auth/verify-email', { json: { token, password } });
  check('verify-email 204', verify.status === 204, String(verify.status));
  const replay = await call('POST', '/api/v1/auth/verify-email', { json: { token, password } });
  check('verify-email replay rejected 400/410', [400, 404, 409, 410, 422].includes(replay.status), String(replay.status));
}

// ----------------------------------------------------------- login via SSR action
let cookie = null;
{
  const res = await form('/login', { email, password, next: '/app' });
  check('login action 303 to /app', res.status === 303 && res.headers.get('location') === '/app', `${res.status} ${res.headers.get('location')}`);
  const setCookies = res.headers.getSetCookie();
  const session = setCookies.find((c) => c.startsWith(`${COOKIE_NAME}=`));
  check('login sets session cookie', Boolean(session));
  if (session) {
    check('cookie HttpOnly + SameSite=Lax', /HttpOnly/i.test(session) && /SameSite=Lax/i.test(session), session.split(';').slice(1).join(';').trim());
    cookie = session.split(';')[0];
  }
  // open redirect attempt must land on /app
  const evil = await form('/login', { email, password, next: 'https://evil.example/' });
  check('login ignores external next', evil.status === 303 && evil.headers.get('location') === '/app', evil.headers.get('location') || '');
}

// ------------------------------------------------------------- authenticated SSR
async function page(path, expect = [], status = 200) {
  const res = await fetch(`${BASE}${path}`, { headers: { cookie }, redirect: 'manual' });
  const html = await res.text();
  const missing = expect.filter((s) => !html.includes(s));
  check(`SSR ${path} -> ${status}`, res.status === status && missing.length === 0, missing.length ? `missing: ${missing.join(' | ')}` : String(res.status));
  return { res, html };
}

{
  await page('/app', ['Ringkasan arsip Anda', 'Arsip Anda masih kosong', email]);
  await page('/app/items', ['Daftar barang', 'Belum ada barang']);
  await page('/app/documents', ['Arsip berkas', 'Unggah dokumen', 'Belum ada dokumen']);
  await page('/app/reminders', ['Kotak masuk pengingat', 'Belum ada pengingat']);
  await page('/app/settings/security', ['Keamanan akun', 'Ubah kata sandi', 'Sesi aktif', 'Perangkat ini']);
  await page('/app/settings/privacy', ['Privasi &amp; data', 'Ekspor data', 'Hapus akun', 'Belum ada permintaan ekspor']);
  await page('/app/items/not-a-uuid', ['Halaman tidak ditemukan'], 404);
}

// ------------------------------------------------------------------- item + warranty
let itemId = null;
let warrantyId = null;
const today = new Date();
const plusDays = (n) => {
  const d = new Date(Date.UTC(today.getUTCFullYear(), today.getUTCMonth(), today.getUTCDate() + n));
  return d.toISOString().slice(0, 10);
};
{
  const bad = await call('POST', '/api/v1/items', { cookie, json: { name: '' } });
  const badBody = await bad.json();
  check('item validation uses error envelope with fields', bad.status === 422 && badBody.error?.fields?.some((f) => f.field === 'name'), String(bad.status));

  const res = await call('POST', '/api/v1/items', {
    cookie,
    json: { name: 'Laptop kerja 14 inci', description: 'Unit uji asap', purchased_on: plusDays(-10), price: '12500000.50', currency: 'IDR', merchant: 'Toko Resmi Elektronik' }
  });
  const body = await res.json();
  check('create item 201', res.status === 201 && body.id, String(res.status));
  itemId = body.id;
  check('price stays a decimal string', body.price === '12500000.50', String(body.price));
  await page(`/app/items/${itemId}`, ['Laptop kerja 14 inci', 'IDR 12.500.000,50', 'Toko Resmi Elektronik', 'Belum ada garansi untuk barang ini']);

  const wres = await call('POST', '/api/v1/warranties', {
    cookie,
    json: { item_id: itemId, provider: 'Garansi resmi pabrikan', start_date: plusDays(-10), end_date: plusDays(7), terms: 'Tunjukkan nota asli.' }
  });
  const wbody = await wres.json();
  check('create warranty 201 with expiring_soon status', wres.status === 201 && wbody.status === 'expiring_soon' && wbody.days_remaining === 7, `${wres.status} ${wbody.status} ${wbody.days_remaining}`);
  warrantyId = wbody.id;

  await page(`/app/items/${itemId}`, ['Garansi resmi pabrikan', 'Segera berakhir', 'Tersisa 7 hari']);
  await page('/app', ['Laptop kerja 14 inci', 'Garansi mendatang', '1']);
}

// ------------------------------------------------------------------ upload + scan + download
let docId = null;
{
  const key = crypto.randomUUID();
  const reserve = await call('POST', '/api/v1/documents', {
    cookie,
    headers: { 'idempotency-key': key },
    json: { title: 'Nota Laptop Ñ', category: 'receipt', notes: 'Nomor nota 123', item_id: itemId }
  });
  const rbody = await reserve.json();
  check('reserve document 202 pending_upload', reserve.status === 202 && rbody.status === 'pending_upload' && rbody.upload_url === `/api/v1/documents/${rbody.id}/content`, `${reserve.status} ${rbody.status}`);
  docId = rbody.id;

  const replay = await call('POST', '/api/v1/documents', {
    cookie,
    headers: { 'idempotency-key': key },
    json: { title: 'Nota Laptop Ñ', category: 'receipt', notes: 'Nomor nota 123', item_id: itemId }
  });
  const replayBody = await replay.json();
  check('idempotent replay returns same document', replay.status === 202 && replayBody.id === docId);

  const spoof = await call('POST', '/api/v1/documents', {
    cookie,
    headers: { 'idempotency-key': crypto.randomUUID() },
    json: { title: 'Palsu', category: 'receipt' }
  });
  const spoofId = (await spoof.json()).id;
  const spoofPut = await call('PUT', `/api/v1/documents/${spoofId}/content`, {
    cookie,
    headers: { 'x-file-name': encodeURIComponent('palsu.pdf'), 'content-type': 'application/pdf' },
    raw: Buffer.from('ini bukan pdf sama sekali, hanya teks biasa yang cukup panjang untuk diuji')
  });
  check('spoofed content-type rejected with 415', spoofPut.status === 415, String(spoofPut.status));

  const put = await call('PUT', `/api/v1/documents/${docId}/content`, {
    cookie,
    headers: { 'x-file-name': encodeURIComponent('Nota Laptop Ñ.pdf'), 'content-type': 'application/pdf' },
    raw: pdf
  });
  const putBody = await put.json();
  check('upload accepted 202 scanning', put.status === 202 && putBody.status === 'scanning', `${put.status} ${putBody.status}`);

  // While scanning (or before worker picks it up) download must be refused.
  const early = await call('GET', `/api/v1/documents/${docId}/content`, { cookie });
  check('download refused before available', [404, 409].includes(early.status), String(early.status));

  let status = 'scanning';
  for (let i = 0; i < 30 && status !== 'available'; i += 1) {
    await sleep(500);
    const s = await call('GET', `/api/v1/documents/${docId}/status`, { cookie });
    status = (await s.json()).status;
  }
  check('worker scanned document to available', status === 'available', status);

  const dl = await call('GET', `/api/v1/documents/${docId}/content`, { cookie });
  const dlBytes = Buffer.from(await dl.arrayBuffer());
  check('download 200', dl.status === 200, String(dl.status));
  check('download content-disposition attachment + UTF-8 filename', (dl.headers.get('content-disposition') || '').startsWith('attachment;') && (dl.headers.get('content-disposition') || '').includes("filename*=UTF-8''Nota%20Laptop%20%C3%91.pdf"), dl.headers.get('content-disposition') || '');
  check('download nosniff', dl.headers.get('x-content-type-options') === 'nosniff');
  check('download private, no-store', dl.headers.get('cache-control') === 'private, no-store');
  check('download matches uploaded bytes', dlBytes.equals(pdf), `${dlBytes.length} vs ${pdf.length}`);

  await page(`/app/documents/${docId}`, ['Nota Laptop Ñ', 'Berkas tersedia', 'application/pdf', 'Nota Laptop Ñ.pdf', 'Unduh berkas']);
  await page('/app/documents', ['Nota Laptop Ñ', 'Tersedia', 'Nota / bukti pembelian']);
  await page(`/app/items/${itemId}`, ['Dokumen barang ini', 'Nota Laptop Ñ']);

  // Link the document to the warranty and check both SSR views.
  const link = await call('POST', `/api/v1/warranties/${warrantyId}/documents`, { cookie, json: { document_id: docId } });
  check('link document to warranty 204', link.status === 204, String(link.status));
  await page(`/app/items/${itemId}`, ['Dokumen garansi', 'Nota Laptop Ñ']);
  await page(`/app/documents/${docId}`, ['Garansi terkait', 'Garansi resmi pabrikan', 'Lepas tautan']);

  // EICAR signature inside a structurally valid PDF must be detected by the
  // built-in scanner and never become available.
  const eicar = Buffer.concat([pdf, Buffer.from('EICAR-STANDARD-ANTIVIRUS-TEST-FILE')]);
  const er = await call('POST', '/api/v1/documents', { cookie, headers: { 'idempotency-key': crypto.randomUUID() }, json: { title: 'EICAR uji', category: 'other_safe' } });
  const eicarId = (await er.json()).id;
  await call('PUT', `/api/v1/documents/${eicarId}/content`, { cookie, headers: { 'x-file-name': 'eicar.pdf' }, raw: eicar });
  let eStatus = 'scanning';
  let eResult = null;
  for (let i = 0; i < 30 && !['rejected', 'failed', 'available'].includes(eStatus); i += 1) {
    await sleep(500);
    const s = await call('GET', `/api/v1/documents/${eicarId}/status`, { cookie });
    const j = await s.json();
    eStatus = j.status;
    eResult = j.scan_result;
  }
  check('EICAR file rejected', eStatus === 'rejected' && eResult === 'malware_detected', `${eStatus} ${eResult}`);
  const eDl = await call('GET', `/api/v1/documents/${eicarId}/content`, { cookie });
  check('rejected file download refused', [404, 409].includes(eDl.status), String(eDl.status));
  await page(`/app/documents/${eicarId}`, ['Berkas ditolak', 'Terdeteksi malware']);
  const eDel = await call('DELETE', `/api/v1/documents/${eicarId}`, { cookie });
  check('delete rejected document 204', eDel.status === 204, String(eDel.status));
}

// ------------------------------------------------------------------- reminders
{
  let reminders = null;
  let reminderItems = [];
  for (let i = 0; i < 20; i += 1) {
    await sleep(500);
    const res = await call('GET', '/api/v1/reminders?filter=all', { cookie });
    reminders = await res.json();
    reminderItems = Array.isArray(reminders?.items) ? reminders.items : [];
    if (reminderItems.some((r) => r.status === 'delivered')) break;
  }
  const delivered = reminderItems.find((r) => r.status === 'delivered');
  check('worker delivered the 7-day reminder', Boolean(delivered) && delivered.offset_days === 7, JSON.stringify(reminderItems.map((r) => [r.offset_days, r.status])));
  check('reminder inbox reports unread count', reminders.unread_count === 1, String(reminders.unread_count));

  await page('/app/reminders', ['Laptop kerja 14 inci', 'Belum dibaca', 'Tandai sudah dibaca', 'dalam <strong class="font-numeric">7 hari</strong>']);
  await page('/app/reminders?filter=unread', ['Belum dibaca']);

  if (delivered) {
    const mark = await call('POST', `/api/v1/reminders/${delivered.id}/read`, { cookie, json: {} });
    check('mark reminder read 204', mark.status === 204, String(mark.status));
    const mark2 = await call('POST', `/api/v1/reminders/${delivered.id}/read`, { cookie, json: {} });
    check('mark reminder read is idempotent', mark2.status === 204, String(mark2.status));
  }
  const unreadPage = await page('/app/reminders?filter=unread', ['Tidak ada pengingat yang belum dibaca']);
  const allPage = await page('/app/reminders', ['Sudah dibaca', 'Status garansi saat ini']);
  void unreadPage; void allPage;
}

// ------------------------------------------------------------------ export ZIP
{
  const bad = await call('POST', '/api/v1/privacy/export', { cookie, json: { password: 'salah sekali' } });
  check('export rejects wrong password (401/403/422)', [400, 401, 403, 422].includes(bad.status), String(bad.status));

  const res = await call('POST', '/api/v1/privacy/export', { cookie, json: { password } });
  const body = await res.json();
  check('export request 202 queued', res.status === 202 && ['queued', 'processing'].includes(body.status), `${res.status} ${body.status}`);
  const exportId = body.id;

  const early = await call('GET', `/api/v1/privacy/export/${exportId}/download`, { cookie });
  check('export download before ready refused', [404, 409].includes(early.status), String(early.status));

  let st = body.status;
  for (let i = 0; i < 40 && st !== 'ready' && st !== 'failed'; i += 1) {
    await sleep(500);
    const s = await call('GET', `/api/v1/privacy/export/${exportId}`, { cookie });
    st = (await s.json()).status;
  }
  check('worker built export ZIP (ready)', st === 'ready', st);

  const dl = await call('GET', `/api/v1/privacy/export/${exportId}/download`, { cookie });
  const bytes = Buffer.from(await dl.arrayBuffer());
  check('export download 200 ZIP', dl.status === 200 && bytes.subarray(0, 2).toString() === 'PK', `${dl.status} ${bytes.subarray(0, 2).toString()}`);
  check('export content-disposition attachment', (dl.headers.get('content-disposition') || '').startsWith('attachment;'));

  await page('/app/settings/privacy', ['Siap diunduh', 'Unduh ZIP']);

  // IDOR: another user must not see this export.
  const otherEmail = `smoke-other-${Date.now()}@example.com`;
  await form('/register', { email: otherEmail, password, confirm_password: password, timezone: 'Asia/Jakarta' });
  const otherMail = await waitForMail(otherEmail);
  let otherToken = null;
  if (otherMail) {
    const m = otherMail.match(/verify-email\?token=([A-Za-z0-9_\-%]+)/);
    if (m) otherToken = decodeURIComponent(m[1]);
  }
  const vr = await call('POST', '/api/v1/auth/verify-email', { json: { token: otherToken, password } });
  const login2 = await call('POST', '/api/v1/auth/login', { json: { email: otherEmail, password } });
  const cookie2 = login2.headers.getSetCookie().find((c) => c.startsWith(`${COOKIE_NAME}=`))?.split(';')[0];
  const idor = await call('GET', `/api/v1/privacy/export/${exportId}`, { cookie: cookie2 });
  check('export IDOR returns 404', idor.status === 404, String(idor.status));
  const idorItem = await call('GET', `/api/v1/items/${itemId}`, { cookie: cookie2 });
  check('item IDOR returns 404', idorItem.status === 404, String(idorItem.status));
  const idorSsr = await fetch(`${BASE}/app/items/${itemId}`, { headers: { cookie: cookie2 } });
  const idorHtml = await idorSsr.text();
  check('SSR IDOR renders 404', idorSsr.status === 404 && idorHtml.includes('Halaman tidak ditemukan'), String(idorSsr.status));
  // CSRF: cross-origin JSON mutation must be rejected.
  const csrf = await fetch(`${BASE}/api/v1/items`, {
    method: 'POST',
    headers: { cookie: cookie2, origin: 'https://evil.example', 'content-type': 'application/json' },
    body: JSON.stringify({ name: 'csrf' })
  });
  check('cross-origin mutation rejected 403', csrf.status === 403, String(csrf.status));
  const csrfNone = await fetch(`${BASE}/api/v1/items`, { method: 'POST', headers: { cookie: cookie2, 'content-type': 'application/json' }, body: JSON.stringify({ name: 'csrf' }) });
  check('missing Origin mutation rejected 403', csrfNone.status === 403, String(csrfNone.status));
}

// -------------------------------------------------------- security settings + password change
{
  const sessions = await (await call('GET', '/api/v1/auth/sessions', { cookie })).json();
  const sessionItems = Array.isArray(sessions?.items) ? sessions.items : [];
  check('one active session listed before change?', sessionItems.length >= 1, String(sessionItems.length));

  const wrong = await call('POST', '/api/v1/auth/password/change', { cookie, json: { current_password: 'salah', new_password: 'kata sandi baru yang panjang sekali 99' } });
  check('password change with wrong current password rejected', [400, 401, 403, 422].includes(wrong.status), String(wrong.status));
  const ok = await call('POST', '/api/v1/auth/password/change', { cookie, json: { current_password: password, new_password: 'kata sandi baru yang panjang sekali 99' } });
  check('password change 204', ok.status === 204, String(ok.status));
  const relog = await form('/login', { email, password: 'kata sandi baru yang panjang sekali 99', next: '/app/settings/security' });
  check('login with new password 303', relog.status === 303 && relog.headers.get('location') === '/app/settings/security', `${relog.status} ${relog.headers.get('location')}`);
}

// -------------------------------------------------------------------- logout
{
  const res = await form('/logout', {}, cookie);
  check('logout 303 to /login', res.status === 303 && res.headers.get('location') === '/login', `${res.status} ${res.headers.get('location')}`);
  const cleared = res.headers.getSetCookie().find((c) => c.startsWith(`${COOKIE_NAME}=`));
  check('logout clears cookie', Boolean(cleared && /keepsafe_session=;/.test(cleared)), cleared || '');
  const after = await fetch(`${BASE}/app`, { headers: { cookie }, redirect: 'manual' });
  check('session unusable after logout', after.status === 303 || after.status === 401, String(after.status));
}

const failed = results.filter((r) => !r.ok);
console.log(`\n${results.length - failed.length}/${results.length} checks passed`);
if (failed.length) {
  console.log('FAILED:', failed.map((f) => f.name).join('; '));
}
