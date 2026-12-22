# Model ancaman KeepSafe

Model ini adalah analisis desain, bukan hasil uji penetrasi independen.
Kontrol yang disebut "terbukti" hanya yang benar-benar dijalankan pada
repositori ini (lihat [test-plan.md](test-plan.md)). Status "belum" berarti
masih menjadi gerbang rilis, bukan asumsi bahwa risikonya kecil.

## 1. Ruang lingkup dan asumsi

**Dalam lingkup:** aplikasi web, API, worker, PostgreSQL, object storage privat,
pemindai malware, pengiriman email transaksional, dan pipeline deployment.

**Di luar lingkup (namun tetap berdampak):** keamanan workstation pengguna,
keamanan peramban, penyedia cloud/hosting, DNS/TLS, dan kepatuhan hukum.

**Asumsi:** satu origin publik; TLS diakhiri reverse proxy; API tidak diekspos
langsung ke internet; kredensial produksi disuntikkan dari secret manager;
operator tidak membaca isi berkas pengguna tanpa dasar yang sah.

## 2. Aset

| Aset | Dampak bila bocor/berubah |
|---|---|
| Isi dokumen (nota, kartu garansi, manual) | Kebocoran data pribadi/keuangan; kerugian pengguna |
| Metadata (email, barang, harga, merchant, tanggal) | Profil pengguna, doxxing, penipuan |
| Kredensial (hash kata sandi, token sesi/reset) | Pengambilalihan akun |
| Objek storage & kunci objek | Akses massal ke berkas bila bucket publik |
| Log & audit | Kebocoran PII sekunder, petunjuk serangan |
| Backup | Kehilangan/ kebocoran massal; ransomware |
| Ketersediaan layanan | Kehilangan akses ke dokumen saat dibutuhkan |

## 3. Aktor dan batas kepercayaan

- **Pengguna sah** — memiliki akun; dapat menjadi penyerang terhadap akun lain.
- **Penyerang anonim** — internet; menguji login, registrasi, reset, unggahan.
- **Penyerang dengan sesi curian** — cookie/XSS/CSRF.
- **Operator/penyedia** — akses infrastruktur; dipercaya terbatas dan diaudit.
- **Kode/pihak ketiga** — dependensi, image container, ClamAV, SDK S3, Resend.

Batas kepercayaan: browser ↔ edge (TLS), edge ↔ API (HTTP internal), API ↔
PostgreSQL/storage/scanner/mailer, worker ↔ semua dependensi, dan operator ↔
sistem produksi.

## 4. STRIDE

