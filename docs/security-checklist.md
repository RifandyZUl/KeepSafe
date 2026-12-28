# Daftar periksa keamanan (selaras ASVS 5.0)

> **Bukan sertifikasi.** Ini adalah penilaian mandiri atas implementasi di
> repositori, dipetakan secara indikatif ke kategori OWASP ASVS 5.0. Verifikasi
> requirement-per-requirement, bukti eksternal, dan uji penetrasi independen
> **belum** dilakukan. Jangan menyatakan KeepSafe "ASVS Level 2 compliant"
> berdasarkan dokumen ini.

Legenda status:

- ✅ **Diterapkan dan diuji** — ada kode dan pengujian yang dijalankan pada
  repositori ini.
- 🟡 **Diterapkan, belum diuji penuh** — kode ada, tetapi validasi end-to-end
  (cloud/daemon/alat eksternal) belum.
- ⬜ **Belum** — belum ada atau belum memadai; tercatat di
  [release-gates.md](release-gates.md).
- — **Tidak berlaku** untuk arsitektur saat ini.

## Ringkasan per area

| Area (ASVS 5.0) | Status | Catatan |
|---|---|---|
| V1 Encoding & Sanitization | 🟡 | Escaping Svelte, sanitasi nama berkas, header `Content-Disposition` aman; CSP ketat. Trusted Types belum. |
| V2 Validation & Business Logic | ✅ | Allowlist DTO, `deny_unknown_fields`, batas panjang/ukuran, tanggal & harga tervalidasi, anti-enumerasi. |
| V3 Web Frontend Security | ✅ | CSP nonce/hash, tanpa `{@html}` data pengguna, cookie `HttpOnly`, `frame-ancestors 'none'`, tanpa CORS longgar. |
| V4 API & Web Service | ✅ | JSON-only, batas body, metode eksplisit, selubung galat, otorisasi per handler, tanpa CORS. |
| V5 File Handling | 🟡 | Magic bytes, karantina, pemindaian, fail-closed, unduhan attachment; ClamAV diuji pada stack Compose lokal; adapter S3 diuji terhadap MinIO lokal (akses anonim ditolak), bucket cloud nyata belum. |
| V6 Authentication | ✅ | Argon2id, kebijakan 15–256 + blocklist, verifikasi email, reset sekali pakai, rate limit. MFA belum. |
| V7 Session Management | ✅ | Token opaque ber-hash, idle+absolut, revoke, `__Host-`/`Secure` di produksi, rotasi saat login. |
| V8 Authorization | ✅ | Owner-scoped di semua kueri, 404 generik, uji dua akun; RLS belum. |
| V9 Self-contained Tokens | — | Tidak memakai JWT/self-contained token. |
| V10 OAuth/OIDC | — | Tidak ada login pihak ketiga. |
| V11 Cryptography | ✅ | Argon2id, SHA-256 untuk token/hash berkas, RNG OS; tidak ada kriptografi buatan sendiri. |
| V12 Secure Communication | 🟡 | Produksi wajib HTTPS + HSTS; TLS diakhiri Caddy. Konfigurasi TLS produksi belum diuji. |
| V13 Configuration | ✅ | `APP_ENV=production` fail-closed, rahasia dari env, image non-root, tanpa debug di produksi. |
| V14 Data Protection | 🟡 | Minimisasi, soft delete + purge, ekspor TTL, retensi terdokumentasi; enkripsi at-rest bergantung penyedia. |
| V15 Secure Coding & Architecture | 🟡 | Batas modul, error terpusat, clippy `-D warnings`, review; workflow CodeQL (JS/TS) hijau di GitHub Actions untuk commit `ad0b520` (28 Des 2026); ZAP baseline (pasif) berjalan di `nightly.yml`, hijau untuk commit `1e51587` (27 Des 2026). |
| V16 Logging & Error Handling | ✅ | Log JSON tanpa PII, `request_id`, audit events, pesan galat generik. Alert belum. |
| V17 WebRTC | — | Tidak ada WebRTC. |

## Kontrol rinci

### Autentikasi dan akun

- ✅ Kata sandi minimal 15 karakter, maksimal 256, spasi dihitung; blocklist
  frasa umum; pesan validasi per field.
- ✅ Hash Argon2id dengan salt acak; verifikasi di `spawn_blocking`; verifikasi
  dummy untuk email tak dikenal.
