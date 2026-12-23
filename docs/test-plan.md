# Rencana dan status pengujian

Dokumen ini mencatat strategi pengujian, apa yang **benar-benar dijalankan**,
hasilnya, dan apa yang belum diuji. Hasil di bawah berasal dari lingkungan
pengembangan Windows pada 17–22 Desember 2026; lingkungan lain dapat berbeda.

## 1. Strategi

| Lapis | Tujuan | Alat |
|---|---|---|
| Unit domain | Aturan murni: tanggal/garansi, pengingat, validasi, nama berkas, cursor | `cargo test -p keepsafe-domain` |
| Unit aplikasi | Validasi use case, harga, LIKE escaping, util | `cargo test -p keepsafe-application` |
| Unit infrastruktur | Rate limit (in-memory, hash bucket PostgreSQL), scanner builtin/ClamAV tak terjangkau, storage lokal, adapter S3 terhadap MinIO (opsional via env), mailer file/Resend terhadap server HTTP tiruan, keamanan | `cargo test -p keepsafe-infra` |
| Integrasi API | Router Axum + PostgreSQL nyata + storage lokal + mailer file + worker, alur keamanan & privasi end-to-end, bucket rate limit bersama dua instance API, tugas retensi | `backend/apps/api/tests/api/` |
| Frontend unit | Format tanggal/harga, label status | `vitest` |
| Frontend statis | Tipe + Svelte + a11y dasar | `svelte-check` |
| Build | Build produksi adapter-node dan CSP | `npm run build`, `node build` |
| E2E peramban | Hidrasi, header keamanan, tanpa galat konsol/CSP, formulir auth, redirect `/app`, 404, overflow mobile | Playwright (`frontend/e2e`, `npm run test:e2e`) dengan Edge lokal |
| Smoke peramban manual | Alur pengguna nyata lintas halaman | Edge via browser tool |
| Smoke HTTP | 96 pemeriksaan end-to-end terhadap API + worker + build preview, lalu terhadap stack Compose | `scripts/smoke.mjs` (lihat §6) |
| Kontrak OpenAPI | Path + metode `docs/openapi.yaml` harus sama dengan router Axum | `node scripts/check-openapi.mjs` (tanpa dependensi) |
| Stack container | Build image + jalankan Postgres, ClamAV, API, worker, web, Caddy | `docker compose up --build` (lihat §6) |
| Latihan restore | Dump PostgreSQL → restore ke DB sementara + salin volume storage → bandingkan jumlah baris & SHA-256 objek | `node scripts/restore-drill.mjs` (lihat §6) |
| Konfigurasi deploy | Validasi sintaks compose | `docker compose config` |
| Workflow CI | Validasi YAML + perintah lokalnya | `.github/workflows/{ci,nightly,codeql}.yml` (versi commit `20384cd` hijau di GitHub; versi baru belum dieksekusi) |

## 2. Lingkungan yang dipakai

- Windows, Rust/Cargo 1.100.0, Node 26.13.0, npm 11.20.0, Docker 29.9.3.
- PostgreSQL 18 container `keepsafe-pg` di `127.0.0.1:15433`
  (`keepsafe`/`keepsafe`/`keepsafe`). Port host bebas; pada 21 Des dipakai
  `55432`, lalu diganti `15433` pada 22 Des karena Windows mengecualikan
  sebagian rentang port (`netsh interface ipv4 show excludedportrange`).
- API/worker dijalankan sebagai proses lokal; frontend `npm run preview`
  (port 4173) dan `node build` (port 4174).
- Scanner `builtin`, storage lokal, mailer file.
- Worker **tidak** dijalankan terhadap database uji saat `cargo test` untuk
  menghindari klaim outbox oleh proses lain.
- Stack Compose (`compose.yaml`, proyek `keepsafe`): PostgreSQL 18, ClamAV
  (`clamav/clamav:stable`), API, worker, web, Caddy di `http://localhost:8088`;
  scanner ClamAV sungguhan, storage lokal, mailer file ke volume `mail-data`.

