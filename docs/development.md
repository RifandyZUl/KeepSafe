# Panduan pengembangan

Cara tercepat menjalankan KeepSafe ada di [README](../README.md#setup-dan-menjalankan-secara-lokal).
Dokumen ini untuk menjalankan setiap bagian secara manual, mengatur konfigurasi, dan
menjalankan tes.

## Prasyarat

- Rust & Cargo 1.100+ (edisi 2024)
- Node.js 26 + npm 11
- PostgreSQL 18 (lokal atau container)
- Docker + Docker Compose (opsional, untuk stack lengkap / ClamAV)

## Menjalankan secara manual

1. Jalankan PostgreSQL, misalnya:

   ```bash
   docker run --name keepsafe-pg -e POSTGRES_USER=keepsafe -e POSTGRES_PASSWORD=keepsafe \
     -e POSTGRES_DB=keepsafe -p 55432:5432 -d postgres:18-alpine
   ```

   Port host bebas; bila `55432` bentrok dengan rentang port yang dikecualikan
   Windows (`netsh interface ipv4 show excludedportrange protocol=tcp`), pakai
   port lain (mis. `15433`) dan sesuaikan `DATABASE_URL`/`TEST_DATABASE_URL`.

2. Salin `.env.example` menjadi `.env` di root dan sesuaikan. Untuk pengembangan lokal
   tanpa ClamAV, gunakan `SCANNER_MODE=builtin` dan `STORAGE_DRIVER=local`,
   `MAIL_DRIVER=file`.
3. Jalankan API (menjalankan migrasi bila `RUN_MIGRATIONS=true`):

   ```bash
   cd backend
   set -a; . ../.env; set +a     # PowerShell: muat variabel dari .env secara manual
   cargo run -p keepsafe-api
   ```

4. Jalankan worker di terminal lain (juga dari `backend`, dengan variabel yang sama):

   ```bash
   cargo run -p keepsafe-worker
   ```

5. Jalankan frontend:

   ```bash
   cd frontend
   npm ci
   npm run dev        # http://localhost:5173, proxy /api/v1 → http://127.0.0.1:8080
   ```

Email verifikasi, reset kata sandi, dan tautan lainnya ditulis sebagai berkas `.eml` ke
`MAIL_FILE_DIR` (`var/mail/`). Buka berkas tersebut untuk mengambil tautan token.

Untuk mencoba build produksi frontend secara lokal: `npm run build` lalu `npm run preview`
(port 4173) atau `node build` dengan `ORIGIN`, `PUBLIC_BASE_URL`, dan `API_INTERNAL_URL`
disetel sesuai origin yang dipakai.

## Konfigurasi

Semua variabel dijelaskan di [.env.example](../.env.example). Ringkasan yang paling penting:

| Variabel | Keterangan |
|---|---|
| `APP_ENV` | `development` \| `test` \| `production`. Mode `production` menolak konfigurasi tidak aman saat mulai (*fail-closed*). |
| `DATABASE_URL` | URL PostgreSQL. Produksi wajib non-lokal. |
| `PUBLIC_BASE_URL` | Origin publik tunggal (mis. `https://keepsafe.example`). Dipakai untuk validasi `Origin` dan tautan email. |
| `BIND_ADDR` | Alamat dengar API (default `127.0.0.1:8080`). |
| `COOKIE_SECURE` / `COOKIE_NAME` | Produksi: `true` dan nama berawalan `__Host-` (default `__Host-keepsafe_session`). |
| `TRUST_PROXY_HOPS` | Jumlah reverse proxy tepercaya untuk `X-Forwarded-For` (0 = abaikan header; di belakang satu Caddy = 1). |
| `UPLOAD_MAX_BYTES` | Batas per berkas, maksimum kode `15728640` (15 MiB). |
| `STORAGE_QUOTA_BYTES` | Kuota per akun untuk berkas aktif (default 1 GiB). |
| `EXPORT_TTL_HOURS` | Masa berlaku arsip ekspor siap unduh (default 1 jam). |
| `STORAGE_DRIVER` | `local` (dev) \| `s3` (produksi, bucket privat). |
| `SCANNER_MODE` | `builtin` (dev: struktur + EICAR) \| `clamav` (produksi). |
| `MAIL_DRIVER` | `file` (dev) \| `resend` (produksi). |
| `RATE_LIMIT_DRIVER` | `memory` (dev/single-instance) \| `postgres` (bucket bersama semua instance API lewat tabel `rate_limit_buckets`; wajib di produksi). |
| `AUDIT_RETENTION_DAYS` / `EXPORT_METADATA_RETENTION_DAYS` / `DELETION_REQUEST_RETENTION_DAYS` | Umur retensi yang dijalankan worker (default 90 / 90 / 365 hari). |
| `API_INTERNAL_URL` | (web) URL API internal dari sisi server SvelteKit. |
| `ORIGIN` | (web) Origin publik untuk adapter-node; harus sama dengan `PUBLIC_BASE_URL`. |

Di mode `production`, API/worker menolak mulai bila: cookie tidak `Secure`/tanpa awalan
`__Host-`, `PUBLIC_BASE_URL` bukan HTTPS, `STORAGE_DRIVER` bukan `s3`, `SCANNER_MODE`
bukan `clamav`, `MAIL_DRIVER` bukan `resend`, `RATE_LIMIT_DRIVER` bukan `postgres`,
atau host database lokal.

## Tes

```bash
# Backend, dari backend/ (butuh PostgreSQL uji)
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
TEST_DATABASE_URL=postgres://keepsafe:keepsafe@127.0.0.1:55432/keepsafe cargo test --workspace

# Frontend, dari frontend/
npm run check
npm test
npm run build
```

### Menjalankan E2E Playwright

Dengan stack Compose atau preview yang sudah berjalan di `http://localhost:8088`
(default), dari `frontend`:

```bash
npm run test:e2e
# override: E2E_BASE_URL=http://localhost:4173 E2E_CHANNEL=chromium npx playwright test
```

Konfigurasi memakai Microsoft Edge yang terpasang di mesin (`channel: 'msedge'`,
tanpa mengunduh browser). Di CI/Ubuntu gunakan `E2E_CHANNEL=chromium` dan
`npx playwright install --with-deps chromium`.

Skrip lain di `scripts/` (smoke, uji gangguan, beban, latihan restore, gladi produksi)
beserta hasilnya dijelaskan di [test-plan.md](test-plan.md).