- ✅ Verifikasi email wajib sebelum login; token 24 jam, sekali pakai, hanya
  hash yang disimpan.
- ✅ Reset kata sandi: token 30 menit, sekali pakai, menggugurkan token
  sebelumnya, mencabut semua sesi.
- ✅ Ubah kata sandi memverifikasi kata sandi saat ini, menolak kata sandi yang
  sama, mencabut sesi lain.
- ✅ Rate limit login per IP dan per email, registrasi, lupa sandi, re-auth,
  ekspor, hapus akun, ubah sandi, unggah. `429` + `Retry-After`.
- ✅ Bucket rate limit bersama di PostgreSQL (`RATE_LIMIT_DRIVER=postgres`,
  wajib di produksi; hanya hash SHA-256 yang disimpan, jam database). Dua
  instance API berbagi kuota — diuji integrasi; 40 panggilan serentak dengan
  batas 5 menghasilkan tepat 5 diizinkan/35 ditolak (1,33 dtk, build debug).
  Mode `memory` hanya untuk dev/single-instance; backend error = fail-closed.
  Throughput pada beban produksi belum diukur.
- ✅ `prune_stale()` pembersih bucket berjalan setelah setiap pemeriksaan
  ke-1024 (bukan pada pemeriksaan pertama), sehingga instance baru tidak
  menghapus bucket lama sebelum tugas retensi berjalan.
- ✅ Respons register/forgot generik (anti-enumerasi).
- ✅ Pemeriksaan kata sandi bocor (HIBP k-anonymity) saat daftar, reset, dan ubah;
  *fail-open* bila layanan tak terjangkau.
- ⬜ MFA (TOTP/passkey) — belum menjadi syarat P0, tetapi dipertimbangkan.
- 🟡 Notifikasi login baru — belum ada.

### Sesi dan CSRF

- ✅ Token sesi 256-bit dari `OsRng`; hanya SHA-256 di `sessions.token_hash`.
- ✅ Cookie `HttpOnly; SameSite=Lax; Path=/`; produksi `Secure` dan
  `__Host-keepsafe_session` (divalidasi saat start).
- ✅ Idle timeout 30 menit (default) dan absolut 24 jam (default); `last_seen_at`
  diperbarui.
- ✅ Logout, revoke satu sesi, revoke semua sesi; reset/hapus akun mencabut
  semua.
- ✅ Semua metode tidak aman mewajibkan `Origin` exact match + Fetch Metadata;
  `null` origin ditolak; tanpa CORS. Pengecualian hanya untuk login token dan
  permintaan bearer tanpa cookie (aplikasi mobile).
- ✅ Tidak ada mutasi lewat `GET`.
- ✅ Smoke peramban: cookie sesi tidak terlihat di `document.cookie`.

### Otorisasi

- ✅ Setiap kueri menyaring `owner_user_id`; ID diambil dari sesi.
- ✅ Sumber daya milik akun lain → `404` yang sama dengan tidak ada.
- ✅ FK komposit `(…, owner_user_id)` menjaga konsistensi kepemilikan.
- ✅ Uji dua akun untuk API dan SSR: baca/hapus/taut dokumen orang lain gagal.
- 🟡 RLS PostgreSQL belum diaktifkan sebagai lapisan kedua.

### Unggahan dan unduhan berkas

- ✅ Hanya PDF/JPEG/PNG; maksimum 15 MiB (15.728.640 byte) di HTTP dan
  aplikasi; kuota akun 1 GiB (default).
- ✅ Magic bytes (`%PDF-`, JPEG SOI, PNG signature); header klien diabaikan.
- ✅ Karantina → pemindaian → `available`/`rejected`/`failed`; pemindaian
  gagal tidak pernah menjadi `available`. Uji scanner tak terjangkau
  (`127.0.0.1:1`): retry → dead-letter → `failed`/`scan_unavailable`, unduhan
  `409 file_not_available`, tidak ada objek di `clean/`.
- ✅ EICAR di dalam PDF valid → `rejected`/`malware_detected`.
- ✅ Unduhan hanya `available`, `attachment`, `nosniff`, `private, no-store`,
  CSP `default-src 'none'; sandbox`.