## 3. Perintah verifikasi

```bash
# Rust
cd backend
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
TEST_DATABASE_URL=postgres://keepsafe:keepsafe@127.0.0.1:55432/keepsafe \
  cargo test --workspace

# Opsional — adapter S3 terhadap MinIO lokal (bucket privat "keepsafe-test")
TEST_S3_ENDPOINT=http://127.0.0.1:19000 TEST_S3_BUCKET=keepsafe-test \
TEST_S3_ACCESS_KEY_ID=keepsafe TEST_S3_SECRET_ACCESS_KEY=keepsafe-secret \
TEST_S3_REGION=us-east-1 \
  cargo test -p keepsafe-infra s3_storage_roundtrip -- --nocapture

# Frontend
cd ../frontend
npm ci
npm run check
npm test
npm run build
# E2E Playwright terhadap stack Compose yang sudah berjalan (Edge lokal;
# di CI/Ubuntu: E2E_CHANNEL=chromium + `npx playwright install chromium`)
npm run test:e2e

# Kontrak API, latihan restore, dan smoke terhadap stack Compose
node scripts/check-openapi.mjs
node scripts/restore-drill.mjs
BASE_URL=http://localhost:8088 ORIGIN=http://localhost:8088 MAIL_DIR=<salinan .eml> \
  node scripts/smoke.mjs

# Deploy (sintaks)
docker compose -f compose.yaml config --quiet
docker compose -f infra/deploy/compose.prod.yaml config --quiet
```

## 4. Hasil yang tercatat

