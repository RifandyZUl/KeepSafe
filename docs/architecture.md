# Arsitektur KeepSafe

Dokumen ini menjelaskan bagaimana sistem disusun, mengapa batas-batasnya ditarik
demikian, dan invariant apa yang dijaga di setiap lapisan. Kontrak HTTP yang
persis ada di [openapi.yaml](openapi.yaml); keputusan penting dicatat sebagai ADR
di [adr/](adr/).

## 1. Tujuan arsitektur

- **Satu origin publik.** Browser hanya mengenal satu origin (reverse proxy).
  `/api/v1/*` diteruskan ke API Rust, path lain ke SvelteKit SSR. Tidak ada CORS,
  tidak ada pemanggilan API lintas origin dari browser.
- **Modular monolith.** Satu repositori Cargo + satu aplikasi web, dipisah oleh
  batas modul yang tegas (domain murni → use case → adapter infrastruktur).
  Alasan: tim kecil, transaksi PostgreSQL lokal, dan jalur migrasi ke layanan
  terpisah tetap terbuka.
- **Fail-closed.** Apa pun yang tidak dapat diverifikasi (jenis berkas,
  pemindaian, sesi, konfigurasi produksi, origin permintaan) ditolak, bukan
  diizinkan.
- **Konsistensi eksplisit antara PostgreSQL dan object storage.** Tidak ada
  transaksi terdistribusi; dipakai *transactional outbox* + state machine +
  rekonsiliasi berkala.

## 2. Diagram komponen

```
                    ┌─────────────────────────────────────────────────────────────┐
  Peramban ──HTTPS──▶  Caddy / edge (TLS, batas body 16 MiB, header keamanan)      │
                    │  /api/v1/*  ─────────────────────▶ keepsafe-api :8080        │
                    │  semua path lain ────────────────▶ keepsafe-web :3000        │
                    └─────────────────────────────────────────────────────────────┘
                                                                  │
   keepsafe-web (SvelteKit + adapter-node)                        │ HTTP internal
     ├─ SSR halaman publik & privat (fetch internal ke API)       │
     ├─ Hook: /app/* → GET /auth/me, gagal = redirect /login      ▼
     └─ Form actions (login/register/reset) + fetch same-origin  keepsafe-api (Axum)
                                                                   ├─ guard: request id, CSRF, header keamanan
                                                                   ├─ extractor: AuthUser, ApiJson, ApiQuery, ClientIp
                                                                   ├─ handler tipis → keepsafe-application
                                                                   └─ adapter: SQLx, Argon2id, storage, scanner, mailer, rate limit
                                                                          │
                    ┌───────────────────────┬─────────────────────────────┼────────────────────────┐
                    ▼                       ▼                             ▼                        ▼
              PostgreSQL            Object storage privat          ClamAV (TCP) / builtin    Resend / file mailer
              (metadata, outbox,    (quarantine/, clean/,         (dev: pemeriksaan          (dev: berkas .eml)
               audit, rate limit*)   exports/; lokal atau S3)       struktur + EICAR)
                    ▲
                    │ FOR UPDATE SKIP LOCKED
   keepsafe-worker ─┴─ outbox (scan, hapus berkas, ekspor, hapus akun, email)
     ├─ deliver_due_reminders
     ├─ run_reconcile / run_logical_maintenance (berkala)
     └─ run_retention (saat start + tiap 6 jam)
```

\* Rate limiter: adapter PostgreSQL bersama (`rate_limit_buckets`, wajib di
produksi) atau in-memory per proses untuk dev/single-instance; lihat §9.

## 3. Struktur workspace dan tanggung jawab

