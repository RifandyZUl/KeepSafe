# Model ancaman KeepSafe

Model ini adalah analisis desain, bukan hasil uji penetrasi independen.
Kontrol yang disebut "terbukti" hanya yang benar-benar dijalankan pada
repositori ini (lihat [test-plan.md](test-plan.md)). Status "belum" berarti
masih menjadi gerbang rilis, bukan asumsi bahwa risikonya kecil.

Terakhir dicocokkan dengan kode: 23 Desember 2026, setelah perbaikan temuan
audit (§6). Perbarui dokumen ini bila ada endpoint, dependensi eksternal, atau
batas kepercayaan baru, dan setelah setiap insiden.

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

```mermaid
flowchart LR
  B[Peramban] -- "B1: HTTPS" --> E[Caddy]
  subgraph internal [Jaringan internal]
    E -- "/api/v1/*" --> A[API]
    E -- "lainnya" --> W[Web SvelteKit]
    W -- "B2: cookie, Origin, X-Forwarded-For" --> A
    K[Worker]
  end
  A -- B3 --> D[(PostgreSQL)]
  K -- B3 --> D
  A -- B4 --> S[(Storage privat)]
  K -- B4 --> S
  K -- B5 --> C[ClamAV]
  A -- B6 --> R[Resend]
  A -- "B6: prefix SHA-1" --> H[HIBP]
```

| Batas | Yang melintas | Yang harus selalu benar |
|---|---|---|
| B1 Peramban → Caddy | Semua input, berkas, cookie | Semua input dianggap tidak tepercaya; hanya Caddy yang membuka port publik |
| B2 Caddy/Web → API | Cookie sesi atau token bearer (mobile), `Origin`, `X-Forwarded-For` | API memeriksa ulang sesi, pemilik, dan CSRF; `TRUST_PROXY_HOPS` sama dengan jumlah proxy sebenarnya |
| B3 API/Worker → PostgreSQL | Metadata, hash kredensial, job | Kueri berparameter dan selalu menyaring pemilik |
| B4 API/Worker → Storage | Isi berkas, ZIP ekspor | Kunci dibentuk server; `clean/` hanya ditulis worker setelah pindai bersih |
| B5 Worker → ClamAV | Isi berkas, TCP tanpa autentikasi | Jaringan privat; galat atau tanpa jawaban = tidak pernah `available` |
| B6 API → Resend/HIBP | Alamat email dan tautan bertoken; 5 karakter prefix SHA-1 | TLS; galat penyedia tidak membocorkan isi ke log |
| B7 Operator → produksi | Secret, database, bucket, backup | Akses minimum dan tercatat; belum dioperasikan |

### Permukaan serangan

| Permukaan | Akses | Pembatas |
|---|---|---|
| `POST /auth/register`, `/auth/password/forgot` | Anonim | 10/jam per IP, 5/jam per email |
| `POST /auth/login` | Anonim | 30 per IP dan 10 per email tiap 15 menit |
| `POST /auth/verify-email` | Token + kata sandi | Berbagi batas IP dengan login |
| `POST /auth/password/reset` | Token 256-bit | Tanpa rate limit; token tidak valid ditolak sebelum hashing dan HIBP |
| `PUT /documents/{id}/content` | Sesi | 15 MiB per berkas, 60/jam, kuota akun |
| `POST /privacy/export`, `/privacy/delete-account` | Sesi + kata sandi | 3/jam dan 5/jam, konfirmasi ulang 5 per 15 menit |
| Endpoint lain di bawah `/api/v1` | Sesi | Kepemilikan; tanpa rate limit umum |
| `GET /health/live`, `/health/ready` | Anonim | Hanya mengembalikan status |

## 4. STRIDE

