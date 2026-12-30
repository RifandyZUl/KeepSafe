# Deployment dan konfigurasi

Dokumen ini adalah acuan konfigurasi. Untuk memasang di server sendiri, ikuti
[server.md](server.md). Susunan servernya sudah digladi lokal, tetapi **belum diuji
terhadap layanan cloud nyata** — lihat [release-gates.md](release-gates.md).

## 1. Topologi

```
Internet ──HTTPS──▶ Caddy (TLS, batas body 16 MiB, header keamanan)
                       ├── /api/v1/*  → keepsafe-api:8080   (path dipertahankan)
                       └── /*         → keepsafe-web:3000   (SvelteKit adapter-node)

keepsafe-api  ──▶ PostgreSQL (metadata, outbox, audit)
              ──▶ Object storage privat (quarantine/, clean/, exports/)
              ──▶ ClamAV (TCP) / Resend (HTTPS)
keepsafe-worker ──▶ PostgreSQL, storage, ClamAV, Resend
```

Satu origin publik adalah persyaratan keamanan, bukan preferensi. Jangan
mengekspos API langsung ke internet atau memanggilnya dari origin lain.

## 2. Lingkungan

| Lingkungan | Tujuan | Data | Catatan |
|---|---|---|---|
| `development` | Pengembangan lokal | Data uji | `builtin` scanner, storage lokal, mailer file |
| `test` | CI/integrasi | Data uji sementara | PostgreSQL container; migrasi dijalankan saat start |
| `production` | Beta/privat/publik | Data nyata | Validasi fail-closed; HTTPS; S3; ClamAV; Resend |

## 3. Variabel lingkungan

### API dan worker

| Variabel | Wajib | Default | Keterangan |
|---|---|---|---|
| `APP_ENV` | ya | `development` | `development` \| `test` \| `production` |
| `DATABASE_URL` | ya | — | URL PostgreSQL. Produksi menolak host lokal. |
| `BIND_ADDR` | tidak | `127.0.0.1:8080` | Alamat dengar API |
| `PUBLIC_BASE_URL` | ya | `http://localhost:5173` | Origin publik tunggal (HTTPS di produksi) |
| `COOKIE_SECURE` | tidak | `true` di produksi | Wajib `true` di produksi |
| `COOKIE_NAME` | tidak | `__Host-keepsafe_session` di produksi | Wajib berawalan `__Host-` di produksi |
| `SESSION_IDLE_MINUTES` | tidak | `30` | Batas idle |
| `SESSION_ABSOLUTE_HOURS` | tidak | `24` | Umur absolut sesi |
| `UPLOAD_MAX_BYTES` | tidak | `15728640` | Maksimum 15 MiB; nilai lebih besar di-clamp |
| `STORAGE_QUOTA_BYTES` | tidak | `1073741824` | Kuota per akun (1 GiB) |
| `EXPORT_TTL_HOURS` | tidak | `1` | Umur ZIP ekspor |
| `ALLOW_REGISTRATION` | tidak | `false` | `true` membuka pendaftaran bebas. Tanpa itu akun dibuat lewat `keepsafe-api invite <email>` |
| `ALERT_EMAIL` | tidak | kosong | Penerima peringatan masalah dari worker, paling banyak sekali sehari |
| `MAX_LOGIN_ATTEMPTS_PER_EMAIL` | tidak | `10` | Per 15 menit |
| `MAX_LOGIN_ATTEMPTS_PER_IP` | tidak | `30` | Per 15 menit |
| `TRUST_PROXY_HOPS` | tidak | `0` | Jumlah proxy tepercaya untuk `X-Forwarded-For` (0 = abaikan; di belakang Caddy = 1) |
| `RUN_MIGRATIONS` | tidak | `false` | Jalankan migrasi saat start (satu proses saja) |
| `MIGRATIONS_DIR` | tidak | `./migrations` lalu path crate | Lokasi migrasi |
| `DB_MAX_CONNECTIONS` | tidak | `10` | Ukuran pool SQLx |
| `STORAGE_DRIVER` | tidak | `local` | `local` \| `s3` (produksi wajib `s3`) |
| `STORAGE_LOCAL_PATH` | tidak | `./var/storage` | Untuk driver lokal |
| `S3_BUCKET` | jika s3 | — | Bucket privat |
| `S3_REGION` | jika s3 | — | Region |
| `S3_ENDPOINT` | tidak | — | Untuk penyedia S3-compatible non-AWS |
| `S3_ACCESS_KEY_ID` / `S3_SECRET_ACCESS_KEY` | jika s3 | — | Kredensial ber-scope minimum |
| `S3_FORCE_PATH_STYLE` | tidak | `false` | Untuk penyedia yang memerlukan path style |
| `SCANNER_MODE` | tidak | `builtin` | `builtin` (dev) \| `clamav` (produksi wajib) |
| `CLAMAV_ADDR` | jika clamav | `127.0.0.1:3310` | Alamat daemon |
| `MAIL_DRIVER` | tidak | `file` | `file` (dev) \| `resend` (produksi wajib) |
| `MAIL_FILE_DIR` | tidak | `./var/mail` | Untuk driver file |
| `RESEND_API_KEY` | jika resend | — | Kunci API |
| `MAIL_FROM` | jika resend | — | Pengirim terverifikasi |
| `RESEND_BASE_URL` | tidak | `https://api.resend.com` | Dapat diganti untuk pengujian |
| `HIBP_ENABLED` | tidak | `true` di produksi, `false` selain itu | Tolak kata sandi bocor lewat Have I Been Pwned (hanya 5 karakter pertama hash SHA-1 yang dikirim). Butuh egress HTTPS; bila gagal (batas 3 dtk) pemeriksaan dilewati dan dicatat di log |
| `HIBP_BASE_URL` | tidak | `https://api.pwnedpasswords.com` | Dapat diganti untuk pengujian |
| `RATE_LIMIT_DRIVER` | tidak | `memory` | `memory` (per proses; dev/single-instance) \| `postgres` (dibagi semua instance API lewat tabel `rate_limit_buckets`; **wajib di produksi**) |
| `AUDIT_RETENTION_DAYS` | tidak | `90` | Umur maksimum `audit_events`; tugas retensi worker (7–3650) |
| `EXPORT_METADATA_RETENTION_DAYS` | tidak | `90` | Umur metadata ekspor terminal; tugas retensi worker (7–3650) |
| `DELETION_REQUEST_RETENTION_DAYS` | tidak | `365` | Umur permintaan penghapusan akun terminal; tugas retensi worker (7–3650) |
| `WORKER_POLL_SECONDS` | tidak | `2` | Interval polling outbox |
| `WORKER_RECONCILE_EVERY` | tidak | `15` | Interval rekonsiliasi (jumlah putaran worker) |