| Pemeriksaan | Hasil |
|---|---|
| `cargo fmt --all -- --check` | Bersih |
| `cargo clippy --workspace --all-targets -- -D warnings` | Bersih (0 warning) |
| `cargo test --workspace` (22 Des 2026) | **61 lulus, 0 gagal** — domain 21, application 6, infra 19, API lib 6, integrasi API 9 (termasuk kata sandi bocor/HIBP dan upgrade dari skema 0001) |
| Perbaikan audit (23 Des 2026) | `cargo test --workspace` **64 lulus**, vitest 22 lulus, smoke 96/96, Playwright 39/39. API, worker, dan web dijalankan langsung di host di belakang Caddy; image Docker dan gladi produksi **belum** diulang |
| Integrasi `postgres_rate_limiter_enforces_limit_under_concurrency` | **Lulus** — 40 panggilan `PostgresRateLimiter::check` serentak dengan batas 5 → `allowed=5`, `denied=35`, `Retry-After` 1–900 dtk, selesai 1,33 dtk (rata-rata ~33 ms per panggilan; build *debug*, pool 20, PostgreSQL lokal di container). Ini uji kebenaran konkurensi, **bukan** uji beban/throughput produksi |
| Integrasi `scanner_outage_fails_closed_and_never_serves_the_file` | **Lulus** — `SCANNER_MODE=clamav` diarahkan ke `127.0.0.1:1` (tak terjangkau): unggah PDF diterima `202 scanning`, worker mengulang lalu dead-letter, berkas menjadi `failed`/`scan_unavailable`, unduhan `409 file_not_available`, tidak ada objek `clean/` |
| `node scripts/check-openapi.mjs` | **Lulus** — 40 operasi di 28 path pada `docs/openapi.yaml` cocok dengan 40 operasi router Axum (`OpenAPI contract OK`) |
| Playwright E2E (`npm run test:e2e`) terhadap stack Compose terpisah, 23 Des 2026 | **36/36 lulus** — 12 skenario di Edge, Firefox, dan WebKit: 9 skenario publik, audit axe WCAG 2.x A/AA halaman publik, dan satu alur penuh (daftar, verifikasi, garansi, pengingat, unggah+pindai+unduh, ekspor ZIP, hapus akun) dengan axe di tiap halaman, mode terang dan gelap |
| `node scripts/restore-drill.mjs` (22 Des 2026, stack Compose lokal) | **Lulus** — run pertama: `pg_dump -Fc` 51.606 byte, 16 tabel / 113 baris, 2 objek, 15,4 dtk; run ulang setelah rebuild image + smoke: dump 55.777 byte, 16 tabel / 182 baris, 4 objek, 14,8 dtk. Keduanya 0 selisih baris & manifes SHA-256 identik; database & volume sementara dibersihkan. **Bukan** bukti backup penyedia/PITR/off-site |
| Validasi YAML workflow CI (`ci.yml`, `nightly.yml`, `codeql.yml`) dengan PyYAML | Valid — `ci.yml` 7 job (termasuk `contract`), `nightly.yml` 1 job (compose + smoke + restore drill + Playwright), `codeql.yml` 1 job (javascript-typescript; SHA action dipin). **Belum dieksekusi di GitHub Actions** |
| `cargo test -p keepsafe-infra s3_storage_roundtrip` dengan `TEST_S3_*` ke MinIO lokal (`bitnamilegacy/minio`, `http://127.0.0.1:19000`) | **Lulus** — put/get/list/delete idempoten pada bucket privat, prefix `clean/` tidak membocorkan `quarantine/`, GET objek & listing tanpa kredensial ditolak (401/403/404), bucket salah → error (fail-closed). Tanpa env `TEST_S3_*` uji ini mencetak `SKIP` dan lulus |
| Unit `mail::tests` (Resend) | **3 lulus** terhadap server HTTP tiruan lokal: POST `/emails` + bearer + payload JSON benar; status non-2xx menjadi galat tanpa membocorkan body penyedia; endpoint tak terjangkau → galat |
| Integrasi `postgres_rate_limit_is_shared_across_api_instances` | **Lulus** — dua instance API dengan `RATE_LIMIT_DRIVER=postgres`: dua percobaan gagal di instance A membuat percobaan ketiga di instance B dijawab `429 rate_limited` + `Retry-After` 1–900 dtk; hanya hash 64-hex yang tersimpan (email mentah tidak ada di tabel); akun lain tidak terpengaruh |
| Integrasi `retention_job_prunes_aged_rows_and_keeps_active_ones` | **Lulus** — sesi, token, idempotency key, outbox (selesai/dead), audit, metadata ekspor, permintaan penghapusan, dan bucket rate limit yang melewati jendela retensi dihapus; baris aktif/terbuka/terbaru tetap |
| `npm audit` (penuh) | 0 kerentanan setelah upgrade SvelteKit 3.6.0 + adapter-node 6 + Vite 8 + TypeScript 6 (22 Des 2026) |
| `npm run check` | **0 error, 0 warning** |
| `npm test` | **21 lulus** di 3 berkas (`format.test.ts`, `labels.test.ts`, `upload.test.ts`) |
| `npm run build` | Berhasil (adapter-node) |
| `node build` pada :4174 | 200; CSP dengan nonce; tanpa `Access-Control-Allow-Origin`; `X-Frame-Options: DENY`; `Cache-Control: private, no-store` |
| Smoke HTTP end-to-end | **96/96 pemeriksaan lulus** |
| Smoke peramban (Edge) | Landing, register, login, verifikasi, barang, garansi, unggah PDF, dokumen, pengingat, keamanan, privasi, dasbor: terhidrasi, **0 galat konsol**, 0 pelanggaran CSP |
| `docker compose config` (lokal & produksi) | Sintaks valid |
| `docker compose up --build` (21 Des 2026; api/worker di-build ulang 22 Des) | Ketiga image ter-build (api, worker, web); 6 layanan `Up`/`healthy`; `GET /` → 200; `GET /api/v1/health/ready` → `ready` |
| `node scripts/smoke.mjs` terhadap stack Compose (`BASE_URL=http://localhost:8088`) | **96/96 pemeriksaan lulus**; unggahan PDF → `available` dan EICAR dalam PDF → `rejected`/`malware_detected` melalui daemon ClamAV sungguhan |
| Smoke ulang terhadap stack Compose dengan image baru (`RATE_LIMIT_DRIVER=postgres`, migrasi `0002`) | **96/96 pemeriksaan lulus** (21 Des 2026); tabel `rate_limit_buckets` terisi 8 scope, semua kunci 64-hex tanpa email mentah |
| Smoke ulang setelah rebuild image api/worker (perbaikan `prune_stale` rate limiter, 22 Des 2026) | **96/96 pemeriksaan lulus**; tabel `rate_limit_buckets` berisi bucket untuk 8 scope unik, semua `bucket_key` 64-hex, 0 kunci non-hex; worker berjalan tanpa galat |
| `node scripts/fault-drill.mjs` (stack Compose terpisah, 22 Des 2026) | **16/16 lulus**. Run pertama menemukan dua cacat yang lalu diperbaiki: readiness tetap 200 saat storage lokal tak terbaca, dan worker mengabaikan SIGTERM (exit 137) |
| `node scripts/load.mjs` (10 dtk per fase, satu mesin, 22 Des 2026) | Baca saja 1.237 rps (p95 11 ms); banjir login 50 klien 1.084 rps `429` (p95 127 ms); keduanya: baca 170 rps (p50 42 ms, p95 85 ms). Sebelum perbaikan: baca saat banjir 18 rps (p50 543 ms) dan 10/10 koneksi pool aktif, karena setiap penolakan mengantre pada kunci baris yang sama |
| `bash scripts/prod-rehearsal.sh` (22 Des 2026) | **96/96 lulus** lewat HTTPS dengan `compose.prod.yaml`, `APP_ENV=production`, S3 versitygw, Resend tiruan |
| HIBP asli (`HIBP_ENABLED=true`) | Pendaftaran dengan kata sandi bocor ditolak `422` pada field `password` |
| Upgrade skema 0001 → terbaru dengan data | **Lulus** — login dan data lama terbaca lewat API; migrasi ulang tidak mengubah apa pun |
| `gitleaks dir` (build lokal gitleaks v8, salinan sumber 148 berkas tanpa artefak build/`node_modules`/`target`/`test-results`/`.env`) | **0 temuan** (`no leaks found`, ~1,11 MB dipindai, 588 ms; 22 Des 2026). Belum dijalankan lewat GitHub Actions |