| Kategori | Skenario | Kontrol utama | Bukti yang ada | Sisa risiko |
|---|---|---|---|---|
| **Spoofing** | Credential stuffing, password spraying | Argon2id, rate limit per IP (IPv6 per blok /64) + email, pesan login seragam, verifikasi email sebelum masuk, blocklist offline + HIBP | Unit + integrasi; rate limit diuji, termasuk bucket bersama oleh dua instance API pada PostgreSQL; uji beban lokal | Belum ada MFA; HIBP *fail-open*; pemilik blok IPv6 yang lebih besar (mis. /56 atau /48) masih punya banyak jatah IP |
| Spoofing | Pra-registrasi: penyerang mendaftarkan email korban lebih dulu | Pendaftaran ulang mengganti kata sandi; verifikasi wajib memakai kata sandi pendaftaran terakhir | Integrasi `registering_someone_elses_email_first_never_yields_their_account` + serangan diulang | Penyerang bisa mendaftar lagi setelah korban sehingga verifikasi korban ditolak (gangguan, bukan pengambilalihan) |
| Spoofing | Memalsukan `X-Forwarded-For` untuk menghindari limiter | Alamat diambil dari kanan sebanyak `TRUST_PROXY_HOPS`; Caddy mengganti header dari klien | Unit `forwarded_ip_*` | Bila `TRUST_PROXY_HOPS` lebih besar dari jumlah proxy, alamat dari klien dipercaya |
| Spoofing | Session fixation/theft | Token 256-bit opaque, hanya hash di DB, `HttpOnly`, `SameSite=Lax`, `Secure`+`__Host-` di produksi, rotasi saat login, revoke | Smoke: cookie tidak terbaca `document.cookie`; revoke diuji | XSS di origin yang sama tetap dapat melakukan aksi atas nama pengguna (cookie tidak terbaca) |
| **Tampering** | Mengubah `owner_user_id`/ID di request | Semua kueri menyaring pemilik; ID dari sesi, bukan badan; FK komposit | Uji dua akun (API + SSR) → 404 | Tidak ada RLS PostgreSQL (pertahanan berlapis) |
| Tampering | Path traversal pada kunci objek | Kunci dibentuk server (`clean/{uuid}`, `quarantine/{uuid}`); storage lokal menolak `..`/absolut; prefix list dibatasi | Unit storage; uji roundtrip adapter S3 terhadap MinIO dan versitygw lokal (put/get/list/delete, prefix terpisah) | IAM/bucket policy penyedia cloud nyata belum diuji |
| Tampering | Replay/duplikasi job | Outbox `FOR UPDATE SKIP LOCKED`, idempotensi per status, unique reminder | Uji worker & DB | Dead-letter perlu alert operasional |
| **Repudiation** | Pengguna menyangkal aksi sensitif | `audit_events` dengan `request_id`, aksi, hasil, waktu | Audit ditulis di use case; retensi otomatis lewat worker (`AUDIT_RETENTION_DAYS`) | Belum ada WORM; log aplikasi belum terpusat |
| **Information disclosure** | IDOR/BOLA (baca dokumen/harga orang lain) | Otorisasi per pemilik, 404 generik, tanpa presigned URL | Uji API + SSR | Kesalahan kueri baru bisa lolos tanpa review |
| Information disclosure | Bucket publik / URL langsung | Bucket privat, tanpa presigned URL, unduhan via API, header `nosniff`/`no-store` | Uji adapter S3 terhadap MinIO: GET objek & listing tanpa kredensial ditolak; **belum** diuji di cloud nyata | Salah konfigurasi IAM/bucket policy di penyedia nyata tidak terdeteksi otomatis |
| Information disclosure | XSS via judul/nama berkas | Escaping Svelte, tanpa `{@html}` data pengguna, CSP nonce/hash, `Content-Disposition: attachment`, CSP `sandbox` untuk unduhan | Smoke peramban: 0 pelanggaran CSP; uji nama berbahaya | CSP `style-src-attr 'unsafe-inline'` (keterbatasan Svelte) |
| Information disclosure | Kebocoran lewat log/galat | Log tanpa badan/email/token; pesan galat generik; `database_url` redacted; Caddy menyamarkan `token` dan membuang `Referer` | Review kode; log Caddy diperiksa: 0 token | Belum ada uji otomatis redaksi; proxy/CDN lain di depan Caddy perlu aturan yang sama; log agregator pihak ketiga belum dikonfigurasi |
| Information disclosure | Ekspor bocor | Re-auth, rate limit, pemilik saja, TTL 1 jam, audit unduhan | Uji ekspor end-to-end | ZIP sempat ada di direktori sementara worker; TTL dapat diubah operator |
| Information disclosure | Enumerasi akun lewat waktu respons | Hash selalu dihitung; pencarian akun dan email berjalan setelah respons | Diukur: selisih median ≤ 34 ms (4 sampel per kasus, build debug) | Selisih kecil belum diuji statistik dengan sampel besar |
| **Denial of service** | Unggahan besar/berulang | Batas 15 MiB di HTTP + aplikasi, kuota akun 1 GiB (diperiksa ulang dengan baris pengguna terkunci), rate limit unggah 60/jam, body JSON 1 MiB | Uji 413/415; integrasi `parallel_uploads_cannot_exceed_the_quota` | Belum ada batas konkurensi global/WAF; bucket bersama menambah satu tulis DB per aksi dibatasi |
| DoS | Banjir login/registrasi | Rate limit IP+email sebelum Argon2 | Uji 429; uji bucket bersama dua instance API; uji beban lokal | Serangan terdistribusi berkapasitas besar masih dapat melampaui batas; kapasitas produksi belum diukur |
| DoS | Satu pengunjung menghabiskan jatah semua pengguna web | Web meneruskan `X-Forwarded-For` ke API | Unit `api.test.ts` + serangan diulang: IP lain tetap bisa masuk | Pengguna di balik satu NAT tetap berbagi jatah |
| DoS | Mengunci login satu korban dengan 10 percobaan salah per 15 menit | Sesi yang sudah masuk tidak terpengaruh; jatah pulih otomatis | Uji 429 per email | Diterima: harga dari pembatasan tebakan per akun |
| DoS | Ekspor besar atau job beracun mematikan worker | ZIP dialirkan lewat disk; job yang melewati `max_attempts` ditutup sebelum dijalankan | Integrasi `a_job_that_keeps_killing_the_worker_is_abandoned`; puncak 59 MiB untuk ekspor 60 MiB | Disk sementara harus cukup untuk kuota akun; belum diulang dengan batas RAM container |
| DoS | Scanner mati/backlog | Retry backoff, dead-letter, rekonsiliasi `scanning` macet, fail-closed | Unit worker | Belum ada alert backlog/scan failure |
| **Elevation of privilege** | CSRF pada aksi sensitif | `Origin` exact match + Fetch Metadata untuk semua metode tidak aman (kecuali token bearer tanpa cookie), `SameSite=Lax`, tanpa GET mutasi, re-auth | Uji CSRF 403 | Klien non-browser memakai token bearer atau mengirim `Origin` dengan benar |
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
- **Enumerasi akun.** Register/forgot selalu `202` dengan waktu respons setara; login salah seragam;
  sumber daya bukan milik → `404`; verifikasi email tidak membocorkan status
  akun.