| Kategori | Skenario | Kontrol utama | Bukti yang ada | Sisa risiko |
|---|---|---|---|---|
| **Spoofing** | Credential stuffing, password spraying | Argon2id, rate limit per IP+email, pesan login seragam, verifikasi email sebelum masuk | Unit + integrasi; rate limit diuji, termasuk bucket bersama oleh dua instance API pada PostgreSQL | Belum ada breached-password check; belum ada MFA; belum ada uji beban limiter |
| Spoofing | Session fixation/theft | Token 256-bit opaque, hanya hash di DB, `HttpOnly`, `SameSite=Lax`, `Secure`+`__Host-` di produksi, rotasi saat login, revoke | Smoke: cookie tidak terbaca `document.cookie`; revoke diuji | XSS di origin yang sama tetap dapat melakukan aksi atas nama pengguna (cookie tidak terbaca) |
| **Tampering** | Mengubah `owner_user_id`/ID di request | Semua kueri menyaring pemilik; ID dari sesi, bukan badan; FK komposit | Uji dua akun (API + SSR) → 404 | Tidak ada RLS PostgreSQL (pertahanan berlapis) |
| Tampering | Path traversal pada kunci objek | Kunci dibentuk server (`clean/{uuid}`, `quarantine/{uuid}`); storage lokal menolak `..`/absolut; prefix list dibatasi | Unit storage; uji roundtrip adapter S3 terhadap MinIO lokal (put/get/list/delete, prefix terpisah) | IAM/bucket policy penyedia cloud nyata belum diuji |
| Tampering | Replay/duplikasi job | Outbox `FOR UPDATE SKIP LOCKED`, idempotensi per status, unique reminder | Uji worker & DB | Dead-letter perlu alert operasional |
| **Repudiation** | Pengguna menyangkal aksi sensitif | `audit_events` dengan `request_id`, aksi, hasil, waktu | Audit ditulis di use case; retensi otomatis lewat worker (`AUDIT_RETENTION_DAYS`) | Belum ada WORM; log aplikasi belum terpusat |
| **Information disclosure** | IDOR/BOLA (baca dokumen/harga orang lain) | Otorisasi per pemilik, 404 generik, tanpa presigned URL | Uji API + SSR | Kesalahan kueri baru bisa lolos tanpa review |
| Information disclosure | Bucket publik / URL langsung | Bucket privat, tanpa presigned URL, unduhan via API, header `nosniff`/`no-store` | Uji adapter S3 terhadap MinIO: GET objek & listing tanpa kredensial ditolak; **belum** diuji di cloud nyata | Salah konfigurasi IAM/bucket policy di penyedia nyata tidak terdeteksi otomatis |
| Information disclosure | XSS via judul/nama berkas | Escaping Svelte, tanpa `{@html}` data pengguna, CSP nonce/hash, `Content-Disposition: attachment`, CSP `sandbox` untuk unduhan | Smoke peramban: 0 pelanggaran CSP; uji nama berbahaya | CSP `style-src-attr 'unsafe-inline'` (keterbatasan Svelte) |
| Information disclosure | Kebocoran lewat log/galat | Log tanpa badan/email/token; pesan galat generik; `database_url` redacted | Review kode | Log agregator pihak ketiga belum dikonfigurasi |
| Information disclosure | Ekspor bocor | Re-auth, rate limit, pemilik saja, TTL 1 jam, audit unduhan | Uji ekspor end-to-end | ZIP dibangun di memori; TTL dapat diubah operator |
| **Denial of service** | Unggahan besar/berulang | Batas 15 MiB di HTTP + aplikasi, kuota akun 1 GiB, rate limit unggah 60/jam, body JSON 1 MiB | Uji 413/415 | Belum ada batas konkurensi global/WAF; bucket bersama menambah satu tulis DB per aksi dibatasi |
| DoS | Banjir login/registrasi | Rate limit IP+email, respons murah, Argon2 hanya saat perlu | Uji 429; uji bucket bersama dua instance API | Serangan terdistribusi berkapasitas besar masih dapat melampaui batas; belum ada uji beban |
| DoS | Scanner mati/backlog | Retry backoff, dead-letter, rekonsiliasi `scanning` macet, fail-closed | Unit worker | Belum ada alert backlog/scan failure |
| **Elevation of privilege** | CSRF pada aksi sensitif | `Origin` exact match + Fetch Metadata untuk semua metode tidak aman, `SameSite=Lax`, tanpa GET mutasi, re-auth | Uji CSRF 403 | Klien non-browser harus mengirim `Origin` dengan benar |
| Elevation of privilege | Reset token dipakai ulang/ditebak | Token 256-bit, hash di DB, sekali pakai, TTL 30 menit, semua sesi dicabut | Uji verify/reset + replay | Email pengguna dapat dikompromikan |
| Elevation of privilege | Eskalasi lewat field mass-assignment | `deny_unknown_fields`, DTO allowlist, tidak ada `role`/`is_admin` | Unit/integrasi | — |
| Elevation of privilege | SQL injection | SQLx query berparameter; SQL dinamis hanya untuk kolom tetap dengan `AssertSqlSafe` | Review + clippy | Query dinamis baru harus di-review ketat |

## 5. Penyalahgunaan khusus dan keputusan desain