Semua baris di atas berasal dari run nyata, kecuali yang ditandai belum
dieksekusi di GitHub Actions. Catatan bug yang ditemukan saat menjalankan
suite penuh paralel: `PostgresRateLimiter` semula memicu `prune_stale()` pada
pemeriksaan **pertama** (`fetch_add` mengembalikan 0, dan `0 % 1024 == 0`),
sehingga setiap instance API baru langsung menghapus bucket > 2 jam dan sempat
berlomba dengan uji retensi yang memakai database yang sama. Perbaikan:
`prune_stale()` sekarang berjalan setelah setiap pemeriksaan ke-1024
(`seen > 0 && seen % 1024 == 0`). Setelah perbaikan, `cargo test --workspace`
penuh (paralel) lulus; image `keepsafe-api` dan `keepsafe-worker` di-build ulang
dengan perubahan tersebut, lalu stack Compose dijalankan ulang dan diverifikasi
dengan smoke 96/96 + E2E 8/8 + latihan restore.

### Cakupan suite integrasi API

`backend/apps/api/tests/api/` menjalankan alur nyata terhadap PostgreSQL:

- health & selubung galat; CSRF (tanpa Origin, Origin salah, cross-site,
  `no-cors`);
- registrasi, verifikasi email (token sekali pakai, token baru menggantikan),
  login (kredensial salah, belum verifikasi), sesi;
- matriks IDOR dua akun untuk barang, dokumen, garansi, ekspor, sesi;
- unggah: magic bytes, 413, 415, spoof ekstensi, EICAR dalam PDF valid →
  `rejected`/`malware_detected` dan objek dibersihkan, kuota;