- ✅ Nama berkas disanitasi; ekstensi diselaraskan; fallback ASCII + RFC 5987.
- ✅ Tidak ada URL publik/presigned URL.
- 🟡 ClamAV sungguhan sudah diuji pada stack Compose lokal (PDF bersih →
  `available`, EICAR → `rejected`/`malware_detected`); kapasitas, signature,
  dan pemantauan produksi belum.
- 🟡 Adapter S3 (AWS SDK) diuji terhadap MinIO lokal: put/get/list/delete
  idempoten, prefix terpisah, GET objek & listing tanpa kredensial ditolak,
  bucket salah → error (fail-closed). Penyedia cloud nyata, IAM minimum, dan
  bucket policy produksi belum diuji.
- ⬜ Pemindaian malware berlapis (mis. CDR) — tidak direncanakan untuk P0.

### Validasi dan penanganan input

- ✅ DTO `deny_unknown_fields`; tipe ketat; batas panjang judul, catatan,
  deskripsi, merchant, provider, terms, email.
- ✅ Harga: digit + maks 2 desimal, tanpa tanda/notasi ilmiah, `NUMERIC(15,2)`.
- ✅ Tanggal: `DATE` murni; validasi `end_date >= start_date`.
- ✅ Cursor opaque dibatasi 256 karakter dan divalidasi.
- ✅ Query SQL berparameter; SQL dinamis hanya kolom tetap + `AssertSqlSafe`.
- ✅ Pencarian `ILIKE` dengan escape wildcard.
- ✅ Badan JSON maks 1 MiB.

### Frontend

- ✅ CSP `mode: 'auto'` dengan nonce/hash; `object-src 'none'`;
  `frame-ancestors 'none'`; `base-uri 'self'`; `form-action 'self'`.
- ✅ `app.html` tanpa skrip/gaya inline; `#app-shell` via CSS.
- ✅ Font dan aset di-host sendiri; tanpa CDN pihak ketiga.
- ✅ Halaman privat digerbangi di server (`/auth/me`), gagal = redirect login.
- ✅ `next` hanya path relatif internal.
- ✅ Status aksesibel (ikon + teks), `aria-live`, label terlihat.
- 🟡 `style-src-attr 'unsafe-inline'` diperlukan oleh atribut `style` dinamis
  Svelte; elemen `<style>` tetap dibatasi.
- ✅ SvelteKit 3.6.0: `npm audit` penuh 0 temuan (22 Des 2026).
- 🟡 Audit axe otomatis (WCAG 2.x A/AA) lulus di semua halaman yang dikunjungi
  E2E; uji keyboard dan screen reader manual belum.

### Data dan privasi

- ✅ Minimisasi data: hanya field yang diperlukan.
- ✅ Ekspor: re-auth, rate limit, ZIP ber-TTL, pemilik saja, audit.
- ✅ Hapus akun: re-auth + frasa `HAPUS AKUN`, akses seketika ditutup, sesi
  dicabut, pekerjaan pembersihan terlacak.
- ✅ Soft delete langsung menutup akses; worker menghapus objek fisik.
- ✅ Retensi terdokumentasi di [retention-policy.md](retention-policy.md) dan
  dijalankan worker (`run_retention`, saat start + tiap 6 jam): sesi/token/
  idempotency key kedaluwarsa, outbox selesai (30 hari)/dead-letter (90 hari),
  `audit_events` (`AUDIT_RETENTION_DAYS`), metadata ekspor & penghapusan akun
  terminal, serta bucket rate limit > 2 jam. Diuji terhadap PostgreSQL nyata.
- 🟡 Enkripsi at-rest bergantung penyedia (volume/bucket); bukan E2EE.
- 🟡 Retensi log aplikasi mengikuti penyedia log (belum dikonfigurasi).
- ⬜ DPIA/ROPA final dan peninjauan hukum (UU PDP, PP 33/2026, PSE).

### Infrastruktur dan operasi

- ✅ `APP_ENV=production` menolak: cookie non-Secure/tanpa `__Host-`, URL
  non-HTTPS, storage non-S3, scanner non-ClamAV, mailer non-Resend, rate
  limiter non-PostgreSQL, database host lokal.
- ✅ Dockerfile multi-stage, pengguna non-root, tanpa toolchain build di image
  runtime.
