# Gerbang rilis

Status per 22 Desember 2026. Dokumen ini membedakan **sudah terbukti**,
**belum terbukti**, dan **belum ada**. Jangan menaikkan status tanpa bukti yang
dapat diperiksa.

## Ringkasan

| Area | Status | Dapat diklaim? |
|---|---|---|
| Alur P0 (akun, barang, dokumen, garansi, pengingat, ekspor, hapus) | Terimplementasi & diuji lokal | Ya, dengan batasan di bawah |
| Keamanan aplikasi inti (auth, sesi, CSRF, IDOR, upload) | Terimplementasi & diuji lokal | Ya, sebagai implementasi yang diuji, **bukan** sertifikasi |
| Build produksi frontend + CSP | Terverifikasi lokal | Ya |
| Docker Compose lokal | Ter-build & dijalankan; smoke 96/96 (termasuk ClamAV nyata), latihan restore lokal, E2E 8/8 | Ya untuk lokal/evaluasi, **bukan** "siap deploy" |
| Rate limiter bersama | Adapter PostgreSQL diuji dua instance API, konkurensi 40 panggilan, dan beban lokal (`scripts/load.mjs`) | Ya untuk lokal; belum diukur di staging |
| Adapter S3 | Diuji terhadap MinIO lokal (roundtrip, prefix, akses anonim ditolak) | Ya untuk kompatibilitas S3; **bukan** bukti penyedia cloud/IAM produksi |
| Adapter Resend | Diuji terhadap server HTTP tiruan lokal | Ya untuk kontrak API; **bukan** bukti pengiriman nyata |
| Kontrak OpenAPI | Skrip lokal lulus (40 operasi / 28 path cocok dengan router Axum) | Ya untuk path+metode; belum memvalidasi skema; job CI hijau di GitHub Actions untuk commit `20384cd` (22 Des 2026); versi yang diubah setelahnya belum dieksekusi |
| E2E Playwright | 36/36 lulus lokal (12 skenario di Edge, Firefox, WebKit), termasuk alur terautentikasi dan axe | Ya untuk stack Compose lokal |
| Latihan restore | Lokal lulus 22 Des (16 tabel/182 baris + 4 objek SHA-256 identik, 14,8 dtk) | Hanya langkah dasar di satu host; RPO/RTO penyedia belum terbukti |
| Kerangka produksi (`compose.prod.yaml`) | Gladi lokal lulus: HTTPS, `APP_ENV=production`, S3 (versitygw), Resend tiruan, ClamAV; smoke 96/96 | Hanya konfigurasinya; **bukan** penyedia nyata |
| Layanan produksi nyata (S3 terkelola, ClamAV terkelola, Resend) | Belum diuji | Tidak |
| CI di GitHub Actions | Workflow diperluas (secret scan, audit, contract, Trivy, SBOM, nightly, CodeQL, SHA pin); hijau di GitHub Actions untuk commit `20384cd` (22 Des 2026); versi yang diubah setelahnya belum dieksekusi | Sebagian |
| Operasi (backup/restore penyedia, alert, on-call) | Backup/PITR/alert/on-call belum; latihan restore lokal sudah | Tidak |
| Kepatuhan hukum & kebijakan final | Belum | Tidak |
| Review keamanan independen | Belum | Tidak |

## 1. Gerbang fungsional P0

| Gerbang | Status | Bukti |
|---|---|---|
| Register + verifikasi email + login/logout | ✅ | Integrasi + smoke peramban |
| Reset kata sandi sekali pakai | ✅ | Integrasi |
| CRUD barang dengan tanggal/harga benar | ✅ | Integrasi + unit |
| Status garansi (`unknown`/`active`/`expiring_soon`/`expired`) | ✅ | Unit + integrasi |
| Pengingat 30/14/7, hanya tanggal ≥ hari ini, idempoten | ✅ | Integrasi + unit |
| Unggah PDF/JPEG/PNG ≤ 15 MiB, magic bytes | ✅ | Integrasi |
| Karantina → pindai → `available`/`rejected`/`failed` | ✅ | Integrasi + worker |
| EICAR tidak pernah `available` | ✅ | Integrasi |
| Unduhan hanya `available`, attachment + header aman | ✅ | Integrasi + smoke |
| Ekspor ZIP ber-TTL dengan re-auth | ✅ | Integrasi |
| Hapus akun dengan konfirmasi + pembersihan | ✅ | Integrasi |
| Soft delete langsung menutup akses | ✅ | Integrasi |
| UI mobile-first, label, status ikon+teks, `aria-live`, id-ID | ✅ | Smoke peramban + review |