- **Open redirect.** Parameter `next` hanya menerima path relatif internal.
- **Email bombing.** Rate limit `forgot:ip`/`forgot:email`; satu token aktif per
  pengguna; email reset hanya ke akun terverifikasi. Pendaftaran tetap bisa
  mengirim email verifikasi ke alamat orang lain, paling banyak 5 per jam.
- **Penghapusan akun yang salah sasaran.** Frasa konfirmasi persis + kata
  sandi + rate limit; akses dicabut seketika; status dapat dilacak.
- **Email hilang saat API mati mendadak.** Permintaan email dicatat di outbox (tanpa
  token). API mencoba sekali; bila gagal atau mati, worker mengulang sekitar
  20 menit dengan token baru. Kegagalan akhir memicu peringatan ke pengelola.
- **SSRF.** Tidak ada endpoint yang mengambil URL yang diberikan pengguna.
- **Penyalahgunaan storage.** Kuota per akun; objek yatim dibersihkan;
  rekonsiliasi mendeteksi objek hilang.

## 6. Temuan audit 23 Desember 2026

Audit kode internal ini bukan review independen. Keenam temuan sudah diperbaiki,
dan serangannya diulang secara lokal kecuali disebutkan lain.

| Tingkat | Temuan | Perbaikan |
|---|---|---|
| Tinggi | Semua pengunjung web berbagi satu jatah rate limit IP | Web meneruskan `X-Forwarded-For` |
| Sedang | Kata sandi penyerang bertahan setelah korban mendaftar ulang | Kata sandi terbaru berlaku dan diminta saat verifikasi |
| Sedang | Ekspor besar membuat worker kehabisan memori tanpa henti | ZIP lewat disk + batas percobaan ditegakkan; uji ulang dengan RAM 256 MiB belum |
| Rendah | Waktu respons membocorkan email terdaftar | Pekerjaan yang bergantung pada akun dipindah ke setelah respons |
| Rendah | Unggahan paralel melewati kuota | Kuota diperiksa ulang dengan penguncian baris |
| Rendah | Token reset/verifikasi tercatat di log Caddy | Filter log menyamarkan token |