- ✅ Caddy: TLS, batas body 16 MiB, header keamanan, pemisahan `/api/v1`.
- ✅ Health check liveness/readiness.
- 🟡 Stack Compose lokal sudah di-build, dijalankan, dan lulus smoke 96/96
  (21 Des 2026), E2E Playwright 8/8 dengan Edge lokal (22 Des 2026), serta
  latihan restore lokal (22 Des 2026: 16 tabel/182 baris + 4 objek SHA-256
  identik). Compose produksi lulus gladi lokal dengan pengganti S3/Resend
  (smoke 96/96), belum terhadap layanan nyata.
  Workflow CI membangun image, menjalankan Trivy (CRITICAL/HIGH gagal), dan
  menghasilkan SBOM CycloneDX; workflow hijau di
  GitHub Actions untuk commit `ad0b520` (28 Des 2026).
- 🟡 Latihan restore lokal lulus untuk `pg_dump` + salin volume di satu host.
  Belum ada IaC, manajemen rahasia, backup otomatis + PITR, backup off-site,
  atau pengukuran RPO/RTO terhadap backup penyedia.
- ⬜ Metrik, alert, dasbor, on-call/eskalasi.
- 🟡 CI: gitleaks (secret scan), `cargo audit` + `npm audit`, job `contract`
  OpenAPI (lokal lulus: 40 operasi/28 path; belum validasi skema), build image +
  Trivy + SBOM, workflow nightly (smoke Compose + restore drill + Playwright),
  dan CodeQL (javascript-typescript, security-extended) sudah ada di workflow
  dan action dipin ke commit SHA; hijau di GitHub Actions untuk commit
  `ad0b520` (28 Des 2026). `npm audit` penuh bersih (22 Des 2026). ZAP baseline (pasif) berjalan di `nightly.yml`, hijau untuk commit `1e51587` (27 Des 2026).
- 🟡 E2E Playwright: 36/36 lulus di Edge, Firefox, dan WebKit terhadap stack
  Compose lokal, termasuk alur terautentikasi dan axe (landing, header keamanan, 0 galat konsol/CSP, overflow mobile,
  halaman hukum, form auth, validasi daftar, galat login generik, redirect
  `/app`, 404). Belum dieksekusi di nightly dalam versi ini.
- 🟡 Uji ketahanan: scanner mati sudah diuji fail-closed end-to-end. DB/storage
  mati, restart worker, dan beban rate limiter PostgreSQL belum diuji.
- ⬜ Review keamanan independen/penetrasi; 0 critical/high sebelum publik.

### Logging dan audit

- ✅ Log JSON dengan `request_id`, metode, path, status, durasi.
- ✅ Tidak mencatat badan, query string, email penerima, token, atau isi berkas.
- ✅ `audit_events` untuk auth, item, dokumen, garansi, ekspor, penghapusan,
  dengan hasil `success`/`denied`/`failure`.
- ✅ Galat internal tidak membocorkan detail ke klien.
- 🟡 Retensi `audit_events` sudah otomatis lewat worker (`AUDIT_RETENTION_DAYS`);
  akses terbatas ke audit, pengiriman log ke penyimpanan terpusat, dan
  peringatan anomalai belum dioperasikan.
- ⬜ Pengiriman log ke penyimpanan terpusat dengan kontrol akses.

## Cara memverifikasi ulang

```bash
cd backend
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
TEST_DATABASE_URL=postgres://keepsafe:keepsafe@127.0.0.1:55432/keepsafe cargo test --workspace

# Opsional: uji adapter S3 terhadap endpoint S3-compatible (mis. MinIO lokal)
# TEST_S3_ENDPOINT=http://127.0.0.1:19000 TEST_S3_BUCKET=keepsafe-test \
# TEST_S3_ACCESS_KEY_ID=... TEST_S3_SECRET_ACCESS_KEY=... \
#   cargo test -p keepsafe-infra s3_storage_roundtrip -- --nocapture

cd ../frontend
npm ci
npm run check
npm test
npm run build
npm run test:e2e           # butuh stack di http://localhost:8088 (E2E_BASE_URL)

# Dari root repo (butuh stack Compose untuk restore-drill/smoke)
node scripts/check-openapi.mjs
node scripts/restore-drill.mjs
```

Hasil terakhir yang tercatat ada di [test-plan.md](test-plan.md). Dokumen ini
harus diperbarui setiap kali kontrol berubah; status tidak boleh dinaikkan
tanpa bukti.