| Lokasi | Jenis | Tanggung jawab | Tidak boleh tahu tentang |
|---|---|---|---|
| `backend/crates/domain` | library murni | Aturan tanpa I/O: validasi email/kata sandi/zona waktu, batas ukuran berkas, deteksi *magic bytes* PDF/JPEG/PNG, sanitasi nama berkas, status garansi & slot pengingat, cursor paginasi | HTTP, SQL, storage |
| `backend/crates/application` | library use case | `auth`, `items`, `documents`, `warranties`, `reminders`, `dashboard`, `privacy`, `worker`; DTO; `AppError`; port (`ObjectStorage`, `Scanner`, `Mailer`, `PasswordHasher`, `RateLimiter`) | Axum, AWS SDK, ClamAV, Resend (hanya lewat port) |
| `backend/crates/infra` | library adapter | `Settings` (env + validasi produksi), PostgreSQL pool & migrasi, Argon2id, rate limiter in-memory & PostgreSQL, storage lokal & S3, scanner builtin & ClamAV, mailer file & Resend, tracing | Route HTTP |
| `backend/apps/api` | binary + library | Router Axum, middleware `guard`, extractor, handler tipis, selubung galat, cookie | Aturan bisnis (mendelegasikan ke `application`) |
| `backend/apps/worker` | binary | Loop polling outbox, pengingat jatuh tempo, rekonsiliasi berkala, retensi berkala; graceful shutdown | HTTP |
| `frontend` | SvelteKit | UI, SSR, form actions, CSP nonce/hash, pengelolaan cookie di sisi server | Akses langsung ke database |
| `backend/migrations/` | SQL | Skema forward-only dengan constraint sebagai garis pertahanan terakhir | — |

Aturan ketergantungan: `backend/apps/* → infra → application → domain`. `domain` tidak
bergantung pada crate workspace lain. `backend/apps/api` tidak pernah menulis SQL.

## 4. Alur permintaan

### 4.1 Halaman publik (SSR)

Landing, `/legal/*`, dan halaman autentikasi dirender SvelteKit. Halaman auth
memakai *form action* server: data dikirim ke API internal, `Set-Cookie` dari API
ditangkap ke `locals.pendingCookies` lalu diteruskan ke browser oleh hook
`handle` di `hooks.server.ts`. Token sesi tidak pernah masuk ke JavaScript klien.

### 4.2 Halaman privat (`/app/*`)

`hooks.server.ts` memanggil `GET /api/v1/auth/me` untuk setiap permintaan
`/app/*` dengan meneruskan cookie. Bila API menjawab selain 2xx — atau tidak
dapat dijangkau — pengguna dialihkan ke `/login?next=<path>` (*fail-closed*).
Nilai `next` hanya dipakai bila berupa path relatif internal (mencegah open
redirect).

### 4.3 Mutasi dari aplikasi

Komponen klien memanggil path relatif `/api/v1/...` dengan
`credentials: 'same-origin'`, sehingga browser otomatis mengirim cookie dan
header `Origin` + Fetch Metadata yang sesuai. Setelah sukses, halaman memanggil
`invalidateAll()` agar data SSR dimuat ulang.

### 4.4 Middleware `guard` (API)

Dijalankan untuk setiap permintaan di bawah `/api/v1`:

1. Membuat request ID acak (disimpan di task-local, dikembalikan di
   `X-Request-Id` dan di selubung galat).
2. Untuk metode tidak aman (`POST`, `PUT`, `PATCH`, `DELETE`): mewajibkan
   `Origin` sama persis dengan `PUBLIC_BASE_URL` (origin `null` ditolak), dan
   bila ada, `Sec-Fetch-Site: same-origin` serta `Sec-Fetch-Mode` bernilai
   `same-origin` atau `cors`. Gagal → `403 csrf_failed`. Dikecualikan: login aplikasi
   mobile (`POST /auth/token`, tidak memasang cookie) dan permintaan `Authorization: Bearer`
   **tanpa** cookie, karena browser tidak pernah menyertakan token itu sendiri.
3. Meneruskan ke router. Badan JSON dibatasi 1 MiB (`DefaultBodyLimit`).
4. Menambahkan header keamanan: `X-Content-Type-Options: nosniff`,
   `X-Frame-Options: DENY`, `Referrer-Policy: no-referrer`, `Cache-Control:
   private, no-store`, CSP `default-src 'none'; frame-ancestors 'none';
   base-uri 'none'; form-action 'none'` (kecuali handler unduhan memasang CSP
   `default-src 'none'; sandbox`), `Permissions-Policy`, `Cross-Origin-Opener-Policy:
   same-origin`, `Cross-Origin-Resource-Policy: same-origin`, dan HSTS bila
   cookie `Secure`.
5. Mencatat satu baris log terstruktur: `request_id`, `method`, `path`, `status`,
   `duration_ms`. Tidak ada query string, badan, email, atau token.