## 7. Risiko residual dan prioritas sebelum beta publik

| Prioritas | Risiko | Tindakan |
|---|---|---|
| P0 | Bucket/IAM produksi salah konfigurasi | Uji staging dengan penyedia cloud nyata, canary objek privat, policy check otomatis (adapter S3 sudah lulus uji MinIO lokal: roundtrip, prefix, akses anonim ditolak) |
| P0 | Belum ada review keamanan independen | Pentest/peer review kompeten; 0 critical/high |
| P1 | Kapasitas limiter dan API baru diukur di satu mesin | Ulangi `scripts/load.mjs` di staging + pantau pool DB; pertimbangkan Redis bila bottleneck |
| P1 | `TRUST_PROXY_HOPS` terlalu kecil atau besar saat menambah CDN/load balancer | Uji di staging: `X-Forwarded-For` palsu tidak boleh mengubah jatah |
| P2 | Penyerang dengan blok IPv6 besar punya banyak jatah IP | Batas per email tetap berlaku; tambahkan batas per /48 atau WAF bila disalahgunakan |
| P1 | ClamAV/Resend belum diuji layanan nyata | Uji staging dengan daemon terkelola dan domain terverifikasi (Resend adapter sudah diuji terhadap server tiruan lokal) |
| P1 | Backup/restore produksi belum terbukti | Latihan restore lokal 22 Des 2026 lulus (16 tabel/182 baris + 4 objek SHA-256 identik); lanjutkan dengan backup penyedia/PITR/off-site, skenario mismatch, dan ukur RPO/RTO |
| P1 | Metrik belum terpasang | Worker mengirim email peringatan (`ALERT_EMAIL`), tetapi server yang mati total hanya terlihat dari pemantau uptime luar |
| P1 | XSS same-origin tetap bisa melakukan aksi | Pertahankan CSP ketat, escaping, review; pertimbangkan Trusted Types |
| P2 | Tanpa RLS | Pertimbangkan RLS PostgreSQL sebagai lapisan kedua |
| P2 | Retensi log aplikasi belum otomatis | Retensi audit/outbox/sesi/metadata sudah dijalankan worker; log aplikasi ikuti penyedia log |
| P2 | Verifikasi dua langkah opsional, kuncinya tersimpan tanpa enkripsi di DB | Wajibkan bagi pengelola; enkripsi kunci bila ada penyimpanan kunci |
| P2 | PDF terenkripsi tidak bisa diperiksa isinya | ClamAV menjadi satu-satunya pemeriksaan; unduhan selalu berupa lampiran |