### Web (adapter-node)

| Variabel | Wajib | Keterangan |
|---|---|---|
| `ORIGIN` | ya di produksi | **Harus sama persis** dengan origin publik (`PUBLIC_BASE_URL`), termasuk skema dan port |
| `PUBLIC_BASE_URL` | ya | Dipakai sebagai fallback `Origin` saat SSR memanggil API |
| `API_INTERNAL_URL` | ya | URL API dari sisi server, mis. `http://api:8080/api/v1` |
| `CONTACT_EMAIL` | ya di produksi | Ditampilkan di halaman legal dan bagian bawah situs |
| `HOST` | tidak | `0.0.0.0` di container |
| `PORT` | tidak | `3000` |

### Validasi produksi (fail-closed)

`APP_ENV=production` membuat API/worker menolak start bila:

- `COOKIE_SECURE` bukan `true` atau `COOKIE_NAME` tidak berawalan `__Host-`;
- `PUBLIC_BASE_URL` bukan HTTPS;
- `STORAGE_DRIVER` bukan `s3`;
- `SCANNER_MODE` bukan `clamav`;
- `MAIL_DRIVER` bukan `resend`;
- `RATE_LIMIT_DRIVER` bukan `postgres`;
- host database lokal (`localhost`, `127.0.0.1`, `::1`).

## 4. Menjalankan lokal

### Opsi A — Docker Compose

```bash
docker compose up --build
# http://localhost:8088 (ubah KEEPSAFE_PORT bila perlu)
```

Stack: PostgreSQL 18, ClamAV, API, worker, web, Caddy. Start pertama ClamAV
mengunduh basis data tanda tangan (beberapa menit); unggahan tetap `scanning`
sampai siap. Email ditulis ke volume `mail-data` sebagai `.eml`.