### 4.5 Ekstraktor

- `AuthUser` membaca cookie sesi, memverifikasi hash token di `sessions` (tidak
  dicabut, belum kedaluwarsa absolut, dan aktivitas terakhir belum melewati batas
  idle), memperbarui `last_seen_at`, lalu memuat pengguna aktif. Semua kegagalan
  menjadi `401 unauthorized` yang identik.
- `ApiJson` / `ApiQuery` mengubah kegagalan parsing/validasi menjadi
  `422 validation_error` (atau `400 bad_request` untuk JSON rusak) dengan
  selubung galat yang sama.
- `ClientIp` menghormati `TRUST_PROXY_HOPS`: hanya bila jumlah hop > 0 alamat
  diambil dari `X-Forwarded-For` dari kanan sebanyak hop. Selain itu, atau bila
  isinya lebih sedikit dari jumlah hop, dipakai alamat peer TCP. Alamat IPv6 dihitung per blok /64. Server web meneruskan header itu apa adanya, sehingga formulir
  yang diproses SvelteKit tetap dibatasi per pengunjung.

### 4.6 Penanganan galat

`AppError` di `application` membawa `ErrorKind` (status HTTP), `code`, `message`
aman-pengguna, dan `fields` validasi. `backend/apps/api/src/error.rs` menyerialkannya menjadi
`{ "error": { code, message, request_id, fields? } }`. Galat internal hanya
mencatat detail ke log (`tracing::error!`) dan mengembalikan pesan generik.

## 5. Autentikasi dan sesi

- **Kata sandi**: 15–256 karakter (spasi dihitung), ditolak bila ada di
  blocklist offline, di-hash Argon2id (`argon2` crate, salt acak per hash).
  Verifikasi berjalan di `spawn_blocking` agar tidak memblokir runtime Tokio.
  Email tak dikenal tetap menjalani verifikasi dummy untuk menyamakan waktu.
- **Sesi**: token acak 256-bit (32 byte dari `OsRng`, hex); hanya SHA-256-nya
  yang disimpan di `sessions.token_hash`. Cookie: `Path=/; HttpOnly;
  SameSite=Lax`; di produksi `Secure` dan nama berawalan `__Host-`
  (`__Host-keepsafe_session`, default bila `COOKIE_SECURE=true`).
- **Kedaluwarsa**: idle `SESSION_IDLE_MINUTES` (default 30) diperiksa terhadap
  `last_seen_at`; absolut `SESSION_ABSOLUTE_HOURS` (default 24) disimpan di
  `expires_at`. `Max-Age` cookie mengikuti sisa waktu absolut.
- **Token sekali pakai** (`auth_tokens`): verifikasi email (24 jam) dan reset
  kata sandi (30 menit). Disimpan sebagai hash; dikonsumsi dengan `UPDATE …
  WHERE used_at IS NULL AND expires_at > now() RETURNING`. Verifikasi juga meminta
  kata sandi dari pendaftaran terakhir.
- **Rotasi/revocation**: reset kata sandi mencabut semua sesi; ubah kata sandi
  mencabut semua sesi lain; pengguna dapat mencabut sesi tertentu atau semua
  sesi. Menghapus akun mencabut semuanya.
- **Anti-enumerasi**: register dan lupa kata sandi selalu `202` dengan pesan
  generik, dan akun serta email diproses setelah respons agar waktunya sama; login
  salah selalu `401` yang sama; sesi milik orang lain `404`.

Rincian: [adr/0003-auth-sessions.md](adr/0003-auth-sessions.md).

## 6. Model data dan invariant

Skema ada di `backend/migrations/` (dua migrasi, forward-only).

- **Tipe bisnis**: semua tanggal kalender (`purchased_on`, `start_date`,
  `end_date`, `scheduled_for`) adalah `DATE`. Tidak ada konversi zona waktu
  untuk nilai-nilai ini; "hari ini" diperoleh dari PostgreSQL
  `(now() AT TIME ZONE users.timezone)::date`. Stempel waktu (`created_at`,
  `scan_at`, dll.) adalah `TIMESTAMPTZ` dalam UTC. `items.price` adalah
  `NUMERIC(15,2)` dan keluar-masuk API sebagai string.