- **Berkas berbahaya/polyglot.** Jenis konten ditentukan dari magic bytes;
  berkas masuk karantina, dipindai, dan hanya `available` setelah bersih.
  EICAR di dalam PDF valid menghasilkan `rejected`/`malware_detected`; teks
  EICAR tanpa kontainer valid menghasilkan `rejected`/`content_type_unsupported`.
  Pemindai gagal = `failed`, tidak pernah `available`. Ini sudah diuji di
  scanner builtin dan pada daemon ClamAV sungguhan di stack Docker Compose
  lokal (21 Des 2026: PDF uji → `available`, EICAR → `rejected`). Kapasitas
  dan pemantauan ClamAV produksi belum diuji.
- **Nama berkas berbahaya.** Disanitasi (kontrol/karakter khusus, path
  separator), ekstensi diselaraskan dengan jenis terverifikasi; unduhan
  memakai fallback ASCII + `filename*=UTF-8''…`; nama tidak pernah dipakai
  sebagai path storage.
- **Enumerasi akun.** Register/forgot selalu `202`; login salah seragam;
  sumber daya bukan milik → `404`; verifikasi email tidak membocorkan status
  akun.
- **Open redirect.** Parameter `next` hanya menerima path relatif internal.
- **Email bombing.** Rate limit `forgot:ip`/`forgot:email`; satu token aktif per
  pengguna; email hanya ke akun terverifikasi.
- **Penghapusan akun yang salah sasaran.** Frasa konfirmasi persis + kata
  sandi + rate limit; akses dicabut seketika; status dapat dilacak.
- **SSRF.** Tidak ada endpoint yang mengambil URL yang diberikan pengguna.
- **Penyalahgunaan storage.** Kuota per akun; objek yatim dibersihkan;
  rekonsiliasi mendeteksi objek hilang.

## 6. Risiko residual dan prioritas sebelum beta publik

| Prioritas | Risiko | Tindakan |
|---|---|---|
| P0 | Bucket/IAM produksi salah konfigurasi | Uji staging dengan penyedia cloud nyata, canary objek privat, policy check otomatis (adapter S3 sudah lulus uji MinIO lokal: roundtrip, prefix, akses anonim ditolak) |
| P0 | Belum ada review keamanan independen | Pentest/peer review kompeten; 0 critical/high |
| P1 | Rate limiter bersama PostgreSQL belum diuji beban | Uji beban + pantau pool DB; pertimbangkan Redis bila bottleneck |
| P1 | Advisory SvelteKit 2.x (GHSA-pfhg-q3qv-9q6r dkk.) baru diperbaiki di SvelteKit 3 | Rencanakan upgrade SvelteKit 3 + Vite 8 + TypeScript 6/7 sebelum beta; tinjau eksploitabilitas (fitur terdampak seperti remote functions/prerender tidak dipakai) |
| P1 | ClamAV/Resend belum diuji layanan nyata | Uji staging dengan daemon terkelola dan domain terverifikasi (Resend adapter sudah diuji terhadap server tiruan lokal) |
| P1 | Backup/restore produksi belum terbukti | Latihan restore lokal 22 Des 2026 lulus (16 tabel/182 baris + 4 objek SHA-256 identik); lanjutkan dengan backup penyedia/PITR/off-site, skenario mismatch, dan ukur RPO/RTO |
| P1 | Alert & metrik belum terpasang | Metrik, alert, on-call/eskalasi (atau nyatakan best-effort) |
| P1 | XSS same-origin tetap bisa melakukan aksi | Pertahankan CSP ketat, escaping, review; pertimbangkan Trusted Types |
| P2 | Tanpa RLS | Pertimbangkan RLS PostgreSQL sebagai lapisan kedua |
| P2 | Retensi log aplikasi belum otomatis | Retensi audit/outbox/sesi/metadata sudah dijalankan worker; log aplikasi ikuti penyedia log |
| P2 | Tanpa MFA | Evaluasi TOTP/passkey untuk beta publik |
| P2 | ZIP ekspor di memori | Streaming untuk akun besar |