## 2. Gerbang keamanan P0

| Gerbang | Status | Bukti / catatan |
|---|---|---|
| Argon2id + kebijakan 15+ + blocklist + HIBP | ✅ | Unit + integrasi (server HIBP tiruan: hanya prefix 5 karakter terkirim, token reset tidak hangus, *fail-open*) |
| Sesi opaque ber-hash, idle+absolut, revoke | ✅ | Integrasi + smoke |
| Cookie `HttpOnly`/`SameSite`; produksi `Secure`+`__Host-` | ✅ | Unit middleware + validasi settings; produksi belum dijalankan |
| CSRF Origin + Fetch Metadata untuk semua mutasi | ✅ | Unit + integrasi |
| Tanpa CORS | ✅ | Middleware + build diperiksa |
| IDOR/BOLA → 404 | ✅ | Matriks dua akun API + SSR |
| Rate limit aksi sensitif | ✅ | Unit + integrasi; bucket bersama PostgreSQL diuji dengan dua instance API (kuota dibagi, hanya hash tersimpan, `Retry-After`); 40 panggilan serentak dengan batas 5 → tepat 5 allowed/35 denied (1,33 dtk, debug build); produksi wajib `RATE_LIMIT_DRIVER=postgres`; beban diukur lokal (§4) |
| Token email/reset sekali pakai ber-hash | ✅ | Integrasi |
| Validasi magic bytes, spoof, 413/415 | ✅ | Integrasi |
| Fail-closed scanner/storage | ✅ | Integrasi worker + uji scanner mati end-to-end (`failed`/`scan_unavailable`, unduhan 409, tanpa objek `clean/`); bucket S3 salah → error |
| Header keamanan & CSP ketat | ✅ | Smoke + `node build` |
| Log tanpa PII/token/isi berkas | 🟡 | Review kode; belum ada uji otomatis redaksi |
| Audit events | 🟡 | Ditulis; retensi otomatis oleh worker (`AUDIT_RETENTION_DAYS`); akses terbatas & monitoring belum dioperasikan |
| Advisory dependensi frontend | ✅ | SvelteKit 3.6.0 + Vite 8 + TypeScript 6: `npm audit` penuh 0 temuan (22 Des 2026); kini memblokir di CI |
| Review keamanan independen | ⬜ | **Wajib sebelum publik** |
| 0 critical/high | ⬜ | Bergantung review di atas |

## 3. Gerbang privasi dan hukum

| Gerbang | Status | Catatan |
|---|---|---|
| Ekspor data (portabilitas) | ✅ teknis | ZIP + TTL + audit |
| Penghapusan akun terlacak | ✅ teknis | `deletion_requests` |
| Kebijakan retensi | ✅ teknis / 🟡 legal | Tugas retensi worker (start + tiap 6 jam) menghapus sesi/token/idempotency/outbox/audit/metadata ekspor-penghapusan/bucket rate limit; diuji terhadap PostgreSQL. Angka retensi & kebijakan final masih perlu peninjauan hukum; retensi log aplikasi mengikuti penyedia |
| Pemberitahuan privasi & ketentuan | 🟡 draf beta | Kontak placeholder wajib diganti |
| DPA/vendor register | ⬜ | Belum ada penyedia final |
| Penilaian UU PDP/PP 33/2026/PSE | ⬜ | Perlu penasihat hukum |
| Prosedur notifikasi kebocoran (3×24 jam) | 🟡 runbook | Kewajiban harus dikonfirmasi hukum |
| Klaim E2EE/HA/24-7 | ✅ tidak diklaim | Diperiksa di UI/README |

## 4. Gerbang infrastruktur dan operasi