- pemindaian worker, unduhan dengan header `attachment`/`nosniff`/`no-store`;
- garansi: status `expiring_soon`, `days_remaining`, pengingat 30/14/7,
  idempotensi, penjadwalan ulang, penandaan dibaca;
- ekspor: antrean, `export_not_ready`, IDOR, unduhan ZIP, TTL/`410`;
- siklus kata sandi dan pencabutan sesi;
- efek samping hapus barang (garansi/pengingat/dokumen);
- fail-closed worker saat objek karantina hilang (dead-letter → `failed`);
- penghapusan akun: konfirmasi, akses berhenti, pembersihan, status selesai;
- rate limit login (`429` + `Retry-After`) dan bucket bersama PostgreSQL oleh
  dua instance API (`RATE_LIMIT_DRIVER=postgres`, hanya hash tersimpan);
- konkurensi rate limiter PostgreSQL: 40 pemeriksaan serentak dengan batas 5 →
  tepat 5 diizinkan, 35 ditolak, `Retry-After` valid;
- scanner tak tersedia (`SCANNER_MODE=clamav` ke alamat mati): unggahan tidak
  pernah menjadi `available`, worker melakukan retry + dead-letter menjadi
  `failed`/`scan_unavailable`, unduhan ditolak `409`, tidak ada objek `clean/`;
- tugas retensi (`worker::run_retention`): menghapus baris yang melewati jendela
  retensi dan mempertahankan baris aktif/terbuka/terbaru untuk semua tabel
  berjadwal (sesi, token, idempotency key, outbox, audit, metadata ekspor,
  permintaan penghapusan, bucket rate limit).

## 5. Pemetaan skenario wajib PRD

| ID | Status | Bukti/catatan |
|---|---|---|
| QA-01 IDOR dokumen | ✅ | Uji integrasi dua akun + smoke API/SSR |
| QA-02 Tautan garansi lintas akun | ✅ | Uji integrasi (dokumen/garansi milik akun lain → 404) |
| QA-03 Replay cookie setelah logout | ✅ | Uji integrasi sesi + smoke |
| QA-04 PDF berekstensi lain/isi tidak cocok | ✅ | Uji 415 + spoof ekstensi |
| QA-05 Scanner tidak tersedia | ✅ | Uji `scanner_outage_fails_closed_and_never_serves_the_file`: retry → dead-letter → `failed`/`scan_unavailable`, unduhan `409`, tidak ada objek `clean/` |
| QA-06 Hapus saat pemindaian | 🟡 | Jalur status dijaga; uji balapan waktu nyata belum diformalkan |
| QA-07 Dua job pengingat serentak | 🟡 | `SKIP LOCKED` + unique constraint; uji konkurensi eksplisit belum |
| QA-08 Reset saat sesi lain aktif | ✅ | Uji integrasi mencabut semua sesi |
| QA-09 Akhir bulan/tahun kabisat | ✅ | Unit domain tanggal & pengingat |
| QA-10 Bucket anonim | ⬜ | Perlu uji cloud nyata (tidak ada bucket di lingkungan ini) |
| QA-11 DB/objek tidak sinkron | 🟡 | Latihan restore lokal lulus (DB + volume storage, hitungan & SHA-256 identik); skenario mismatch DB/objek dan restore penyedia/PITR belum |
| QA-12 Ekspor setelah logout/hapus akun | ✅ | Uji integrasi IDOR/ekspor + penghapusan akun |
| QA-13 HTML/script di judul/nama | 🟡 | Escaping Svelte + CSP; uji payload khusus belum diformalkan |
| QA-14 Unggah 15 MiB + 1 byte | ✅ | Uji 413/415 |
| QA-15 Worker hapus gagal storage 5xx | 🟡 | Retry/backoff ada; simulasi 5xx end-to-end belum |