- **Kepemilikan ganda (denormalisasi yang disengaja)**: hampir semua tabel
  menyimpan `owner_user_id`, termasuk tabel anak (`reminders`,
  `warranty_documents`, `file_objects`, `export_requests`,
  `deletion_requests`). Kunci asing komposit `(…, owner_user_id)` memaksa
  kepemilikan yang sama di tingkat database, dan setiap kueri menyaring
  `owner_user_id = $pengguna`.
- **Soft delete**: `items`, `documents`, `warranties`, `file_objects` memakai
  `deleted_at`. Semua kueri baca menyaring `deleted_at IS NULL`; setelah
  dihapus, sumber daya langsung `404`.
- **Status berkas** (`file_objects.status`):
  `pending_upload → scanning → available | rejected | failed`, dan
  `* → deleting → deleted`. Nilai `quarantined` ada di constraint untuk
  kompatibilitas tetapi tidak dipakai alur saat ini (objek ditulis ke
  `quarantine/{file_id}` lalu baris langsung `scanning`).
- **Idempotensi unggah**: tabel `idempotency_keys` (kunci, pengguna, endpoint,
  hash permintaan, respons, kedaluwarsa 24 jam) mencegah dua reservasi ganda
  dengan `Idempotency-Key` yang sama.
- **Outbox**: `outbox_events` menyimpan `aggregate_type`, `aggregate_id`,
  `event_type`, `payload` JSONB, `attempts`, `max_attempts`, `available_at`,
  `locked_until`, `processed_at`, `dead_at`, `last_error`.
- **Audit**: `audit_events` mencatat `occurred_at`, pelaku (bila ada), aksi
  (mis. `document.upload_rejected`, `privacy.account_deletion_requested`),
  jenis/ID agregat, `request_id`, dan `outcome` (`success`/`denied`/`failure`).
  Tidak pernah memuat isi berkas, kata sandi, token, atau nama berkas asli.
- **Pengingat**: unik pada `(warranty_id, offset_days, scheduled_for)`.

## 7. Siklus hidup berkas (state machine)

Rincian lengkap: [adr/0002-storage-state-machine.md](adr/0002-storage-state-machine.md).

```
POST /documents (Idempotency-Key)
        │  tx: dokumen + file_objects(pending_upload, object_key=clean/{id},
        │      quarantine_key=quarantine/{id})
        ▼
   pending_upload ──PUT /content (magic bytes valid)──▶ scanning ──worker──▶ available
        │                                                  │
        │ PUT ditolak 415                                  ├─▶ rejected  (malware_detected / content_invalid)
        ▼                                                  └─▶ failed    (scan_unavailable setelah retry habis /
   rejected (content_type_unsupported)                                    objek hilang / macet tanpa job)
        │
        └─ PUT ulang hanya dari pending_upload atau failed

DELETE dokumen/akun  ──▶ deleting ──worker (hapus clean/ + quarantine/)──▶ deleted
```

Poin penting:

- Area `quarantine/` hanya untuk berkas belum tepercaya. `clean/` hanya ditulis
  worker setelah pemindai menyatakan bersih. `exports/` hanya untuk ZIP ekspor
  sementara.
- Jenis konten diverifikasi dari *magic bytes*; header klien diabaikan. Nama
  berkas disanitasi dan ekstensinya diselaraskan dengan jenis terverifikasi.
- **Fail-closed**: unduhan hanya untuk `status = 'available'`. Galat pemindai
  tidak pernah menghasilkan `available`; setelah percobaan habis, status
  menjadi `failed` dan berkas tidak dapat diunduh. Worker juga menandai
  `available` sebagai `failed` (`object_missing`) bila objek `clean/` hilang.
- Tidak ada URL publik atau presigned URL. Semua unduhan melewati API dengan
  pemeriksaan kepemilikan dan status, lalu dikirim sebagai `attachment` dengan
  `nosniff`, `Cache-Control: private, no-store`, dan CSP `default-src 'none';
  sandbox`.

## 8. Outbox, worker, dan konsistensi

Setiap perubahan status yang memerlukan pekerjaan latar belakang menulis baris
`outbox_events` **dalam transaksi PostgreSQL yang sama** dengan perubahan
statusnya. Worker (`backend/apps/worker`, logika di `application::worker`):