| Gerbang | Status | Catatan |
|---|---|---|
| Dockerfile non-root + multi-stage | 🟡 | Tiga image ter-build lokal (api/worker di-build ulang 22 Des 2026 setelah perbaikan `prune_stale`). Workflow CI membangun ketiganya, menjalankan Trivy (CRITICAL/HIGH gagal), dan mengunggah SBOM CycloneDX; hijau di GitHub Actions untuk commit `20384cd` (22 Des 2026); versi yang diubah setelahnya belum dieksekusi |
| Compose lokal | ✅ lokal | `docker compose up --build` + smoke 96/96 (21 Des 2026); rate limiter default `postgres` |
| Compose produksi (`compose.prod.yaml`) | 🟡 | `scripts/prod-rehearsal.sh` lulus 22 Des 2026: smoke 96/96 lewat HTTPS dengan pengganti lokal untuk layanan terkelola. Belum terhadap layanan nyata |
| PostgreSQL terkelola + backup/PITR | ⬜ | Belum diprovision |
| Bucket privat + IAM minimum | 🟡 | Adapter S3 (AWS SDK) lulus uji terhadap MinIO lokal: put/get/list/delete, prefix terpisah, GET objek & listing anonim ditolak, bucket salah → error. Belum diuji pada penyedia cloud nyata |
| ClamAV di stack | 🟡 lokal | Daemon ClamAV nyata di Compose memindai PDF dan menolak EICAR; kapasitas, pembaruan signature, dan pemantauan produksi belum |
| Resend produksi | 🟡 | Adapter diuji terhadap server HTTP tiruan lokal: payload JSON, bearer token, status non-2xx tanpa membocorkan body penyedia, endpoint tak terjangkau → galat. Pengiriman nyata via Resend belum |
| Secret manager | ⬜ | Belum ada |
| IaC | ⬜ | Belum ada |
| Metrik/alert/dasbor | ⬜ | Belum ada |
| On-call/eskalasi | ⬜ | Tidak ada; jangan klaim 24/7 |
| Latihan restore (RPO/RTO) | 🟡 | Lokal lulus 22 Des 2026 (`scripts/restore-drill.mjs`): run ulang final 16 tabel/182 baris + 4 objek SHA-256 identik, 14,8 dtk (run pertama 113 baris/2 objek, 15,4 dtk). Belum backup penyedia/PITR/off-site, belum skenario mismatch, RPO/RTO belum terukur |
| Uji beban | 🟡 | `scripts/load.mjs` (satu mesin lokal): 50 klien membanjiri login dari satu IP → 429 sebanyak 1.084 rps, p95 127 ms. Baca `GET /items` turun dari 1.237 ke 170 rps saat banjir (p50 6 → 42 ms). Sebelum perbaikan: 18 rps, p50 543 ms, pool DB habis. Belum diukur di staging; SLO belum ditetapkan |
| Uji ketahanan/fault injection | ✅ lokal | `scripts/fault-drill.mjs` 16/16 (22 Des 2026): PostgreSQL mati, storage tak terbaca, worker mati/SIGTERM; semua pulih tanpa perbaikan manual. Scanner mati diuji lewat integrasi |
| Halaman status | ⬜ | Belum |

## 5. Gerbang CI dan kualitas