Legenda: ✅ diuji dan lulus; 🟡 sebagian/implisit; ⬜ belum.

## 6. Smoke HTTP dan peramban

- Skrip smoke HTTP (Node `fetch`, tanpa dependensi) menjalankan 96
  pemeriksaan terhadap `http://localhost:4173` dengan API/worker nyata:
  halaman publik & header, gerbang `/app`, form action, open redirect,
  verifikasi/replay, barang+garansi, reservasi/idempotensi/unggah/spoof,
  EICAR, unduhan, pengingat, ekspor, IDOR API+SSR, CSRF, ubah sandi, logout.
- Skrip tersedia di [`scripts/smoke.mjs`](../scripts/smoke.mjs). Verifikasi ulang:
  `node scripts/smoke.mjs` (variabel `BASE_URL`, `ORIGIN`, `MAIL_DIR` dapat
  di-override; default `http://localhost:4173` dan `var/mail`).
- **Dijalankan ulang terhadap stack Compose** pada 21 Des 2026 dengan
  `BASE_URL=http://localhost:8088` dan `MAIL_DIR` berisi salinan `.eml` dari
  volume `keepsafe_mail-data`: **96/96 lulus**. Pemeriksaan unggah/EICAR
  melewati ClamAV sungguhan (`SCANNER_MODE=clamav`). Skrip kini menunggu berkas
  email hingga 20 detik (polling) agar tidak bergantung pada kecepatan worker.
- Saat menjalankan pertama kali, dua masalah Compose ditemukan dan diperbaiki:
  (1) volume PostgreSQL 18 harus dipasang di `/var/lib/postgresql`, bukan
  `/var/lib/postgresql/data`; (2) direktori `/data/storage` dan `/data/mail`
  harus dimiliki uid `10001` di image agar volume bernama dapat ditulis proses
  non-root. Keduanya sudah dikoreksi di `compose.yaml` dan Dockerfile.
- Smoke peramban dilakukan manual dengan Edge melalui alat browser: form
  register/login, verifikasi email dari file `.eml`, pembuatan barang,
  penambahan garansi, unggah PDF via XHR, kunjungan semua halaman privat,
  penandaan pengingat. Tidak ada galat konsol dan tidak ada pelanggaran CSP.

- **E2E Playwright** (`frontend/e2e/public.spec.ts`, 22 Des 2026): 8 tes
  lulus (14,0 dtk setelah rebuild image; 21,3 dtk pada run pertama) terhadap
  stack Compose `http://localhost:8088` memakai Edge
  lokal (`channel: 'msedge'`, tanpa mengunduh browser). Cakupan: landing
  terhidrasi + header keamanan + 0 galat konsol/CSP + tidak overflow di 390 px;
  halaman hukum; form login/daftar/lupa sandi + tautan hukum; validasi
  konfirmasi kata sandi; pesan galat login generik; redirect `/app/*` ke login
  dengan `next` dipertahankan; halaman 404. Jalankan: `cd frontend && npm run
  test:e2e` (override `E2E_BASE_URL`, `E2E_CHANNEL`). Hasil di atas dari
  versi lama; spec kini berisi 11 skenario di tiga peramban (lihat §4).
- **Latihan restore** (`scripts/restore-drill.mjs`, 22 Des 2026, stack Compose
  lokal): run pertama `pg_dump -Fc` 51.606 byte → 16 tabel / 113 baris + 2
  objek, 15,4 dtk; run ulang setelah rebuild image + smoke: dump 55.777 byte →
  16 tabel / 182 baris + 4 objek, 14,8 dtk. Database sementara
  (`keepsafe_restore_drill_<acak>`) dan volume sementara
  (`keepsafe_storage_restore_<acak>`) selalu dibersihkan; 0 selisih hitungan
  baris dan manifes SHA-256 identik pada kedua run. Ini membuktikan langkah
  dump/restore dasar bekerja di lingkungan lokal, **bukan** backup penyedia,
  PITR, off-site, atau RPO/RTO. Laporan JSON tersimpan di `BACKUP_DIR`
  (default `%TEMP%\keepsafe-restore-drill`).