1. **Klaim**: `SELECT … WHERE processed_at IS NULL AND dead_at IS NULL AND
   available_at <= now() AND (locked_until IS NULL OR locked_until < now())
   ORDER BY available_at, id LIMIT 10 FOR UPDATE SKIP LOCKED`, lalu
   `locked_until = now() + 90 detik`, `attempts += 1`.
2. **Proses**: `scan.requested`, `file.delete_requested`, `export.requested`,
   `account.delete_requested`. Setiap handler idempoten dan memeriksa status
   terkini sebelum bertindak.
3. **Gagal sementara**: `available_at = now() + backoff` (5s, 10s, 20s, … maks
   300s). **Gagal permanen atau percobaan habis**: `dead_at` diisi, lalu
   `finalize_dead_event` memindahkan status akhir yang aman (`scanning →
   failed/scan_unavailable`, ekspor → `failed`, penghapusan → `failed`) dan
   mencatat log galat.
4. **Pengingat jatuh tempo**: `deliver_due_reminders` memindahkan pengingat
   `scheduled` yang `scheduled_for <= hari ini (zona waktu pengguna)` dan
   pengguna/waransi belum dihapus menjadi `delivered`, dengan `FOR UPDATE OF r
   SKIP LOCKED` — aman untuk banyak worker dan tepat satu kali secara efektif.
5. **Rekonsiliasi berkala** (`run_reconcile`, interval `WORKER_RECONCILE_EVERY`
   putaran worker, default 15, atau sekitar 30 detik):
   - kedaluwarsakan ekspor `ready` yang melewati TTL dan hapus objeknya;
   - tuntaskan `deletion_requests` yang semua berkas & ekspor fisiknya sudah
     terhapus;
   - tandai `available` tanpa objek `clean/` sebagai `failed`/`object_missing`, dan pulihkan
     bila objeknya ditemukan lagi;
   - tandai `scanning` macet (> 15 menit) tanpa job aktif sebagai
     `failed`/`scan_unavailable`;
   - daftar ulang `deleting` macet (> 5 menit) tanpa job aktif;
   - hapus objek `exports/` yatim (tidak dirujuk baris mana pun) yang lebih tua
     dari 60 menit. Berkas pengguna yatim hanya dihitung (`unknown_files`), karena
     setelah basis data lama dipulihkan semua berkas baru tampak yatim.
   Bila daftar storage gagal, rekonsiliasi objek dilewati dengan peringatan dan
   bagian logis tetap berjalan.

### Ekspor data

`POST /privacy/export` memverifikasi ulang kata sandi (rate limit
`reauth:user` 5/15 menit dan `export:user` 3/jam), menolak bila ada ekspor
aktif, lalu menulis `export_requests(queued)` + `export.requested`. Worker
membangun ZIP di berkas sementara lalu menaruhnya di `exports/{export_id}.zip`, lalu
menandai `ready` dengan `expires_at = now() + EXPORT_TTL_HOURS`. ZIP berisi:

- `metadata.json` — akun, barang, dokumen, garansi, pengingat;
- `items.csv`, `documents.csv`, `warranties.csv`;
- `files/{document_id}-{nama-aman}` hanya untuk berkas berstatus `available`.

Unduhan memeriksa pemilik, status (`409 export_not_ready`), dan kedaluwarsa
(`410 export_expired`). Rincian: [adr/0004-privacy-export-deletion.md](adr/0004-privacy-export-deletion.md).

### Penghapusan akun

`POST /privacy/delete-account` mewajibkan frasa persis `HAPUS AKUN` (divalidasi
sebelum kuota rate limit dipakai) dan kata sandi (rate limit `reauth:user` dan
`delete:user` 5/jam). Dalam satu transaksi: buat `deletion_requests`, anonimkan
email (`deleted+{id}@deleted.invalid`), nonaktifkan hash kata sandi
(`disabled:{id}`), isi `deleted_at`, cabut semua sesi dan token, batalkan
semua ekspor, dan tulis `account.delete_requested`. Worker lalu membatalkan
pengingat, melepas tautan garansi-dokumen, menghapus lunak barang/dokumen/
garansi, mengubah berkas menjadi `deleting` + event hapus per berkas, menghapus
objek ekspor, dan rekonsiliasi menandai permintaan `completed` setelah semua
objek fisik terhapus. Baris `audit_events` dan permintaan penghapusan tetap ada
untuk pelacakan; kebijakan retensinya ada di
[retention-policy.md](retention-policy.md).