| Gerbang | Status | Catatan |
|---|---|---|
| fmt + clippy `-D warnings` | 🟡 | Ada di workflow; dijalankan lokal dan lulus. Workflow hijau di GitHub Actions untuk commit `20384cd` (22 Des 2026); versi yang diubah setelahnya belum dieksekusi |
| Unit + integrasi Rust dengan PostgreSQL | 🟡 | Ada di workflow; lokal 58 lulus (termasuk bucket bersama, konkurensi rate limiter, scanner mati fail-closed, retensi, S3 MinIO opsional) |
| `npm ci` + check + test + build | 🟡 | Ada di workflow; dijalankan lokal dan lulus (check 0/0, 19 unit test, build) |
| Validasi compose | 🟡 | Ada di workflow; valid lokal |
| Secret scanning | 🟡 | `gitleaks/gitleaks-action` di workflow (butuh `GITLEAKS_LICENSE` untuk organisasi); hijau di GitHub Actions untuk commit `20384cd` (22 Des 2026); versi yang diubah setelahnya belum dieksekusi. `gitleaks dir` lokal pada salinan sumber (148 berkas, tanpa artefak build/test-results, 22 Des 2026) → 0 temuan |
| SAST/DAST | 🟡 | `.github/workflows/codeql.yml` (javascript-typescript, `security-extended`, action dipin ke commit SHA) hijau di GitHub Actions untuk commit `20384cd` (22 Des 2026); versi yang diubah setelahnya belum dieksekusi. Rust belum. ZAP baseline (pasif) sudah ditulis di `nightly.yml` tetapi belum pernah dijalankan |
| Audit dependensi | 🟡 | `rustsec/audit-check` + `npm audit` penuh (memblokir) di workflow; lokal `npm audit` 0 temuan. Versi workflow ini belum dieksekusi |
| SBOM/provenance/signing | 🟡 | SBOM CycloneDX per image di `ci.yml`; `release.yml` (tag `v*`) menambah provenance SLSA, SBOM, dan tanda tangan cosign keyless. `release.yml` belum pernah dieksekusi |
| Scan image container | 🟡 | Trivy CRITICAL/HIGH (ignore-unfixed) per image di workflow; hijau di GitHub Actions untuk commit `20384cd` (22 Des 2026); versi yang diubah setelahnya belum dieksekusi |
| Pin action ke commit SHA | ✅ | Semua action di `ci.yml`, `nightly.yml`, dan `codeql.yml` dipin ke commit SHA dengan komentar asal |
| E2E Playwright | ✅ lokal | 12 skenario × Edge, Firefox, WebKit = 36/36 lulus terhadap stack Compose (23 Des 2026), termasuk daftar → garansi → unggah → ekspor → hapus akun dan audit axe. Versi baru ini belum dieksekusi di nightly |
| Contract test OpenAPI | 🟡 | `scripts/check-openapi.mjs` lulus lokal: 40 operasi / 28 path cocok dengan router Axum; job `contract` di `ci.yml` hijau di GitHub Actions untuk commit `20384cd` (22 Des 2026); versi yang diubah setelahnya belum dieksekusi; skema payload belum divalidasi |
| Nightly (smoke Compose + restore drill + E2E) | 🟡 | `.github/workflows/nightly.yml` (cron harian + manual) ada, YAML valid; jalur manualnya lulus lokal; hijau di GitHub Actions untuk commit `20384cd` (22 Des 2026); versi yang diubah setelahnya belum dieksekusi (tiga peramban, uji gangguan, beban, gladi produksi) |
| Migrasi dari snapshot versi sebelumnya | ✅ | Uji `upgrade_from_first_schema_keeps_existing_data_usable`: skema 0001 berisi data → migrasi → login dan baca data lama lewat API. Data sintetis kecil, bukan salinan produksi |

## 6. Definisi siap beta publik (usulan)

Semua hal berikut harus benar **sebelum** mengundang pengguna di luar lingkaran
tertutup:

1. Review keamanan independen selesai; 0 critical/high terbuka.
2. S3/ClamAV/Resend nyata diuji di staging; bucket tidak dapat diakses anonim.
3. Rate limiter bersama (`RATE_LIMIT_DRIVER=postgres`) diuji beban pada
   staging dan tetap berada di bawah ambang latensi/pool DB.
4. Backup otomatis + PITR aktif; minimal satu restore penuh berhasil dan
   RPO/RTO terukur.
5. Metrik, alert (auth anomaly, bucket publik, backup gagal, scanner down,
   backlog, 5xx, penghapusan gagal), dan pemilik eskalasi ditetapkan.
6. Kebijakan privasi/ketentuan/retensi final, kontak nyata, DPA vendor, dan
   peninjauan hukum selesai.
7. Uji beban dan uji ketahanan lulus terhadap target yang didefinisikan.
8. Workflow CI sudah dieksekusi dan hijau di GitHub Actions (termasuk secret
   scan, audit dependensi, kontrak OpenAPI, Trivy, SBOM, nightly smoke/restore/E2E,
   CodeQL) untuk commit rilis.
