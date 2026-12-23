# KeepSafe

Arsip pribadi untuk nota, kartu garansi, dan dokumen penting lain — beserta pengingat
masa garansi yang tampil di dalam aplikasi. KeepSafe dibangun berdasarkan
`KeepSafe_PRD_Technical_Blueprint_v1.0_2026-12-17.docx` (P0) sebagai *modular monolith*
yang rapi: backend Rust (Axum + SQLx + PostgreSQL), frontend SvelteKit + TypeScript +
Tailwind CSS, worker latar belakang, dan penyimpanan objek privat.

> **Status jujur:** ini adalah implementasi teknis yang telah diuji secara lokal (unit,
> integrasi API + PostgreSQL sungguhan, dan smoke test peramban terhadap build produksi),
> tetapi **belum siap untuk beta publik**. Daftar hal yang masih harus diselesaikan ada di
> [Sebelum beta publik](#sebelum-beta-publik) dan [docs/release-gates.md](docs/release-gates.md).

---

## Fitur utama

- **Akun & sesi** — pendaftaran dengan verifikasi email, login, lupa/atur ulang kata sandi,
  ubah kata sandi, daftar & pencabutan sesi. Kata sandi minimal 15 karakter dengan
  blocklist, di-hash Argon2id. Sesi berupa token acak 256-bit yang hanya disimpan sebagai
  hash SHA-256 di server, dikirim lewat cookie `HttpOnly; SameSite=Lax` (produksi:
  `__Host-` + `Secure`).
- **Barang** — nama, deskripsi, tanggal pembelian (`DATE`, tanpa pergeseran zona waktu),
  harga `NUMERIC(15,2)` yang dikirim sebagai string, mata uang, toko. Pencarian dan
  paginasi keyset.
- **Garansi** — banyak garansi per barang. Status diturunkan dari tanggal saat dibaca
  (`unknown`, `active`, `expiring_soon` bila sisa 0–30 hari, `expired` bila hari ini >
  tanggal berakhir). Pengingat otomatis pada 30, 14, dan 7 hari sebelum berakhir (hanya
  tanggal ≥ hari ini), idempoten dan aman untuk banyak worker.
- **Dokumen** — unggah PDF/JPEG/PNG maksimal 15 MiB (`15.728.640` byte) dengan validasi
  *magic bytes* di server. Berkas masuk karantina → dipindai → `available` atau
  `rejected`/`failed`. Gagal memindai berarti berkas **tidak pernah** bisa diunduh
  (*fail-closed*). Unduhan hanya untuk berkas `available`, sebagai `attachment` dengan
  `X-Content-Type-Options: nosniff`, `Cache-Control: private, no-store`, dan CSP
  `default-src 'none'; sandbox`.
- **Pengingat** — kotak masuk di aplikasi dengan penanda sudah/belum dibaca. Hanya
  notifikasi dalam aplikasi; bukan jaminan pengiriman.
- **Dasbor** — ringkasan barang, dokumen tersedia, status garansi, pengingat belum dibaca,
  penggunaan kuota penyimpanan, dan garansi mendatang terdekat.
- **Privasi & data** — ekspor ZIP (metadata JSON + CSV + berkas asli tersedia) dengan
  autentikasi ulang kata sandi dan masa berlaku singkat; penghapusan akun dengan kata
  sandi + konfirmasi persis `HAPUS AKUN`, akses ditutup seketika, sesi dicabut, worker
  membersihkan data dan objek fisik.
- **Keamanan aplikasi** — otorisasi berbasis pemilik di setiap kueri (sumber daya milik
  akun lain selalu `404`), pemeriksaan `Origin` + Fetch Metadata pada metode tidak aman,
  tanpa CORS, batas laju per aksi, header keamanan, CSP berbasis nonce/hash di frontend,
  log terstruktur tanpa isi berkas/token/email, dan `audit_events` untuk aksi penting.

## Arsitektur singkat

```
Peramban ──HTTPS──▶ Caddy (satu origin publik) ──/api/v1/*──▶ keepsafe-api (Axum) ──▶ PostgreSQL
                         │                                        │
                         └────────── semua path lain ──▶ keepsafe-web (SvelteKit SSR / adapter-node)
                                                                  │
                                       keepsafe-worker ── outbox (FOR UPDATE SKIP LOCKED)
                                         ├─ pindai karantina (ClamAV / builtin-dev)
                                         ├─ promosi ke clean/ atau tolak + hapus
                                         ├─ bangun ekspor ZIP (TTL singkat)
                                         ├─ hapus akun & objek fisik
                                         ├─ kirim pengingat jatuh tempo
                                         ├─ rekonsiliasi DB ↔ storage objek
                                         └─ retensi berkala (start + tiap 6 jam)
```

- **Satu origin publik.** `/api/v1/*` diteruskan ke API dengan path dipertahankan; path
  lain ke SvelteKit. Browser tidak pernah memanggil API lintas origin, sehingga CORS
  dimatikan dan pemeriksaan `Origin` menjadi pertahanan CSRF yang kuat.
- **Autentikasi halaman privat di server.** Hook SvelteKit memanggil `GET /auth/me`
  untuk setiap permintaan `/app/*`; bila gagal (sesi tidak ada/dicabut/API tidak dapat
  dijangkau) pengguna dialihkan ke `/login?next=…` (*fail-closed*). Cookie sesi diteruskan
  dari API ke browser oleh kode server.
- **Konsistensi basis data ↔ objek.** Perubahan metadata dan outbox berada dalam satu
  transaksi PostgreSQL. Worker mengklaim event dengan `FOR UPDATE SKIP LOCKED`, setiap
  handler idempoten, dan tugas rekonsiliasi berkala menandai berkas `available` yang
  objeknya hilang sebagai `failed`, menuntaskan pemindaian yang macet, mengulang
  penghapusan yang tertunda, serta membersihkan objek yatim.
- **Dua wilayah penyimpanan objek:** `quarantine/` (belum tepercaya) dan `clean/`
  (hanya berkas yang lolos pemindaian), plus `exports/` untuk arsip ZIP sementara. Tidak
  ada URL publik atau presigned URL.

Detail lengkap: [docs/architecture.md](docs/architecture.md).

## Struktur repositori

```
keepsafe/
├── backend/                 # Rust (workspace Cargo); jalankan perintah cargo dari sini
│   ├── apps/
│   │   ├── api/             # keepsafe-api — HTTP API Axum; tests/api/ (integrasi per topik)
│   │   └── worker/          # keepsafe-worker — proses latar belakang
│   ├── crates/
│   │   ├── domain/          # aturan murni: validasi, status garansi, pengingat, nama berkas
│   │   ├── application/     # use case, DTO, port, error; src/worker/ (satu modul per pekerjaan)
│   │   └── infra/           # PostgreSQL, Argon2id, storage lokal/S3, scanner, mailer, rate limit
│   ├── migrations/          # SQL forward-only
│   └── Dockerfile           # target `api` dan `worker`
├── frontend/                # SvelteKit + Tailwind; jalankan perintah npm dari sini
│   ├── src/
│   │   ├── routes/          # halaman: (site) publik, (auth) masuk/daftar, (app) area pengguna
│   │   ├── lib/             # klien API, format, label, unggah; components/ dipakai lintas halaman
│   │   └── app.css          # token warna terang/gelap dan kelas komponen
│   ├── e2e/                 # Playwright
│   └── Dockerfile
├── infra/deploy/            # Caddyfile + compose.prod.yaml (referensi)
├── docs/                    # OpenAPI, arsitektur, ADR, threat model, runbook, dll.
├── scripts/
│   ├── smoke.mjs            # smoke test HTTP end-to-end terhadap stack lokal
│   ├── check-openapi.mjs    # kontrak OpenAPI ↔ router Axum (tanpa dependensi)
│   ├── fault-drill.mjs      # uji gangguan DB, storage, worker (pakai stack terpisah)
│   ├── load.mjs             # ukur beban rate limiter dan dampaknya ke pool DB
│   ├── prod-rehearsal.sh    # gladi compose.prod.yaml dengan pengganti lokal
│   └── restore-drill.mjs    # latihan restore PostgreSQL + volume storage (Docker Compose lokal)
├── .github/workflows/       # ci.yml (7 job), nightly.yml, codeql.yml, release.yml (belum dieksekusi)
├── compose.yaml             # stack lokal single-host (Postgres, ClamAV, api, worker, web, Caddy)
└── .env.example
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

## Prasyarat

- Rust & Cargo 1.100+ (edisi 2024)
- Node.js 26 + npm 11
- PostgreSQL 18 (lokal atau container)
- Docker + Docker Compose (opsional, untuk stack lengkap / ClamAV)

## Menjalankan secara lokal

### Opsi A — Docker Compose (paling dekat dengan produksi lokal)

```bash
docker compose up --build
# buka http://localhost:8088  (KEEPSAFE_PORT untuk mengganti port)
```

Stack ini menjalankan PostgreSQL, ClamAV (`clamav/clamav:stable`), API, worker, web, dan
Caddy. Penggunaan pertama ClamAV perlu beberapa menit untuk mengunduh basis data
tanda tangan virus; unggahan akan berstatus `scanning` sampai pemindai siap. Email
verifikasi/reset ditulis ke volume `mail-data` (driver `file`), bukan dikirim sungguhan.

> Catatan: stack lokal ini sudah di-build dan dijalankan (21 Des 2026) serta lulus smoke
> 96/96 terhadap `http://localhost:8088`, termasuk penolakan EICAR oleh daemon ClamAV
> sungguhan. Image api/worker di-build ulang 22 Des 2026 (perbaikan `prune_stale` rate
> limiter) dan smoke diulang: **96/96 lulus**. Kerangka produksi (`infra/deploy/compose.prod.yaml` dengan S3/Resend/TLS)
> **belum** diuji terhadap layanan nyata (lihat [Sebelum beta publik](#sebelum-beta-publik)).
>
> Jika `postgres` gagal start dengan pesan `unused mount/volume`, pastikan volume
> `pgdata` dipasang di `/var/lib/postgresql` (bukan `/var/lib/postgresql/data`); itu
> layout yang diwajibkan image PostgreSQL 18+. Jika volume dari percobaan lama masih
> ada, jalankan `docker compose down && docker volume rm keepsafe_pgdata` lalu ulangi.

### Opsi B — Pengembangan manual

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

Semua variabel dijelaskan di [.env.example](.env.example). Ringkasan yang paling penting:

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

## Verifikasi & pengujian

Yang **sudah dijalankan dan lulus** pada repositori ini:

| Perintah | Hasil |
|---|---|
| `cargo fmt --all -- --check` | bersih |
| `cargo clippy --workspace --all-targets -- -D warnings` | bersih |
| `cargo test --workspace` (dengan PostgreSQL uji; 22 Des 2026) | **61 lulus, 0 gagal** (domain 21, application 6, infra 19, api lib 6, integrasi API 9) — termasuk kata sandi bocor (HIBP tiruan), upgrade dari skema 0001 berisi data, uji konkurensi rate limiter PostgreSQL (40 panggilan serentak, batas 5 → 5 diizinkan/35 ditolak, 1,33 dtk, debug build) dan uji scanner mati fail-closed (retry → dead-letter → `failed`/`scan_unavailable`, unduhan 409, tanpa objek `clean/`) |
| `cargo test -p keepsafe-infra s3_storage_roundtrip` terhadap MinIO lokal (`TEST_S3_*` diisi) | **lulus** — put/get/list/delete idempoten, prefix terpisah, GET objek & listing tanpa kredensial ditolak, bucket salah → error (fail-closed) |
| Unit `mail::tests` (Resend) | **3 lulus** terhadap server HTTP tiruan lokal (payload + bearer, galat tanpa membocorkan body penyedia, endpoint tak terjangkau) |
| Integrasi bucket rate limit bersama PostgreSQL (dua instance API) + tugas retensi | **lulus** — kuota dibagi lintas instance, hanya hash tersimpan, `429` + `Retry-After`; baris lewat retensi dihapus, baris aktif tetap |
| `npm audit` (penuh) | 0 kerentanan (SvelteKit 3.6.0, Vite 8, TypeScript 6) |
| `npm run check` (di `frontend`) | 0 error, 0 warning |
| `npm test` (di `frontend`) | 21 lulus (3 berkas) |
| `npm run build` + `node build` | build produksi berhasil, CSP ketat aktif |
| `npm run test:e2e` terhadap stack Compose lokal (23 Des 2026) | **36/36 lulus** — 12 skenario di Edge, Firefox, dan WebKit, termasuk daftar → garansi → unggah → ekspor → hapus akun dan audit axe WCAG 2.x A/AA di mode terang dan gelap |
| `node scripts/fault-drill.mjs` (DB mati, storage tak terbaca, worker mati) | **16/16 lulus** |
| `node scripts/load.mjs` (satu mesin lokal) | banjir login 50 klien ditolak 1.084 rps; baca turun dari 1.237 ke 170 rps saat banjir (18 rps sebelum rate limiter diperbaiki) |
| `bash scripts/prod-rehearsal.sh` (`compose.prod.yaml`, HTTPS, layanan pengganti lokal) | smoke **96/96 lulus** |
| `node scripts/check-openapi.mjs` | **lulus** — 40 operasi di 28 path `docs/openapi.yaml` cocok dengan router Axum (40 operasi); setiap operasi punya `responses` |
| `node scripts/restore-drill.mjs` (stack Compose lokal, 22 Des 2026) | **lulus** — run ulang final: `pg_dump -Fc` 55.777 byte; restore ke DB sementara: 16 tabel/182 baris cocok; 4 objek storage disalin ke volume sementara dengan manifes SHA-256 identik; 14,8 dtk (run pertama 113 baris/2 objek, 15,4 dtk); sumber daya sementara dibersihkan. Ini latihan lokal satu host, bukan bukti RPO/RTO produksi |
| Uji asap end-to-end via peramban + HTTP terhadap API/worker nyata dan build frontend (`vite preview`) | 96/96 pemeriksaan lulus; semua halaman yang dikunjungi terhidrasi tanpa pelanggaran CSP di konsol peramban |
| `node build` (adapter-node) pada port 4174 | 200; CSP dengan nonce; tanpa CORS longgar; `X-Frame-Options: DENY`; `Cache-Control: private, no-store` |
| `docker compose -f compose.yaml config --quiet` dan varian produksi | sintaks valid |
| `docker compose up --build` (stack lokal: Postgres 18, ClamAV, API, worker, web, Caddy) | semua image ter-build; 6 layanan sehat; `GET /` dan `/api/v1/health/ready` → 200 |
| `node scripts/smoke.mjs` terhadap stack Compose di `http://localhost:8088` | **96/96 pemeriksaan lulus** (21 Des; diulang 22 Des setelah rebuild image api/worker dengan perbaikan `prune_stale` → **96/96 lulus** lagi); EICAR di dalam PDF ditolak (`rejected`/`malware_detected`) oleh ClamAV sungguhan |
| GitHub Actions — CI (`.github/workflows/ci.yml`, run `51005230049`, 22 Des 2026) | **7/7 job hijau** — gitleaks, Rust (fmt, clippy, 58 tes dengan PostgreSQL), Web (check, 19 unit test, build), Dependensi (`cargo audit` 0 kerentanan + 1 peringatan `unmaintained` chrono; `npm audit --omit=dev` bersih; audit penuh saat itu informatif), Kontrak OpenAPI, Compose config, dan Image (build api/worker/web, Trivy CRITICAL/HIGH bersih, SBOM CycloneDX terunggah) |
| GitHub Actions — CodeQL (`.github/workflows/codeql.yml`) | **hijau** (javascript-typescript, `security-extended`, action dipin ke commit SHA); backend Rust belum dianalisis |
| GitHub Actions — Nightly manual (`.github/workflows/nightly.yml`, run `51007240053`, 22 Des 2026) | **hijau** — build + up stack, smoke Compose **96/96**, latihan restore **16 tabel / 67 baris + 2 objek SHA-256 identik** dalam 3,1 dtk, Playwright **8/8 lulus** dengan Chromium |
| Validasi YAML `.github/workflows/{ci,nightly,codeql}.yml` (PyYAML) + `gitleaks dir` lokal | YAML valid (7 job CI + nightly compose + CodeQL JS/TS); gitleaks 0 temuan pada salinan sumber 148 berkas (22 Des 2026). Job gitleaks di GitHub Actions juga hijau |

Smoke HTTP end-to-end dapat dijalankan ulang dengan `node scripts/smoke.mjs` terhadap stack lokal.
Default-nya mengarah ke `http://localhost:4173` (`npm run preview`); untuk stack Compose gunakan
`BASE_URL=http://localhost:8088` dan `MAIL_DIR` yang menunjuk salinan berkas `.eml` dari volume
`keepsafe_mail-data`. Rincian skenario, cakupan, dan yang belum diuji:
[docs/test-plan.md](docs/test-plan.md).

## Dokumentasi

- [docs/openapi.yaml](docs/openapi.yaml) — kontrak API v1 (OpenAPI 3.1)
- [docs/architecture.md](docs/architecture.md) — arsitektur, alur permintaan, konsistensi
- [docs/adr/](docs/adr/) — catatan keputusan arsitektur (modular monolith, siklus berkas,
  autentikasi/sesi, ekspor & penghapusan akun, frontend same-origin)
- [docs/threat-model.md](docs/threat-model.md) — model ancaman STRIDE dan risiko residual
- [docs/security-checklist.md](docs/security-checklist.md) — daftar periksa keamanan
  selaras ASVS 5.0 (status per item; **bukan** sertifikasi)
- [docs/data-map.md](docs/data-map.md) — peta data, klasifikasi, ROPA-lite
- [docs/retention-policy.md](docs/retention-policy.md) — kebijakan retensi & penghapusan
- [docs/deployment.md](docs/deployment.md) — deployment, lingkungan, rahasia, penskalaan
- [docs/runbooks/incident-response.md](docs/runbooks/incident-response.md) — runbook insiden
- [docs/runbooks/disaster-recovery.md](docs/runbooks/disaster-recovery.md) — runbook DR
- [docs/test-plan.md](docs/test-plan.md) — rencana & status pengujian
- [docs/release-gates.md](docs/release-gates.md) — gerbang rilis & Definition of Ready beta publik

## Batasan produk yang perlu diketahui pengguna

- KeepSafe **bukan** enkripsi end-to-end. Operator layanan/guest OS/guest storage dapat
  mengakses data sesuai konfigurasi operasional.
- KeepSafe **bukan** layanan ketersediaan tinggi (HA) dan tidak menjanjikan SLA.
- Pengingat hanya tampil di aplikasi; tidak ada email/push/SMS dan **tidak dijamin**
  terkirim atau terbaca tepat waktu.
- Jangan mengunggah dokumen identitas (KTP, SIM, paspor), dokumen kesehatan, keuangan
  sensitif, atau dokumen anak. Peringatan ini ditampilkan di antarmuka.
- Kebijakan Privasi dan Ketentuan Penggunaan di `/legal/*` masih berstatus **draf beta**
  dan memuat alamat kontak placeholder (`privasi@keepsafe.example`,
  `keamanan@keepsafe.example`) yang **wajib diganti** sebelum dipublikasikan.

## Sebelum beta publik

Daftar berikut adalah pekerjaan yang **belum** selesai atau belum terbukti. Jangan
menganggap proyek ini aman/patuh hanya karena tes otomatis lulus.

1. **Workflow baru belum dieksekusi** — run GitHub Actions yang hijau (22 Des 2026)
   berasal dari versi sebelum upgrade SvelteKit 3. `nightly.yml` versi baru (tiga
   peramban, uji gangguan, beban, gladi produksi) dan `release.yml` (GHCR,
   provenance SLSA, cosign) belum pernah berjalan.
2. **Integrasi layanan produksi nyata** — `compose.prod.yaml` lulus gladi lokal
   dengan pengganti S3 dan Resend, tetapi belum diuji terhadap S3 cloud, API Resend,
   PostgreSQL terkelola, dan ClamAV produksi (kapasitas, pembaruan signature).
3. **Beban baru diukur lokal** — ulangi `scripts/load.mjs` di staging dan tetapkan
   SLO; angka satu mesin bukan kapasitas produksi.
4. **Tanpa 24/7 / on-call** — belum ada rotasi petugas, alat paging, atau SLA. Jangan
   mengklaim dukungan 24/7.
5. **Infrastruktur & rahasia** — belum ada IaC (Terraform/OpenTofu), manajemen rahasia,
   atau pipeline provisioning. `infra/deploy/compose.prod.yaml` hanya kerangka referensi.
6. **Audit keamanan independen** — belum ada uji penetrasi/review eksternal. Temuan
   critical/high harus nol sebelum publik.
7. **Kepatuhan hukum** — Kebijakan Privasi, Ketentuan Penggunaan, DPA vendor, analisis
   UU PDP/PP 33/2026, dan kewajiban PSE perlu ditinjau penasihat hukum; kontak placeholder
   harus diganti; dasar pemrosesan & pemberitahuan kegagalan (3×24 jam) perlu pemilik.
8. **Kesiapan operasi** — latihan restore lokal hanya `pg_dump` + salin volume di
   satu host. Backup penyedia/PITR/off-site, skenario mismatch DB↔objek, bukti
   RPO ≤24 jam / RTO ≤8 jam, pemantauan, alert, dan halaman status belum ada.
9. **DAST** — ZAP baseline (pasif) sudah ditulis di `nightly.yml` tetapi belum pernah dijalankan;
   pemindaian aktif dan terautentikasi belum ada. CodeQL baru mencakup frontend.
10. **HIBP bersifat *fail-open*** — bila layanan tak terjangkau, hanya blocklist
    offline yang berlaku. Penggunaannya perlu disebut di kebijakan privasi final.
11. **Aksesibilitas manual** — audit axe otomatis lulus; uji keyboard dan pembaca
    layar manual belum. Konkurensi dua worker untuk pengingat/scan belum diuji.
12. **Retensi log aplikasi** — tabel PostgreSQL (sesi, token, idempotency key,
    outbox, audit, metadata ekspor/penghapusan, bucket rate limit) sudah
    dibersihkan otomatis oleh worker (start + tiap 6 jam, diuji terhadap
    PostgreSQL). Retensi log aplikasi masih bergantung pada penyedia log dan
    belum dikonfigurasi; angka retensi final tetap perlu peninjauan hukum.

Detail dan status per item: [docs/release-gates.md](docs/release-gates.md).