## 9. Batasan yang diketahui (disengaja untuk tahap ini)

| Batasan | Dampak | Jalur perbaikan |
|---|---|---|
| Rate limiter bersama PostgreSQL | Setiap aksi yang dibatasi menambah satu query tulis ke PostgreSQL; throughput/latensi di bawah beban belum diukur | Uji beban; pertimbangkan Redis bila bucket DB menjadi bottleneck. Mode `memory` hanya untuk dev/single-instance |
| Satu origin & satu instance worker/API di compose | Tidak ada HA bawaan | Jalankan beberapa replika; worker sudah aman konkuren via `SKIP LOCKED`; API multi-instance memakai `RATE_LIMIT_DRIVER=postgres` |
| Tugas retensi menghapus per tabel tanpa batch | Pada tabel raksasa satu `DELETE` bisa lama dan menahan lock | Pantau durasi saat pertama di produksi; tambahkan batch/partisi bila volume besar |
| Pemeriksaan HIBP *fail-open* | Bila layanan tak terjangkau, kata sandi bocor bisa lolos; hanya blocklist offline yang berlaku | Pantau log `breached-password check skipped` |
| Ekspor dibangun di direktori sementara | Worker butuh ruang disk kosong sebesar `STORAGE_QUOTA_BYTES` | Tambah ruang disk bila kuota dinaikkan |
| Deteksi PDF/JPEG/PNG dilakukan sebelum ClamAV oleh scanner builtin (dev) | Bukan antivirus umum | Produksi wajib `SCANNER_MODE=clamav` |

## 10. Frontend

- **SvelteKit 3 + Svelte 5 (runes) + TypeScript + Tailwind CSS 4**, di-build
  dengan `@sveltejs/adapter-node`.
- **Desain**: "arsip pribadi" — kertas hangat, hijau hutan, aksen amber;
  tipografi Fraunces (judul) + Plus Jakarta Sans (isi), di-host sendiri lewat
  `@fontsource-variable` (tanpa request ke pihak ketiga).
- **CSP ketat** (mode `auto`): `default-src 'self'; script-src 'self'` dengan
  nonce/hash; `style-src 'self'`; `style-src-attr 'unsafe-inline'` (untuk
  atribut `style` dinamis Svelte); `img-src 'self' data:`; `font-src 'self'
  data:`; `connect-src 'self'`; `object-src 'none'`; `base-uri 'self'`;
  `form-action 'self'`; `frame-ancestors 'none'`. Mode dev melonggarkan inline
  dan `ws:`/`wss:` untuk HMR. `app.html` tidak memakai atribut `style` inline;
  `#app-shell { display: contents; }` ada di `app.css`.
- **Header**: `hooks.server.ts` menambahkan `X-Frame-Options: DENY`,
  `X-Content-Type-Options: nosniff`, `Referrer-Policy: same-origin`,
  `Permissions-Policy`, dan `Cache-Control: private, no-store` untuk `/app/*`.
- **Aksesibilitas**: label terlihat, `aria-live` untuk pengumuman status,
  fokus terlihat, target sentuh memadai, `prefers-reduced-motion`, status
  selalu disertai ikon + teks, tanggal berformat `id-ID`.

## 11. Observabilitas

- Log JSON terstruktur (`tracing-subscriber`) untuk API dan worker; rahasia
  dan PII operasional tidak dicatat (`send_mail` sengaja tidak mencatat
  penerima; konfigurasi menandai `database_url` sebagai `[REDACTED]`).
- `GET /health/live` (proses hidup) dan `GET /health/ready` (PostgreSQL +
  penyimpanan objek) untuk probe container.
- `audit_events` untuk jejak keamanan yang dapat ditindaklanjuti operator.
- Belum ada ekspor metrik Prometheus/OpenTelemetry atau dasbor/alert
  terpasang — tercatat di [release-gates.md](release-gates.md).