> **Status (21 Des 2026):** stack lokal ini sudah di-build dan dijalankan;
> keenam layanan sehat dan smoke 96/96 lulus terhadap `http://localhost:8088`,
> termasuk pemindaian PDF dan penolakan EICAR oleh daemon ClamAV sungguhan.
> Ini **bukan** bukti untuk kerangka produksi: `infra/deploy/compose.prod.yaml`
> baru digladi dengan pengganti lokal (`bash scripts/prod-rehearsal.sh`, butuh
> port 80/443), belum terhadap S3, Resend, dan database terkelola nyata.
>
> Catatan operasional yang ditemukan saat menjalankan pertama kali:
>
> - Image `postgres:18-alpine` menuntut volume dipasang di
>   `/var/lib/postgresql` (bukan `/var/lib/postgresql/data`). Jika volume lama
>   dari percobaan sebelumnya masih ada: `docker compose down && docker volume
>   rm keepsafe_pgdata`, lalu jalankan lagi.
> - Container berjalan sebagai uid `10001`. Dockerfile membuat
>   `/data/storage` dan `/data/mail` milik uid tersebut agar volume bernama
>   dapat ditulis. Jika volume dibuat oleh image lama, hapus volume
>   `keepsafe_storage-data` dan `keepsafe_mail-data` sekali, lalu `docker
>   compose up -d`.
> - Build Rust pertama memakan ~15–20 menit per image karena dependensi
>   dikompilasi di dalam builder. Setelah itu build ulang tahap runner memakai
>   cache dan hanya beberapa detik.
> - Stack lokal menjalankan `RATE_LIMIT_DRIVER=postgres` secara default sehingga
>   jalur rate limiter bersama ikut teruji; worker menjalankan tugas retensi saat
>   start lalu setiap 6 jam (log `retention`).

### Opsi B — proses manual

1. PostgreSQL:

   ```bash
   docker run --name keepsafe-pg -e POSTGRES_USER=keepsafe \
     -e POSTGRES_PASSWORD=keepsafe -e POSTGRES_DB=keepsafe \
     -p 55432:5432 -d postgres:18-alpine
   ```

2. Salin `.env.example` → `.env`, sesuaikan (`DATABASE_URL`,
   `PUBLIC_BASE_URL=http://localhost:5173`, `SCANNER_MODE=builtin`,
   `STORAGE_DRIVER=local`, `MAIL_DRIVER=file`, `RUN_MIGRATIONS=true` pada satu
   proses).
3. API (dari `backend/`): `cargo run -p keepsafe-api`
4. Worker (dari `backend/`): `cargo run -p keepsafe-worker`
5. Web:

   ```bash
   cd frontend
   npm ci
   npm run dev     # http://localhost:5173, proxy /api/v1 ke 127.0.0.1:8080
   ```

Untuk build produksi frontend: `npm run build`, lalu `node build` dengan
`ORIGIN`, `PUBLIC_BASE_URL`, `API_INTERNAL_URL` yang konsisten. `npm run preview`
hanya untuk pemeriksaan lokal (middleware preview menambahkan header CORS
longgar; jangan dipakai di produksi).

## 5. Build dan rilis

### Artefak

- `backend/Dockerfile` (target `api` dan `worker`) dan `frontend/Dockerfile` —
  multi-stage, runtime non-root.
- Binary Rust release (dari `backend/`): `cargo build --release -p keepsafe-api -p keepsafe-worker`.
- Web: `npm ci && npm run build` menghasilkan `build/` untuk adapter-node.

### Urutan deploy yang disarankan

1. **Backup** database dan verifikasi restore tersedia.
2. **Migrasi** dijalankan sekali (proses rilis terpisah atau satu instance API
   dengan `RUN_MIGRATIONS=true`). Worker harus `RUN_MIGRATIONS=false`.
3. Deploy API baru, cek `/health/live` dan `/health/ready`.
4. Deploy worker baru.
5. Deploy web baru, cek halaman publik, login, dan tombol Keluar. Bila
   `Caddyfile` berubah, mulai ulang Caddy; `up -d` saja tidak memuat ulang berkas itu.
6. Uji sintetis: register/login akun uji, unggah PDF uji, unduh, ekspor.
7. Aktifkan trafik.

### Rollback

- Kembalikan image ke digest sebelumnya; jangan mengandalkan rollback migrasi
  otomatis yang dapat menghapus data.
- Migrasi ditulis **expand/contract** (tambahkan dulu, hapus belakangan) agar
  versi lama tetap dapat berjalan selama transisi.
- Setelah rollback: periksa health, antrean outbox, berkas `scanning`/`deleting`
  yang macet, dan jalankan rekonsiliasi.

## 6. Reverse proxy (Caddy)

`infra/deploy/Caddyfile`:

- `handle /api/v1/*` → `reverse_proxy $API_UPSTREAM` dengan path dipertahankan.
- sisanya → `reverse_proxy $WEB_UPSTREAM`.
- `request_body { max_size 16MB }` (sedikit di atas batas 15 MiB agar API yang
  memberikan galat 413 yang jelas).
- Header keamanan untuk web; API juga menambahkan header sendiri.
- TLS otomatis untuk `$SITE_ADDRESS` (produksi: hostname publik).