- **Kontrak OpenAPI** (`scripts/check-openapi.mjs`): membandingkan path +
  metode di `docs/openapi.yaml` dengan panggilan `.route(` di
  `backend/apps/api/src/lib.rs`; hasil 22 Des 2026: 40 operasi di 28 path cocok. Skrip
  juga memastikan setiap operasi punya blok `responses`. Belum memvalidasi
  skema request/response terhadap implementasi.

## 7. Kriteria masuk/keluar

**Masuk:** perubahan memiliki test yang relevan; migrasi diuji dari database
kosong; tidak ada rahasia di kode.

**Keluar (untuk rilis):** fmt/clippy/test/build lulus; tidak ada regresi
keamanan; smoke alur utama lulus; dokumentasi/OpenAPI diperbarui; tidak ada
temuan critical/high yang belum dimitigasi.

## 8. Kesenjangan dan rencana

| Kesenjangan | Dampak | Rencana |
|---|---|---|
| Workflow versi baru belum dieksekusi di GitHub Actions | Gitleaks, cargo/npm audit, build image, Trivy, SBOM, kontrak OpenAPI, dan SHA pin hijau untuk commit `20384cd` (22 Des 2026); perubahan setelahnya (nightly tiga peramban, gangguan, beban, gladi; `release.yml`) baru YAML valid + perintah lokalnya | Push ke repositori GitHub dan pastikan semua job hijau; siapkan `GITLEAKS_LICENSE` bila organisasi |
| Nightly (smoke Compose + restore drill + E2E) belum pernah berjalan di GitHub | Workflow `nightly.yml` sudah ditulis dan valid YAML; jalur manualnya lulus lokal | Aktifkan workflow di repo GitHub; sediakan Chromium untuk job E2E |
| SAST/DAST | `.github/workflows/codeql.yml` (javascript-typescript, `security-extended`, SHA dipin) hijau untuk commit `20384cd`; backend Rust tidak dianalisis CodeQL; ZAP baseline (pasif) sudah ditulis di `nightly.yml` tetapi belum pernah dijalankan | Jalankan CodeQL di GitHub, evaluasi dukungan Rust, DAST terhadap staging |
| Beban baru diukur di satu mesin lokal | Angkanya membandingkan fase, bukan kapasitas produksi; SLO belum ditetapkan | Ulangi `scripts/load.mjs` di staging, tetapkan SLO |
| Belum ada uji layanan terkelola nyata (S3 cloud, Resend API, ClamAV terkelola) | Integrasi produksi belum terbukti | Staging dengan layanan nyata; adapter S3 sudah lulus uji MinIO lokal dan Resend lulus uji server tiruan lokal |
| Latihan restore lokal lulus, tetapi backup produksi belum | Latihan 22 Des memakai `pg_dump` + salin volume lokal di container yang sama; tidak membuktikan backup penyedia, PITR, off-site, enkripsi, atau RPO ≤24 jam/RTO ≤8 jam | Siapkan backup terkelola + PITR, latih restore ke lingkungan terpisah, ukur RPO/RTO, ulangi per kuartal |
| Belum ada uji keyboard/screen reader manual | axe hanya menangkap pelanggaran yang bisa diperiksa mesin | Audit manual |
| Contract test hanya path+metode | Skrip lokal + job `contract` ada, tetapi belum berjalan di GitHub dan tidak memvalidasi skema payload | Jalankan di CI; tambahkan validasi skema request/response |
| Belum ada uji konkurensi pengingat/scan | Balapan halus; konkurensi baru diuji untuk rate limiter PostgreSQL | Test dengan dua worker paralel |
| Retensi log aplikasi | Tabel DB sudah dibersihkan worker; log aplikasi belum | Konfigurasi retensi di penyedia log |