9. Latihan tabletop insiden kebocoran data dilakukan.
10. Dokumentasi pengguna menjelaskan batasan (bukan E2EE, bukan backup tunggal,
    pengingat tidak dijamin).

## 7. Yang boleh dan tidak boleh diklaim sekarang

**Boleh:**

- "Implementasi P0 PRD berjalan dan diuji secara lokal."
- "61 tes Rust dan 19 tes frontend lulus; smoke end-to-end 96/96; 30 tes
  Playwright lulus di Edge, Firefox, dan WebKit lokal." (61 = domain 21,
  application 6, infra 19, API lib 6, integrasi API 9; satu uji S3 di dalamnya
  hanya berjalan bila `TEST_S3_*` diset dan telah dijalankan terhadap MinIO
  lokal.)
- "Stack Docker Compose lokal (Postgres 18, ClamAV, API, worker, web, Caddy)
  ter-build dan berjalan; smoke 96/96 lulus terhadap `http://localhost:8088`,
  termasuk penolakan EICAR oleh ClamAV sungguhan dan rate limiter PostgreSQL
  bersama."
- "Latihan restore lokal lulus: database 16 tabel/182 baris dan 4 objek
  storage kembali identik (SHA-256) dalam 14,8 detik." (Hanya `pg_dump` +
  salin volume di satu host; **bukan** bukti RPO/RTO produksi.)
- "Kontrak OpenAPI cocok dengan router Axum untuk 40 operasi di 28 path."
- "Adapter S3 diuji terhadap MinIO lokal (roundtrip, prefix, akses anonim
  ditolak, bucket salah gagal) dan adapter Resend diuji terhadap server HTTP
  tiruan lokal."
- "Rate limiter PostgreSQL bersama diuji dengan dua instance API: kuota dibagi,
  hanya hash SHA-256 yang disimpan, dan `429` + `Retry-After` dikembalikan;
  uji 40 panggilan serentak dengan batas 5 menghasilkan tepat 5 diizinkan dan
  35 ditolak."
- "Scanner mati diuji end-to-end: berkas berakhir `failed`/`scan_unavailable`,
  unduhan ditolak, tidak ada objek di `clean/`."
- "Tugas retensi worker diuji terhadap PostgreSQL nyata untuk semua tabel
  berjadwal."
- "Build produksi frontend berjalan dengan CSP ketat."
- "Kontrol keamanan inti diterapkan dan diuji (auth, sesi, CSRF, IDOR,
  unggahan fail-closed)."

**Tidak boleh:**

- "Siap produksi", "siap beta publik", "teruji di cloud".
- "ASVS Level 2 certified", "ISO 27001", "patuh UU PDP".
- "End-to-end encrypted", "high availability", "SLA 99,9%", "dukungan 24/7".
- "Tidak mungkin kena malware" atau "aman untuk dokumen identitas".
- "S3/Resend sudah terintegrasi dan teruji di produksi" (baru MinIO dan server
  tiruan lokal; penyedia nyata belum).
- "ClamAV produksi sudah teruji" (baru daemon lokal di Compose).
- "`compose.prod.yaml` siap dipakai" (baru gladi dengan pengganti lokal).
- "CI hijau untuk kode saat ini" (run hijau berasal dari commit `20384cd`, sebelum
  upgrade SvelteKit 3 dan perluasan nightly).
- "Backup produksi/RPO/RTO sudah terbukti" (latihan restore lokal tidak menguji
  backup penyedia, PITR, off-site, atau pemulihan lintas host).

## 8. Pemilik dan peninjauan

| Peran | Nama | Tanggung jawab |
|---|---|---|
| Pemilik rilis | _isi_ | Menyetujui gerbang |
| Keamanan | _isi_ | Review & tindak lanjut temuan |
| Operasi | _isi_ | Backup, alert, insiden |
| Hukum/privasi | _isi_ | Kebijakan & notifikasi |

Tinjau dokumen ini setiap perubahan besar, sebelum beta, dan setelah insiden.
Perbarui status hanya dengan tautan bukti (log, laporan, tiket).