Pastikan `TRUST_PROXY_HOPS=1` hanya bila tepat satu proxy tepercaya berada di
depan API. Nilai yang salah membuat rate limit berbasis IP dapat dipalsukan atau
semua pengguna terlihat dari IP proxy. Server web meneruskan `X-Forwarded-For` dari
Caddy ke API, jadi port web jangan dibuka langsung ke publik.

Worker membangun ZIP ekspor di direktori sementaranya; sediakan ruang disk kosong
minimal sebesar `STORAGE_QUOTA_BYTES`.

## 7. Penyimpanan objek dan database

- **Bucket privat**, tanpa akses anonim, tanpa situs statis, tanpa presigned
  URL. Blokir akses publik di tingkat bucket policy.
- Kredensial S3 ber-scope hanya ke bucket/prefix yang diperlukan; rotasi
  berkala.
- Aktifkan versioning/lifecycle sesuai kebijakan retensi; **versioning bukan
  pengganti backup** dan bukan penghapusan permanen.
- PostgreSQL terkelola dengan backup otomatis + PITR bila tersedia; uji restore
  minimal sekali sebelum beta, lalu per kuartal.
- Jangan menyimpan rahasia di `.env` yang di-commit atau di image. Gunakan
  secret manager dan suntikkan saat runtime.

## 8. Penskalaan

- **Web/API**: beberapa replika dapat berjalan. Rate limiter memakai adapter
  PostgreSQL (`RATE_LIMIT_DRIVER=postgres`, tabel `rate_limit_buckets`) sehingga
  batas laju dihitung bersama semua instance API; produksi menolak start bila
  driver bukan `postgres`. Setiap bucket hanya menyimpan hash SHA-256
  (`scope` + kunci) dan jendela waktu memakai jam database. Mode `memory` hanya
  untuk dev/single-instance. Bucket yang sudah penuh ditolak lewat pembacaan
  saja, sehingga banjir dari satu sumber tidak menghabiskan pool (ukur dengan
  `scripts/load.mjs`).
- **Worker**: aman dijalankan lebih dari satu; klaim memakai
  `FOR UPDATE SKIP LOCKED`, pengingat memakai `FOR UPDATE OF r SKIP LOCKED`.
  Tugas retensi idempoten sehingga aman bila beberapa worker menjalankannya
  bersamaan.
- **Database**: sesuaikan `DB_MAX_CONNECTIONS` dengan batas koneksi server dan
  jumlah replika.
- **Storage**: S3-compatible sudah mendukung banyak instance; driver lokal hanya
  untuk single-host.

## 9. Operasi rutin

- Cek `/health/ready` dan log error; pantau backlog outbox (`outbox_events`
  dengan `processed_at IS NULL`), berkas `scanning`/`deleting` menua, dan
  `deletion_requests` gagal.
- Jalankan `cargo fmt --check`, `clippy -D warnings`, test, dan build frontend
  di CI untuk setiap perubahan.
- Tinjau advisory dependensi minimal mingguan; patch kritis segera. CI
  menjalankan `cargo audit` (RustSec) dan `npm audit`
  (semua dependensi, memblokir pada high/critical).
- Retensi dijalankan otomatis oleh worker (start + tiap 6 jam): sesi/token/
  idempotency kedaluwarsa, outbox selesai/dead-letter, `audit_events`, metadata
  ekspor & penghapusan terminal, dan bucket rate limit. Pantau log `retention`;
  untuk tabel sangat besar pertimbangkan batch/partisi. Retensi log aplikasi
  tetap mengikuti penyedia log.
- Isi `CONTACT_EMAIL` dan terbitkan kebijakan hukum final sebelum
  publikasi.

## 10. Yang belum ada

- IaC (Terraform/OpenTofu) dan provisioning otomatis.
- Secret manager dan rotasi otomatis.
- Bukti jalan untuk `.github/workflows/release.yml` (push ke GHCR, provenance
  SLSA, SBOM, tanda tangan cosign keyless saat tag `v*`): belum pernah dieksekusi.
- Konfigurasi metrik/alert/dasbor dan on-call.
- Uji integrasi layanan terkelola nyata: S3 adapter sudah diuji terhadap MinIO
  lokal, Resend terhadap server tiruan lokal, ClamAV daemon lokal di Compose;
  belum terhadap cloud/penyedia sebenarnya.
- Latihan restore terhadap backup penyedia/PITR/off-site (latihan lokal satu
  host sudah lulus 22 Des 2026) dan pengukuran beban di staging.
- Review keamanan independen dan peninjauan hukum.
