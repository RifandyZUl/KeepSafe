# Panduan kode KeepSafe

Dokumen ini menjelaskan isi repositori folder demi folder dan file demi file, lalu mengikuti
perjalanan data untuk setiap fitur. Setelah membacanya, Anda seharusnya bisa menjelaskan cara
kerja KeepSafe kepada orang lain dan tahu file mana yang harus dibuka saat ingin mengubah
sesuatu.

**Cara membacanya**

| Kebutuhan | Baca |
|---|---|
| Paham gambaran besarnya dalam 10 menit | Bagian 1 sampai 3 |
| Tahu fungsi setiap file | Bagian 4 sampai 9 |
| Paham mekanisme setiap fitur | Bagian 10 |
| Menyiapkan penjelasan untuk orang lain | Bagian 14 |

Alasan di balik keputusan desain tidak diulang di sini. Itu ada di
[architecture.md](architecture.md) dan folder [adr/](adr/).

**Daftar isi**

1. [KeepSafe dalam satu halaman](#1-keepsafe-dalam-satu-halaman)
2. [Istilah yang perlu dikenal](#2-istilah-yang-perlu-dikenal)
3. [Peta besar repositori](#3-peta-besar-repositori)
4. [File di folder utama](#4-file-di-folder-utama)
5. [Backend](#5-backend)
6. [Database](#6-database)
7. [Frontend web](#7-frontend-web)
8. [Aplikasi mobile](#8-aplikasi-mobile)
9. [Infra, skrip, CI, dan dokumen](#9-infra-skrip-ci-dan-dokumen)
10. [Alur kerja setiap fitur](#10-alur-kerja-setiap-fitur)
11. [Mekanisme keamanan](#11-mekanisme-keamanan)
12. [Menjalankan dan menguji](#12-menjalankan-dan-menguji)
13. [Mau mengubah sesuatu, buka file mana?](#13-mau-mengubah-sesuatu-buka-file-mana)
14. [Bahan untuk menjelaskan ke orang lain](#14-bahan-untuk-menjelaskan-ke-orang-lain)

---

## 1. KeepSafe dalam satu halaman

KeepSafe adalah arsip pribadi untuk nota, kartu garansi, dan buku manual. Pengguna mencatat
barang, mengunggah dokumennya, mengisi tanggal garansi, lalu mendapat pengingat di dalam
aplikasi 30, 14, dan 7 hari sebelum garansi berakhir.

Saat berjalan, sistemnya terdiri dari beberapa program:

```mermaid
flowchart LR
  B["Browser"] --> C["Caddy<br/>pintu masuk"]
  H["Aplikasi mobile"] --> C
  C -->|"/api/v1/..."| A["API<br/>Rust"]
  C -->|"halaman lain"| W["Web<br/>SvelteKit"]
  W -->|"ambil data"| A
  A --> P[("PostgreSQL")]
  A --> S[("Penyimpanan berkas")]
  K["Worker<br/>Rust"] --> P
  K --> S
  K --> V["ClamAV<br/>antivirus"]
```

Bayangkan sebuah kantor arsip:

| Program | Perannya di kantor | Tugas sebenarnya |
|---|---|---|
| **Caddy** | Resepsionis | Menerima semua permintaan dan mengarahkannya ke API atau web |
| **Web** | Petugas loket | Menyusun halaman yang dilihat pengguna |
| **API** | Petugas arsip | Memeriksa izin, menjalankan aturan, membaca dan menulis data |
| **Worker** | Petugas belakang | Mengerjakan yang lama: memindai virus, membuat ekspor, mengirim pengingat, membersihkan data lama |
| **PostgreSQL** | Buku register | Menyimpan semua catatan, termasuk antrean tugas worker |
| **Penyimpanan berkas** | Lemari arsip | Menyimpan isi PDF, JPG, dan PNG |
| **ClamAV** | Pemeriksa barang | Memindai berkas sebelum boleh masuk lemari |

Tiga gagasan ini menjelaskan sebagian besar kodenya:

1. **API menjawab cepat, worker mengerjakan yang lama.** API menulis tugas ke tabel
   `outbox_events`, lalu worker mengambilnya. Keduanya tidak pernah berbicara langsung.
2. **Berkas dianggap berbahaya sampai terbukti bersih.** Berkas baru masuk karantina dan tidak
   bisa diunduh sebelum lolos pemindaian. Kalau pemindai mati, berkas tetap ditahan.
3. **Setiap data punya pemilik.** Data milik orang lain dijawab `404`, seolah tidak ada.

---

## 2. Istilah yang perlu dikenal

| Istilah | Arti sederhananya |
|---|---|
| **API** | Pintu data. Program lain meminta dan mengirim data lewat alamat seperti `GET /api/v1/items` |
| **Endpoint / rute** | Satu alamat di API dengan satu tugas |
| **Handler** | Fungsi yang menerima permintaan di satu endpoint |
| **Crate** | Satu paket kode Rust. Backend terdiri dari lima crate |
| **Trait / port** | Daftar kemampuan yang dibutuhkan, tanpa menyebut siapa pelaksananya. Contoh: "bisa menyimpan berkas" |
| **Adapter** | Pelaksana sebuah port. Contoh: penyimpanan di disk lokal atau di S3 |
| **DTO** | Bentuk data yang masuk dan keluar dari API |
| **Migrasi** | File SQL bernomor yang membangun struktur database |
| **Transaksi** | Beberapa perubahan database yang berhasil semua atau batal semua |
| **Outbox** | Tabel antrean tugas. Tugas ditulis dalam transaksi yang sama dengan datanya, jadi tidak bisa hilang di tengah jalan |
| **Idempoten** | Aman diulang: dikerjakan dua kali, hasilnya tetap sama |
| **Hash** | Sidik jari satu arah. Dari hash, nilai aslinya tidak bisa dibaca kembali |
| **Sesi** | Bukti bahwa seseorang sudah login |
| **Cookie `HttpOnly`** | Cookie yang tidak bisa dibaca JavaScript |
| **Bearer token** | Token login yang dikirim lewat header `Authorization`, dipakai aplikasi mobile |
| **CSRF** | Serangan yang memakai cookie korban dari situs lain |
| **Rate limit** | Batas jumlah percobaan dalam jangka waktu tertentu |
| **Soft delete** | Data ditandai terhapus lewat kolom `deleted_at`, barisnya masih ada |
| **SSR** | Halaman disusun di server, lalu dikirim sebagai HTML jadi |
| **Load function** | Fungsi SvelteKit yang mengambil data sebelum halaman tampil |
| **Fail-closed** | Kalau ada yang rusak, sistem memilih menolak |

---

## 3. Peta besar repositori

```text
keepsafe/
├── backend/                 API dan worker (Rust)
│   ├── apps/
│   │   ├── api/             program API: rute, handler, middleware, tes integrasi
│   │   └── worker/          program worker: putaran kerja di latar belakang
│   ├── crates/
│   │   ├── domain/          aturan murni, tanpa database dan jaringan
│   │   ├── application/     langkah setiap fitur (use case) dan pekerjaan worker
│   │   └── infra/           sambungan ke dunia luar: DB, S3, ClamAV, email
│   └── migrations/          struktur database
├── frontend/                situs web (SvelteKit)
│   ├── src/lib/             kode bersama: pemanggil API, format, komponen
│   ├── src/routes/          halaman; struktur folder = alamat URL
│   └── e2e/                 tes lewat browser sungguhan
├── mobile/                  aplikasi ponsel (Expo / React Native), baru bisa membaca
├── infra/                   konfigurasi produksi (deploy/) dan demo online (demo/)
├── scripts/                 uji asap, uji gangguan, uji beban, latihan pemulihan
├── docs/                    dokumentasi
├── .github/workflows/       pemeriksaan otomatis di GitHub
└── compose.yaml             menyalakan semuanya di komputer sendiri
```

Folder berikut muncul saat proyek dipakai. Isinya dibuat otomatis, tidak masuk Git, dan tidak
perlu dipelajari: `backend/target/`, `node_modules/`, `frontend/.svelte-kit/`,
`frontend/build/`, `mobile/.expo/`, dan `var/`. Khusus `var/`, jangan asal dihapus: folder itu
menampung data lokal, termasuk cadangan database.

---

## 4. File di folder utama

| File | Fungsi |
|---|---|
| `README.md` | Halaman depan proyek: fitur, arsitektur ringkas, cara menjalankan |
| `compose.yaml` | Menyalakan `postgres`, `clamav`, `api`, `worker`, `web`, dan `caddy` di komputer sendiri, port 8088. API menjalankan migrasi, worker tidak |
| `.env.example` | Contoh semua pengaturan beserta penjelasannya. Salin menjadi `.env` untuk menjalankan tanpa Docker |
| `vercel.json` | Pengaturan demo online di Vercel |
| `.gitignore` | Daftar file yang tidak boleh masuk Git, misalnya `.env` |
| `.gitattributes` | Memaksa akhir baris Unix untuk `.sh` dan `.sql`. Ini penting karena SQLx mencocokkan sidik jari file migrasi |
| `LICENSE` | Lisensi MIT |

---

## 5. Backend

### 5.1 Aturan lapisan

```mermaid
flowchart LR
  APPS["apps<br/>api dan worker"] --> INFRA["infra<br/>sambungan luar"]
  INFRA --> APP["application<br/>langkah fitur"]
  APP --> DOM["domain<br/>aturan murni"]
```

Panah berarti "boleh memakai". Arahnya tidak pernah dibalik.

| Lapisan | Pertanyaan yang dijawab | Contoh |
|---|---|---|
| `domain` | Apa aturannya? | "Garansi segera berakhir jika sisa harinya 30 atau kurang" |
| `application` | Apa langkah-langkahnya? | "Simpan garansi, lalu buat pengingatnya dalam satu transaksi" |
| `infra` | Dengan alat apa? | "Simpan berkas ke S3" |
| `apps` | Lewat pintu mana? | "`POST /api/v1/warranties`" |

Dengan pemisahan ini, `application` hanya tahu "ada tempat menyimpan berkas". Mengganti disk
lokal dengan S3 cukup lewat pengaturan, tanpa mengubah satu pun fitur.

### 5.2 File di `backend/`

| File | Fungsi |
|---|---|
| `Cargo.toml` | Daftar crate di workspace dan versi pustaka bersama |
| `Cargo.lock` | Versi persis setiap pustaka. Dibuat otomatis |
| `Dockerfile` | Membuat dua image dari satu proses build: `api` dan `worker`. Keduanya berjalan tanpa hak root |
| `.dockerignore` | File yang tidak ikut ke proses build Docker |

Setiap crate juga punya `Cargo.toml` sendiri yang berisi nama dan pustaka yang dipakainya:
`backend/apps/api/Cargo.toml`, `backend/apps/worker/Cargo.toml`,
`backend/crates/domain/Cargo.toml`, `backend/crates/application/Cargo.toml`, dan
`backend/crates/infra/Cargo.toml`.

### 5.3 `backend/crates/domain/src/`: aturan murni

Tidak ada database, jaringan, atau file di sini. Karena itu, lapisan ini paling mudah diuji dan
paling cocok dibaca pertama.

| File | Isi |
|---|---|
| `lib.rs` | Mendaftarkan modul dan mendefinisikan `ValidationIssue` (nama isian + pesan kesalahan) |
| `user.rs` | Merapikan dan memeriksa email, aturan kata sandi (15 sampai 256 karakter, bukan kata sandi umum), daftar zona waktu yang didukung |
| `file.rs` | Aturan berkas: batas 15 MiB, kategori dokumen, status berkas, pengenalan jenis dari isi (*magic bytes*), penolakan PDF yang memuat skrip atau lampiran, pembersihan nama file |
| `warranty.rs` | Menghitung status garansi dan sisa hari. `reminder_slots` menentukan tanggal pengingat 30, 14, dan 7 hari, dan melewati tanggal yang sudah lampau |
| `pagination.rs` | Membuat dan membaca penanda halaman berikutnya (`cursor`) |

Status garansi **tidak disimpan** di database. Nilainya dihitung dari tanggal akhir setiap kali
dibaca, jadi tidak bisa basi:

| Keadaan | Status |
|---|---|
| Tanggal akhir kosong | `unknown` |
| Hari ini sudah melewati tanggal akhir | `expired` |
| Sisa 0 sampai 30 hari | `expiring_soon` |
| Sisa lebih dari 30 hari | `active` |

### 5.4 `backend/crates/application/src/`: langkah setiap fitur

Inilah inti aplikasi. Kalau ingin tahu "apa yang sebenarnya terjadi saat tombol X ditekan",
jawabannya hampir selalu ada di folder ini.

**File pendukung**

| File | Isi |
|---|---|
| `lib.rs` | Mendaftarkan modul |
| `ports.rs` | Enam kemampuan yang dibutuhkan dari luar: `ObjectStorage`, `MalwareScanner`, `Mailer`, `PasswordHasher`, `BreachedPasswordChecker`, `RateLimiter` |
| `context.rs` | `Services`, yaitu kotak peralatan berisi koneksi database, keenam kemampuan di atas, dan konfigurasi. Hampir setiap fungsi fitur menerimanya. `enforce_rate_limit` dan `reject_breached_password` juga di sini |
| `error.rs` | `AppError`: satu bentuk kesalahan dengan kode, pesan, dan status HTTP |
| `dto.rs` | Bentuk semua data masuk dan keluar. `double_option` membedakan "isian tidak dikirim" dari "isian sengaja dikosongkan" saat mengubah data |
| `util.rs` | Pembuat token acak, SHA-256, batas jumlah baris per halaman, format harga |
| `audit.rs` | Mencatat peristiwa penting ke `audit_events` tanpa data pribadi. Kegagalannya tidak menggagalkan fitur utama |

**File fitur**

| File | Fungsi di dalamnya |
|---|---|
| `auth.rs` | `register`, `verify_email`, `login`, `authenticate_session`, `logout`, `me`, `forgot_password`, `reset_password`, `change_password`, `list_sessions`, `revoke_sessions`, `reauthenticate` |
| `items.rs` | Barang: daftar dengan pencarian, buat, lihat, ubah, hapus, dan pembaca harga |
| `documents.rs` | Dokumen: `begin_upload`, `upload_content`, `get_document_status`, `download_document`, ubah, hapus, daftar |
| `warranties.rs` | Garansi: buat, lihat, ubah, hapus, serta tautkan dan lepas dokumen. Pengingat diselaraskan setiap kali garansi dibuat atau diubah |
| `reminders.rs` | Kotak masuk pengingat dan `mark_read` |
| `dashboard.rs` | Angka ringkasan dan lima garansi terdekat |
| `privacy.rs` | Meminta, melihat, dan mengunduh ekspor data; meminta penghapusan akun |

**`worker/`: pekerjaan latar belakang**

| File | Isi |
|---|---|
| `worker/mod.rs` | `run_once`: mengambil paling banyak 10 tugas, menyalurkannya ke file di bawah, mengatur percobaan ulang, dan menutup tugas yang gagal terus |
| `worker/scan.rs` | Memindai berkas, lalu memindahkannya dari karantina atau menolaknya |
| `worker/files.rs` | Menghapus berkas secara fisik |
| `worker/export.rs` | Menyusun ZIP ekspor di disk sementara |
| `worker/account.rs` | Menghapus isi akun yang diminta dihapus |
| `worker/reminders.rs` | Menandai pengingat yang tanggalnya sudah tiba menurut zona waktu pengguna |
| `worker/maintenance.rs` | `run_reconcile` memperbaiki keadaan yang tersangkut. `run_retention` membuang data lama |

### 5.5 `backend/crates/infra/src/`: sambungan ke dunia luar

| File | Isi |
|---|---|
| `lib.rs` | Mendaftarkan modul |
| `settings.rs` | Membaca variabel lingkungan dan menolak menyala jika pengaturan produksi tidak aman. `build_services` memilih adapter lalu merakit `Services` |
| `db.rs` | Koneksi PostgreSQL, migrasi, dan cek kesiapan |
| `storage.rs` | `LocalStorage` (disk) dan `S3Storage` |
| `scanner.rs` | `BuiltinScanner` (pemeriksaan struktur saja) dan `ClamAvScanner` (pemeriksaan struktur, lalu antivirus) |
| `mail.rs` | `FileMailer` (menulis file `.eml`, untuk lokal) dan `ResendMailer` (mengirim sungguhan) |
| `security.rs` | Hash kata sandi dengan Argon2id |
| `breach.rs` | Memeriksa apakah kata sandi pernah bocor lewat Have I Been Pwned. Hanya lima karakter awal hash yang dikirim |
| `rate_limit.rs` | Pembatas percobaan di memori atau di PostgreSQL |
| `observability.rs` | Format log. Di produksi berupa JSON |

### 5.6 `backend/apps/api/src/`: pintu HTTP

| File | Isi |
|---|---|
| `main.rs` | Titik mulai API: baca pengaturan, jalankan migrasi bila diminta, sambungkan database, rakit layanan, dengarkan permintaan |
| `lib.rs` | **Daftar semua rute.** File terbaik untuk melihat apa saja yang bisa dilakukan API |
| `state.rs` | `AppState`, data yang dibagikan ke semua handler |
| `middleware.rs` | `guard`, pemeriksaan yang dilewati setiap permintaan: nomor permintaan, pencegahan CSRF, header keamanan, dan log. Pembuat cookie sesi juga di sini |
| `extract.rs` | Pengambil data dari permintaan. `AuthUser` memastikan pengguna sudah login, `ClientIp` mencari alamat asli pengunjung, `ApiJson` dan `ApiQuery` membaca isi permintaan |
| `error.rs` | Mengubah `AppError` menjadi jawaban JSON yang seragam |

**`handlers/`** sengaja tipis: menerima permintaan, memanggil `application`, mengembalikan
jawaban.

| File | Rute (semua berawalan `/api/v1`) |
|---|---|
| `handlers/mod.rs` | Pembantu unduhan dan jawaban untuk alamat yang tidak ada |
| `handlers/health.rs` | `/health/live` (proses hidup) dan `/health/ready` (siap melayani) |
| `handlers/auth.rs` | `/auth/register`, `/auth/verify-email`, `/auth/login`, `/auth/token`, `/auth/logout`, `/auth/me`, `/auth/password/forgot`, `/auth/password/reset`, `/auth/password/change`, `/auth/sessions`, `/auth/sessions/revoke` |
| `handlers/items.rs` | `/items`, `/items/{id}` |
| `handlers/documents.rs` | `/documents`, `/documents/{id}`, `/documents/{id}/content`, `/documents/{id}/status` |
| `handlers/warranties.rs` | `/warranties`, `/warranties/{id}`, `/warranties/{id}/documents` |
| `handlers/reminders.rs` | `/reminders`, `/reminders/{id}/read` |
| `handlers/privacy.rs` | `/dashboard`, `/privacy/export`, `/privacy/export/{id}`, `/privacy/export/{id}/download`, `/privacy/delete-account` |

Bentuk lengkap permintaan dan jawabannya ada di [openapi.yaml](openapi.yaml).

### 5.7 `backend/apps/api/tests/api/`: tes integrasi

Tes ini memakai PostgreSQL sungguhan lewat `TEST_DATABASE_URL`. Tanpa variabel itu, tesnya
dilewati.

| File | Yang diuji |
|---|---|
| `main.rs` | Mendaftarkan semua file tes |
| `common.rs` | Alat bantu: membuat aplikasi uji, pengguna, dan permintaan |
| `journey.rs` | Perjalanan lengkap pengguna |
| `audit_regressions.rs` | Celah dari audit keamanan tidak muncul lagi |
| `bearer.rs` | Login dengan token untuk aplikasi mobile |
| `breached_passwords.rs` | Penolakan kata sandi yang pernah bocor |
| `failure_modes.rs` | Perilaku saat pemindai atau penyimpanan gagal |
| `rate_limiting.rs` | Pembatas percobaan |
| `retention.rs` | Pembersihan data lama |
| `schema_upgrade.rs` | Pembaruan struktur database |

### 5.8 `backend/apps/worker/src/main.rs`: program worker

Isinya satu putaran yang berjalan terus:

```mermaid
flowchart TD
  T["Tunggu WORKER_POLL_SECONDS<br/>bawaan 2 detik"] --> R{"Baru menyala, atau<br/>sudah 6 jam?"}
  R -->|ya| RET["run_retention<br/>buang data lama"]
  R -->|tidak| ONCE
  RET --> ONCE["run_once<br/>tugas antrean dan pengingat"]
  ONCE --> Q{"Putaran kelipatan<br/>WORKER_RECONCILE_EVERY?"}
  Q -->|"ya, bawaan tiap 15"| REC["run_reconcile<br/>perbaiki yang tersangkut"]
  Q -->|tidak| T
  REC --> T
```

Dengan pengaturan bawaan, perbaikan berjalan kira-kira setiap 30 detik (15 putaran × 2 detik).
Saat diminta berhenti, worker menyelesaikan putaran yang sedang berjalan lebih dulu.

---

## 6. Database

Strukturnya dibangun dua file di `backend/migrations/`:

| File | Isi |
|---|---|
| `0001_init.sql` | Semua tabel utama |
| `0002_rate_limit_buckets.sql` | Tabel penghitung rate limit |

**Migrasi yang sudah pernah dijalankan tidak boleh diubah.** SQLx menyimpan sidik jarinya dan
menolak menyala jika berbeda. Untuk mengubah struktur, buat file baru bernomor berikutnya.

```mermaid
erDiagram
  users ||--o{ sessions : "login"
  users ||--o{ auth_tokens : "tautan email"
  users ||--o{ items : "memiliki"
  items ||--o{ warranties : "punya"
  items |o--o{ documents : "opsional"
  documents ||--|| file_objects : "isi berkas"
  warranties ||--o{ reminders : "menghasilkan"
  warranties ||--o{ warranty_documents : ""
  documents ||--o{ warranty_documents : ""
```

| Tabel | Isi |
|---|---|
| `users` | Akun: email, hash kata sandi, waktu verifikasi, zona waktu |
| `sessions` | Sesi login. Yang disimpan hanya hash tokennya |
| `auth_tokens` | Token verifikasi email dan reset kata sandi, juga berupa hash |
| `items` | Barang: nama, harga, tanggal beli, toko |
| `documents` | Keterangan dokumen: judul, kategori, catatan, dan barang terkait (boleh kosong) |
| `file_objects` | Berkas fisiknya: lokasi, ukuran, sidik jari, status pemindaian |
| `warranties` | Garansi: penyedia, tanggal mulai dan akhir, ketentuan |
| `warranty_documents` | Penghubung garansi dan dokumen |
| `reminders` | Jadwal pengingat dan statusnya |
| `idempotency_keys` | Mencegah dokumen ganda saat permintaan unggah terkirim dua kali |
| `outbox_events` | Antrean tugas worker |
| `export_requests` | Permintaan ekspor data |
| `deletion_requests` | Permintaan penghapusan akun |
| `audit_events` | Catatan peristiwa keamanan |
| `rate_limit_buckets` | Hitungan percobaan |

Hal yang layak diperhatikan:

- **Pemilik dijaga database juga.** Relasi antar-tabel memakai pasangan `(id, owner_user_id)`.
  Dokumen milik A tidak bisa ditempel ke barang milik B, sekalipun kodenya keliru.
- **`documents` dan `file_objects` dipisah** karena keterangan dokumen dan berkas fisiknya punya
  siklus hidup berbeda.
- **Tanggal pembelian dan garansi bertipe `DATE`**, tanpa jam, sehingga tidak bergeser karena
  zona waktu.

---

## 7. Frontend web

### 7.1 Dua cara halaman berbicara dengan API

```mermaid
flowchart LR
  subgraph S["Di server SvelteKit"]
    L["+page.server.ts<br/>load dan form login"] --> SA["lib/server/api.ts"]
  end
  subgraph P["Di browser"]
    K["Komponen .svelte<br/>simpan, ubah, hapus"] --> CA["lib/api.ts"]
  end
  SA --> API["API Rust"]
  CA --> API
```

- **Membaca data** terjadi di server. Fungsi `load` di `+page.server.ts` memanggil API, lalu
  halaman dikirim sudah berisi.
- **Mengubah data** di dalam aplikasi terjadi di browser lewat `lib/api.ts`. Setelah berhasil,
  halaman memanggil `invalidateAll()` agar data dimuat ulang.
- **Halaman login dan sejenisnya** memakai *form action* di server.

### 7.2 Arti nama file SvelteKit

| Nama | Arti |
|---|---|
| `+page.svelte` | Tampilan halaman |
| `+page.server.ts` | Pengambilan data dan form action, hanya berjalan di server |
| `+layout.svelte` | Bingkai yang membungkus semua halaman di bawahnya |
| `+layout.server.ts` | Data untuk bingkai |
| `+server.ts` | Endpoint tanpa tampilan |
| `+error.svelte` | Halaman kesalahan |
| `(nama)` | Pengelompokan saja, tidak muncul di URL |
| `[id]` | Bagian URL yang berubah-ubah |

### 7.3 File di `frontend/`

| File | Fungsi |
|---|---|
| `package.json` | Pustaka, perintah npm, dan alias `#lib` yang menunjuk ke `src/lib` |
| `package-lock.json` | Versi persis setiap pustaka. Dibuat otomatis |
| `vite.config.ts` | Pengaturan build, kebijakan keamanan konten (CSP), dan penerusan `/api/v1` ke port 8080 saat pengembangan |
| `tsconfig.json` | Pengaturan TypeScript |
| `playwright.config.ts` | Tes E2E di Edge, Firefox, dan WebKit |
| `Dockerfile` | Image produksi web |
| `.dockerignore` | File yang tidak ikut ke proses build Docker |
| `static/logo.svg` | Logo |
| `static/robots.txt` | Meminta mesin pencari tidak mengindeks `/app/` dan `/api/` |

### 7.4 `frontend/src/`

| File | Fungsi |
|---|---|
| `app.html` | Kerangka HTML terluar |
| `app.css` | Tailwind, warna mode terang dan gelap, serta kelas bersama seperti `btn` dan `card` |
| `app.d.ts` | Tipe data yang dititipkan pada setiap permintaan |
| `env.ts` | Daftar variabel lingkungan yang dipakai web |
| `hooks.server.ts` | **Penjaga setiap permintaan.** Untuk `/app/...`, sesi dicek ke `/auth/me`; jika tidak sah, dialihkan ke `/login`. Juga memasang tema dan header keamanan |

### 7.5 `frontend/src/lib/`: kode bersama

| File | Fungsi |
|---|---|
| `api.ts` | Pemanggil API dari browser |
| `server/api.ts` | Pemanggil API dari server: meneruskan cookie dan alamat asli pengunjung. `safeNext` mencegah pengalihan ke situs lain |
| `types.ts` | Bentuk data dari API, harus sejalan dengan `openapi.yaml` |
| `format.ts` | Format tanggal, ukuran, harga, dan sisa hari dalam bahasa Indonesia |
| `labels.ts` | Menerjemahkan status dan kategori menjadi teks, warna, dan ikon |
| `password.ts` | Pemeriksaan kata sandi baru di form |
| `upload.ts` | Pemeriksaan awal berkas dan `putFile`, pengunggah dengan persentase |
| `warranty.ts` | `mainWarranty`: memilih satu garansi utama untuk kartu arsip |

Pasangan tesnya ada di sebelahnya: `format.test.ts`, `labels.test.ts`, `password.test.ts`,
`upload.test.ts`, `warranty.test.ts`, dan `server/api.test.ts`.

**`components/`**

| File | Fungsi |
|---|---|
| `Brand.svelte` | Logo dan nama |
| `DocumentUploader.svelte` | Form unggah lengkap: pilih atau seret berkas, kemajuan, menunggu pemindaian, melanjutkan setelah koneksi putus |
| `Icon.svelte` | Semua ikon |
| `NavBar.svelte` | Bilah navigasi mengambang yang bersembunyi saat digulir |
| `ProgressBar.svelte` | Bilah kemajuan |
| `StatusBadge.svelte` | Label status berwarna |
| `ThemeToggle.svelte` | Tombol mode terang dan gelap |

### 7.6 `frontend/src/routes/`: halaman

**Umum**

| File | Fungsi |
|---|---|
| `+layout.svelte` | Bingkai terluar: huruf, CSS, indikator perpindahan halaman |
| `+error.svelte` | Halaman kesalahan |
| `logout/+server.ts` | Keluar dari akun |

**`(site)/`: halaman publik**

| File | URL |
|---|---|
| `(site)/+layout.svelte` | Bingkai: navigasi dan footer |
| `(site)/+page.svelte` | `/` halaman depan |
| `(site)/legal/privacy/+page.svelte` | `/legal/privacy` |
| `(site)/legal/terms/+page.svelte` | `/legal/terms` |

**`(auth)/`: masuk dan daftar.** Bingkainya `(auth)/+layout.svelte`. Setiap halaman punya
tampilan dan form action.

| Folder | URL | File |
|---|---|---|
| `(auth)/login/` | `/login` | `+page.svelte`, `+page.server.ts` |
| `(auth)/register/` | `/register` | `+page.svelte`, `+page.server.ts` |
| `(auth)/verify-email/` | `/verify-email` | `+page.svelte`, `+page.server.ts` |
| `(auth)/forgot-password/` | `/forgot-password` | `+page.svelte`, `+page.server.ts` |
| `(auth)/reset-password/` | `/reset-password` | `+page.svelte`, `+page.server.ts` |

**`(app)/app/`: di balik login.** Bingkainya `(app)/app/+layout.svelte` dengan data dari
`(app)/app/+layout.server.ts`.

| Folder | URL | File |
|---|---|---|
| `(app)/app/` | `/app` dasbor | `+page.svelte`, `+page.server.ts` |
| `(app)/app/items/` | `/app/items` daftar dan pencarian | `+page.svelte`, `+page.server.ts` |
| `(app)/app/items/new/` | `/app/items/new` | `+page.svelte` |
| `(app)/app/items/[id]/` | `/app/items/...` detail barang | `+page.svelte`, `+page.server.ts`, dan komponen di bawah |
| `(app)/app/documents/` | `/app/documents` daftar dan unggah | `+page.svelte`, `+page.server.ts` |
| `(app)/app/documents/[id]/` | `/app/documents/...` detail dokumen | `+page.svelte`, `+page.server.ts`, dan komponen di bawah |
| `(app)/app/reminders/` | `/app/reminders` | `+page.svelte`, `+page.server.ts` |
| `(app)/app/settings/security/` | `/app/settings/security` kata sandi dan sesi | `+page.svelte`, `+page.server.ts` |
| `(app)/app/settings/privacy/` | `/app/settings/privacy` ekspor dan hapus akun | `+page.svelte`, `+page.server.ts` |

Komponen halaman **detail barang**:

| File | Fungsi |
|---|---|
| `ArchiveCard.svelte` | Kartu arsip: rincian barang, stempel status, garis waktu pengingat |
| `EditItemForm.svelte` | Form ubah barang |
| `NewWarrantyForm.svelte` | Form tambah garansi |
| `WarrantyCard.svelte` | Satu garansi beserta aksinya |
| `WarrantyFields.svelte` | Isian garansi yang dipakai bersama form tambah dan ubah |
| `warranty-form.ts` | Mengubah isian form menjadi data untuk API |

Komponen halaman **detail dokumen**:

| File | Fungsi |
|---|---|
| `EditDocumentForm.svelte` | Form ubah keterangan dokumen |
| `ReuploadForm.svelte` | Unggah ulang bila berkas belum diterima atau pemindaiannya gagal |
| `StatusNotice.svelte` | Penjelasan status berkas |
| `WarrantyLinks.svelte` | Menautkan dan melepas dokumen dari garansi |

### 7.7 `frontend/e2e/`: tes lewat browser

| File | Fungsi |
|---|---|
| `helpers.ts` | Alat bantu, termasuk pemeriksaan aksesibilitas |
| `journey.spec.ts` | Perjalanan pengguna dari awal sampai akhir |
| `public.spec.ts` | Halaman publik |

---

## 8. Aplikasi mobile

Aplikasi Expo ini memakai API yang sama dengan web, dan baru bisa **membaca**: masuk, dasbor,
barang, pengingat, dan keluar. Alamat server wajib diisi di `mobile/.env.local`. Cara
mencobanya ada di [mobile.md](mobile.md).

| File di `mobile/` | Fungsi |
|---|---|
| `package.json`, `package-lock.json` | Pustaka dan perintah |
| `app.json` | Nama, ikon, dan pengaturan aplikasi |
| `metro.config.js` | Pengaturan pembungkus kode, termasuk akses ke `frontend/src/lib` |
| `tsconfig.json` | TypeScript dan alias: `@/` ke `mobile/src`, `#lib/` ke `frontend/src/lib` |
| `.env.example` | Contoh alamat server sendiri |
| `.gitignore` | File yang tidak masuk Git |
| `assets/icon.png`, `assets/icon-foreground.png` | Ikon aplikasi |

**`mobile/src/app/`: layar.** Seperti web, struktur folder menentukan alamat.

| File | Fungsi |
|---|---|
| `_layout.tsx` | Akar aplikasi. Menampilkan layar masuk atau isi aplikasi tergantung ada tidaknya sesi |
| `sign-in.tsx` | Layar masuk |
| `(app)/_layout.tsx` | Tumpukan layar setelah masuk |
| `(app)/(tabs)/_layout.tsx` | Empat tab di bawah layar |
| `(app)/(tabs)/index.tsx` | Dasbor |
| `(app)/(tabs)/items.tsx` | Daftar barang, paling banyak 100 terbaru, dan pencarian |
| `(app)/(tabs)/reminders.tsx` | Pengingat |
| `(app)/(tabs)/account.tsx` | Info akun dan tombol keluar |
| `(app)/items/[id].tsx` | Detail barang |

**File lain di `mobile/src/`**

| File | Fungsi |
|---|---|
| `components/archive-card.tsx` | Kartu arsip versi ponsel |
| `components/ui.tsx` | Komponen dasar: teks, kartu, tombol, label, pemberitahuan |
| `lib/api.ts` | Pemanggil API dengan Bearer token dan batas waktu 40 detik |
| `lib/session.tsx` | Menyimpan token di Keychain (iOS) atau Keystore (Android), masuk, dan keluar |
| `lib/use-api.ts` | Mengambil data setiap layar dibuka. Jawaban `401` membuat pengguna keluar otomatis |
| `lib/theme.ts` | Warna terang dan gelap, disamakan dengan web |
| `shared.d.ts` | Tipe pengganti agar kode web bisa dipakai di sini |

---

## 9. Infra, skrip, CI, dan dokumen

### 9.1 `infra/deploy/`: contoh produksi

| File | Fungsi |
|---|---|
| `Caddyfile` | Aturan pintu masuk: `/api/v1` ke API, sisanya ke web, batas ukuran permintaan, token disamarkan di log |
| `compose.prod.yaml` | Susunan satu server: HTTPS, PostgreSQL, ClamAV, cadangan harian, dengan S3 dan Resend |
| `compose.rehearsal.yaml` | Pengganti lokal untuk S3 dan Resend, dipakai saat gladi |

### 9.2 `infra/demo/`: demo online

Seluruh sistem dimasukkan ke satu container yang hanya bisa dibaca. Penjelasannya di
[demo.md](demo.md).

| File | Fungsi |
|---|---|
| `Dockerfile` | Membungkus semuanya dalam satu image |
| `Dockerfile.dockerignore` | File yang tidak ikut ke build demo |
| `Caddyfile` | Memblokir perubahan data dan mengganti sesi setiap pengunjung dengan satu sesi demo |
| `start.sh` | Menyalakan semua program. Mode `bake` mengisi data contoh saat image dibuat |
| `seed.mjs` | Membuat enam barang contoh |
| `roll.sql` | Menggeser tanggal supaya data contoh selalu terlihat baru |

### 9.3 `scripts/`

| File | Fungsi |
|---|---|
| `smoke.mjs` | Memeriksa seluruh sistem yang sedang menyala lewat HTTP |
| `fault-drill.mjs` | Sengaja mematikan database, penyimpanan, dan worker, lalu memastikan sistem pulih |
| `load.mjs` | Mengukur pengaruh banjir login terhadap permintaan biasa |
| `restore-drill.mjs` | Latihan mencadangkan dan memulihkan data |
| `check-openapi.mjs` | Memastikan `openapi.yaml` cocok dengan rute di `lib.rs` |
| `prod-rehearsal.sh` | Gladi konfigurasi produksi di komputer sendiri |
| `mock-resend.mjs` | Tiruan layanan email untuk gladi |
| `stack.mjs` | Alat bantu bersama untuk `fault-drill.mjs` dan `load.mjs` |

### 9.4 `.github/workflows/`

| File | Kapan | Isi |
|---|---|---|
| `ci.yml` | Push ke `main` dan pull request | Cari rahasia yang bocor, tes Rust, web, dan mobile, audit pustaka, pindai image, cocokkan OpenAPI |
| `codeql.yml` | Push ke `main`, pull request, dan mingguan | Analisis keamanan kode TypeScript. Kode Rust belum termasuk |
| `nightly.yml` | Setiap malam | Smoke test, E2E, pemindaian ZAP, uji gangguan, uji beban, latihan pemulihan, gladi produksi |
| `release.yml` | Saat tag versi `v*` didorong | Membuat dan menandatangani image. Belum pernah dijalankan |

### 9.5 `docs/`

| File | Isi |
|---|---|
| `panduan-kode.md` | Dokumen ini |
| `architecture.md` | Arsitektur dan alasan teknisnya |
| `development.md` | Menjalankan tanpa Docker, konfigurasi, perintah tes |
| `deployment.md` | Memasang ke server |
| `demo.md` | Cara kerja demo online |
| `rumah.md` | Memakai KeepSafe dari komputer sendiri lewat HTTPS |
| `mobile.md` | Aplikasi mobile |
| `openapi.yaml` | Kontrak resmi API |
| `data-map.md` | Data apa disimpan di mana |
| `retention-policy.md` | Berapa lama data disimpan |
| `security-checklist.md` | Daftar periksa keamanan |
| `threat-model.md` | Ancaman dan penangkalnya |
| `test-plan.md` | Rencana pengujian |
| `release-gates.md` | Syarat sebelum dibuka untuk umum |
| `adr/0001-modular-monolith.md` | Keputusan: susunan aplikasi dan satu alamat publik |
| `adr/0002-storage-state-machine.md` | Keputusan: karantina dan pemindaian berkas |
| `adr/0003-auth-sessions.md` | Keputusan: login dan sesi |
| `adr/0004-privacy-export-deletion.md` | Keputusan: ekspor dan penghapusan akun |
| `adr/0005-frontend-same-origin.md` | Keputusan: web satu alamat dengan API |
| `runbooks/incident-response.md` | Langkah saat terjadi insiden |
| `runbooks/disaster-recovery.md` | Langkah memulihkan data |
| `images/` | Tangkapan layar README: `beranda.png`, `dasbor.png`, `dasbor-gelap.png`, `barang.png`, `detail-barang.png`, `pengingat.png`, `ponsel.png` |

---

## 10. Alur kerja setiap fitur

### 10.1 Membuka halaman, contohnya detail barang

```mermaid
sequenceDiagram
  participant B as Browser
  participant W as Web (SvelteKit)
  participant A as API
  participant D as PostgreSQL
  B->>W: GET /app/items/123 + cookie
  W->>A: GET /auth/me (hooks.server.ts)
  A->>D: cari hash token sesi
  A-->>W: data pengguna
  W->>A: GET barang, garansi, dokumen (bersamaan)
  A->>D: ambil data milik pengguna ini
  A-->>W: JSON
  W-->>B: halaman HTML yang sudah berisi
```

1. `hooks.server.ts` menanyakan ke API apakah sesinya sah. Jika tidak, browser dialihkan ke
   `/login?next=...`.
2. `load` di `items/[id]/+page.server.ts` meminta tiga data sekaligus.
3. Di API, setiap permintaan melewati `guard`, lalu `AuthUser`, lalu handler, lalu fungsi di
   `application`.
4. Setiap kueri menyertakan pemilik. Barang orang lain menghasilkan `404`.

### 10.2 Menyimpan perubahan, contohnya tambah barang

1. `items/new/+page.svelte` memanggil `api('POST', '/items', ...)` dari `lib/api.ts`.
2. `guard` di `middleware.rs` memastikan permintaan berasal dari situs sendiri.
3. `handlers/items.rs` memanggil `create_item` di `application/src/items.rs`.
4. `create_item` memeriksa semua isian sekaligus. Jika ada yang salah, jawabannya `422` berisi
   daftar isian yang bermasalah, dan form menampilkannya di tempat yang tepat.
5. Jika benar, barang disimpan, peristiwa dicatat di `audit_events`, dan browser pindah ke
   halaman barang.

### 10.3 Daftar akun dan verifikasi email

1. Form di `(auth)/register` memanggil `POST /auth/register`.
2. `register` di `auth.rs` memeriksa isian, batas percobaan, dan kebocoran kata sandi, lalu
   membuat hash Argon2id.
3. API **selalu** menjawab `202` dengan pesan yang sama. Pekerjaan sisanya berjalan di latar
   belakang, sehingga orang lain tidak bisa menebak apakah sebuah email sudah terdaftar.
4. Email berisi tautan `/verify-email?token=...` yang berlaku 24 jam.
5. Pengguna memasukkan kata sandi dari pendaftaran terakhir untuk menyelesaikan verifikasi.

Kenapa kata sandi diminta lagi? Supaya orang yang lebih dulu mendaftar dengan email Anda tidak
ikut memegang akun yang Anda verifikasi.

### 10.4 Login dan sesi

1. `POST /auth/login` memeriksa batas percobaan per alamat IP dan per email.
2. Kata sandi dicocokkan. Untuk email yang tidak dikenal, hash palsu tetap dihitung agar lama
   jawabannya tidak membocorkan apa pun.
3. API membuat token acak 256-bit. Browser menerima tokennya di cookie `HttpOnly`, database
   hanya menyimpan hash SHA-256-nya.
4. Pada setiap permintaan, `authenticate_session` menghitung hash token lalu mencarinya.
5. Sesi berakhir setelah 30 menit tanpa kegiatan, atau paling lama 24 jam.

**Mobile** memakai `POST /auth/token`. Pemeriksaannya sama, tetapi token dikembalikan di isi
jawaban, disimpan di penyimpanan aman ponsel, dan dikirim sebagai `Authorization: Bearer`.

**Lupa kata sandi:** tautan berlaku 30 menit, dan reset mencabut semua sesi. **Ganti kata
sandi** mencabut semua sesi lain, sedangkan sesi yang sedang dipakai tetap hidup.

### 10.5 Mengunggah dokumen

Ini alur terpenting karena memperlihatkan kerja sama API, database, dan worker.

```mermaid
sequenceDiagram
  participant B as Browser
  participant A as API
  participant D as PostgreSQL
  participant S as Penyimpanan
  participant K as Worker
  participant V as Pemindai
  B->>A: POST /documents (judul, kategori)
  A->>D: buat dokumen, status pending_upload
  A-->>B: id dokumen
  B->>A: PUT /documents/ID/content (isi berkas)
  A->>A: periksa ukuran, jenis asli, kuota
  A->>S: simpan di quarantine/
  A->>D: status scanning + tugas scan.requested
  A-->>B: 202 diterima
  loop sampai selesai
    B->>A: GET /documents/ID/status
  end
  K->>D: ambil tugas
  K->>S: baca dari karantina
  K->>V: pindai
  K->>S: salin ke clean/, hapus karantina
  K->>D: status available
```

| Langkah | File |
|---|---|
| Form dan pemantauan status | `DocumentUploader.svelte`, `lib/upload.ts` |
| Memesan tempat | `begin_upload` di `documents.rs` |
| Menerima isi | `upload_content` di `documents.rs` |
| Mengenali jenis berkas | `detect_content_type` di `domain/src/file.rs` |
| Memindai | `worker/scan.rs`, `infra/src/scanner.rs` |

**Perjalanan status berkas**

```mermaid
stateDiagram-v2
  [*] --> pending_upload
  pending_upload --> scanning: berkas diterima
  pending_upload --> rejected: jenis tidak didukung
  scanning --> available: bersih
  scanning --> rejected: virus atau isi tidak sah
  scanning --> failed: pemindai mati terus
  failed --> scanning: unggah ulang
  available --> deleting: dihapus
  deleting --> deleted
```

Diagram ini memuat jalur utama saja.

- **Dua langkah, bukan satu,** supaya unggahan yang putus bisa dilanjutkan tanpa membuat
  dokumen baru. `Idempotency-Key` mencegah dokumen ganda saat langkah pertama terulang.
- **Jenis berkas dibaca dari isinya.** Mengganti nama `virus.exe` menjadi `nota.pdf` tidak
  menolong.
- **Status dan tugas pindai ditulis dalam satu transaksi,** jadi tidak ada berkas yang menunggu
  tanpa tugas.
- **Unduhan lewat API,** hanya untuk berkas `available`, dan selalu sebagai lampiran.

### 10.6 Bagaimana worker mengerjakan antrean

1. API menulis satu baris ke `outbox_events`, misalnya `scan.requested`.
2. `run_once` mengambil paling banyak 10 baris dengan `FOR UPDATE SKIP LOCKED`. Kalau ada dua
   worker, keduanya tidak mengambil tugas yang sama.
3. Baris dikunci 90 detik. Kalau worker mati di tengah jalan, kuncinya kedaluwarsa dan tugas
   diambil lagi.
4. Berhasil: ditandai selesai. Gagal sementara: dicoba lagi dengan jeda yang makin panjang,
   paling lama 300 detik. Setelah 5 percobaan (8 untuk penghapusan), tugas ditutup. Pemindaian,
   ekspor, atau penghapusan akun lalu ditandai gagal, sedangkan penghapusan berkas diantrekan
   lagi oleh `run_reconcile`.

| Jenis tugas | Dikerjakan oleh |
|---|---|
| `scan.requested` | `worker/scan.rs` |
| `file.delete_requested` | `worker/files.rs` |
| `export.requested` | `worker/export.rs` |
| `account.delete_requested` | `worker/account.rs` |

### 10.7 Garansi dan pengingat

Contoh: garansi berakhir 31 Desember.

1. `create_warranty` menyimpan garansi dan, dalam transaksi yang sama, membuat tiga pengingat:
   1 Desember, 17 Desember, dan 24 Desember. Tanggal yang sudah lewat tidak dibuat.
2. Pengingat menunggu dengan status `scheduled`.
3. Setiap putaran, `deliver_due_reminders` membandingkan jadwal dengan tanggal hari ini **di
   zona waktu pengguna**. Yang sudah tiba menjadi `delivered`.
4. Pengingat tampil di `/app/reminders`. Setelah ditandai, statusnya `read`.

Jika tanggal garansi diubah, pengingat lama yang tidak cocok dibatalkan dan yang baru dibuat.
Jika garansi atau barangnya dihapus, pengingatnya ikut dibatalkan.

Pengingat hanya tampil di dalam aplikasi, bukan lewat email atau notifikasi ponsel.

### 10.8 Menghapus barang

Dalam satu transaksi, `delete_item` menandai barang dan garansinya terhapus, membatalkan
pengingat, dan melepas tautan. **Dokumennya tidak ikut terhapus**, hanya dilepas dari barang.

### 10.9 Ekspor data

1. Pengguna memasukkan kata sandi lagi di `/app/settings/privacy`.
2. `request_export` membuat permintaan. Hanya boleh ada satu yang aktif.
3. Worker menyusun ZIP di disk, bukan di memori, supaya ekspor besar tidak membuatnya mati.
4. Isinya `metadata.json` (data lengkap), `items.csv`, `documents.csv`, `warranties.csv`, dan
   folder `files/` berisi berkas yang sudah lolos pemindaian.
5. Unduhan berlaku 1 jam, lalu berkasnya dihapus.

### 10.10 Menghapus akun

1. Pengguna mengetik `HAPUS AKUN` dan memasukkan kata sandi.
2. Saat itu juga, dalam satu transaksi: email diganti nilai anonim, kata sandi dimatikan, semua
   sesi dicabut, ekspor dihanguskan, dan tugas untuk worker dibuat.
3. Worker menghapus isi akun dan mengantrekan penghapusan setiap berkas.
4. `run_reconcile` menandai permintaan selesai setelah semua berkas benar-benar hilang.

### 10.11 Perbaikan dan pembersihan otomatis

**`run_reconcile`**, kira-kira tiap 30 detik, memperbaiki keadaan yang tersangkut:

| Keadaan | Tindakan |
|---|---|
| Ekspor kedaluwarsa | Ditutup dan dihapus |
| Penghapusan akun yang berkasnya sudah habis | Ditandai selesai |
| Berkas `available` yang isinya hilang | Ditandai gagal |
| Pemindaian lebih dari 15 menit yang tugasnya sudah tidak ada | Ditandai gagal |
| Penghapusan berkas lebih dari 5 menit yang tugasnya sudah tidak ada | Diantrekan lagi |
| Berkas tanpa catatan berumur lebih dari 60 menit | Dihapus |

**`run_retention`**, saat menyala dan tiap 6 jam, membuang data lama:

| Data | Disimpan |
|---|---|
| Sesi dan token | 1 hari setelah berakhir |
| Tugas antrean selesai / gagal | 30 / 90 hari |
| Catatan audit dan riwayat ekspor | 90 hari |
| Riwayat penghapusan akun | 365 hari |
| Hitungan rate limit | 2 jam |

---

## 11. Mekanisme keamanan

| Ancaman | Penangkal | Letak |
|---|---|---|
| Database bocor | Kata sandi berupa Argon2id, token sesi berupa hash | `security.rs`, `auth.rs` |
| Tebak kata sandi | Batas percobaan per IP dan per email | `rate_limit.rs`, `context.rs` |
| Kata sandi yang pernah bocor | Pemeriksaan Have I Been Pwned | `breach.rs` |
| Menebak siapa yang punya akun | Jawaban seragam dan hash palsu | `auth.rs` |
| Pencurian sesi lewat JavaScript | Cookie `HttpOnly` dan CSP | `middleware.rs`, `vite.config.ts` |
| CSRF | Pemeriksaan asal permintaan, cookie `SameSite=Lax` | `middleware.rs` |
| Membuka data orang lain | Filter pemilik di kueri dan relasi berpasangan di database | `application/`, `0001_init.sql` |
| Berkas berbahaya | Karantina, cek isi, ClamAV | `file.rs`, `scanner.rs`, `worker/scan.rs` |
| Sesi tertinggal terbuka | Kata sandi diminta lagi untuk ekspor dan hapus akun | `reauthenticate` di `auth.rs` |
| Salah konfigurasi produksi | Program menolak menyala | `settings.rs` |

Saat pendukungnya rusak, sebagian besar sistem memilih **menolak**: pemindai mati berarti
berkas ditahan, dan rate limiter error berarti permintaan ditolak. Pengecualian yang disengaja
adalah pemeriksaan kata sandi bocor. Jika layanan luarnya mati, pemeriksaan dilewati agar orang
tetap bisa mendaftar.

**Yang tidak dijanjikan:** KeepSafe bukan enkripsi end-to-end. Pengelola server bisa membaca
berkas.

---

## 12. Menjalankan dan menguji

Dengan Docker, dari folder utama:

```powershell
docker compose up --build
```

Buka <http://localhost:8088>. Pertama kali, ClamAV perlu beberapa menit untuk mengunduh data
virus, dan selama itu unggahan tertahan di status `scanning`. Email tidak benar-benar dikirim.
Untuk melihat tautan verifikasi:

```powershell
docker compose exec api sh -c 'cat /data/mail/*.eml'
```

| Tujuan | Perintah | Dari folder |
|---|---|---|
| Tes backend | `cargo test` | `backend/` |
| Cek tipe web | `npm run check` | `frontend/` |
| Tes unit web | `npm test` | `frontend/` |
| Tes lewat browser | `npm run test:e2e` | `frontend/` |
| Cek kontrak API | `node scripts/check-openapi.mjs` | folder utama |

Tanpa `TEST_DATABASE_URL`, tes integrasi backend dilewati, jadi hasil "lulus" belum berarti
semuanya diuji. Uji asap (`scripts/smoke.mjs`) memerlukan sistem yang sedang menyala dan
beberapa variabel. Persiapan lengkapnya ada di [development.md](development.md).

---

## 13. Mau mengubah sesuatu, buka file mana?

| Perubahan | File |
|---|---|
| Jadwal pengingat 30/14/7 hari | `domain/src/warranty.rs`, lalu `STAGES` di `ArchiveCard.svelte` dan `archive-card.tsx` |
| Teks atau warna status | `frontend/src/lib/labels.ts` (dipakai web dan mobile) |
| Warna tema | `frontend/src/app.css` dan `mobile/src/lib/theme.ts` |
| Aturan kata sandi | `domain/src/user.rs` dan `frontend/src/lib/password.ts` |
| Lama sesi, kuota, masa ekspor | Variabel di `.env.example` |
| Batas percobaan | `infra/src/rate_limit.rs` |
| Isi email | `application/src/auth.rs` |
| Halaman depan | `frontend/src/routes/(site)/+page.svelte` |
| Tujuan penyimpanan atau layanan email | `STORAGE_DRIVER` dan `MAIL_DRIVER` di pengaturan |

**Menambah kolom baru pada barang**, contohnya nomor seri, menyentuh semua lapisan secara
berurutan:

1. Buat migrasi baru `0003_...sql` di `backend/migrations/`.
2. Tambahkan kolom di `application/src/dto.rs`.
3. Perbarui kueri dan pemeriksaan di `application/src/items.rs`.
4. Sertakan di `application/src/worker/export.rs` agar ikut diekspor.
5. Perbarui `docs/openapi.yaml` dan `frontend/src/lib/types.ts`.
6. Tambahkan isian di `items/new/+page.svelte` dan `EditItemForm.svelte`, lalu tampilkan di
   `ArchiveCard.svelte`.
7. Tambahkan tes di `backend/apps/api/tests/api/`.

**Menambah endpoint baru:** tulis fungsinya di `application`, buat handler, daftarkan di
`apps/api/src/lib.rs`, tulis di `openapi.yaml`, lalu jalankan `check-openapi.mjs`.

---

## 14. Bahan untuk menjelaskan ke orang lain

**Versi 30 detik**

> KeepSafe menyimpan nota dan kartu garansi, lalu mengingatkan sebelum garansi habis. Situsnya
> dibuat dengan SvelteKit, mesinnya dengan Rust, datanya di PostgreSQL. Setiap berkas dipindai
> virus dulu sebelum bisa diunduh, dan setiap orang hanya bisa melihat datanya sendiri.

**Versi 5 menit, urut seperti ini**

1. Tunjukkan diagram di [bagian 1](#1-keepsafe-dalam-satu-halaman) dan pakai perumpamaan
   kantor arsip.
2. Ikuti satu berkas dari diunggah sampai tersedia ([bagian 10.5](#105-mengunggah-dokumen)).
   Alur ini memperlihatkan hampir semua bagian sistem.
3. Jelaskan kenapa worker dipisah: pengguna tidak perlu menunggu pemindaian, dan tugas tidak
   hilang saat ada program yang mati.
4. Tunjukkan empat lapisan backend ([bagian 5.1](#51-aturan-lapisan)).
5. Tutup dengan batasannya: bukan enkripsi end-to-end, belum diaudit pihak independen, dan
   pengingat hanya ada di dalam aplikasi.

**Pertanyaan yang mungkin muncul**

| Pertanyaan | Jawaban |
|---|---|
| Kenapa worker tidak dipanggil langsung oleh API? | Kalau worker sedang mati, panggilannya hilang. Dengan antrean di database, tugas menunggu sampai worker hidup lagi |
| Kenapa antreannya di PostgreSQL, bukan Redis atau RabbitMQ? | Data dan tugas bisa ditulis dalam satu transaksi, dan tidak ada layanan tambahan yang harus dirawat |
| Apa yang terjadi kalau antivirus mati? | Tugas dicoba lagi beberapa kali, lalu berkas ditandai gagal dan bisa diunggah ulang. Berkas tidak pernah lolos tanpa dipindai |
| Kenapa data orang lain dijawab 404, bukan 403? | 403 membocorkan bahwa datanya ada |
| Kenapa browser tidak memegang token? | Cookie `HttpOnly` tidak bisa dibaca JavaScript, jadi skrip jahat tidak bisa mencurinya |
| Lalu kenapa mobile memakai token? | Aplikasi ponsel punya penyimpanan aman sendiri dan tidak terkena CSRF |
| Apakah bisa melayani lebih banyak pengguna? | API, web, dan worker bisa dijalankan lebih dari satu, asalkan berkas disimpan di S3 dan rate limit di PostgreSQL |

**Urutan membaca kode untuk pemula**

1. `backend/crates/domain/src/warranty.rs`: aturan murni, pendek, dan mudah dipahami.
2. `backend/apps/api/src/lib.rs`: semua kemampuan API dalam satu layar.
3. `backend/crates/application/src/items.rs`: satu fitur utuh yang sederhana.
4. `frontend/src/routes/(app)/app/items/[id]/+page.server.ts`: cara halaman mengambil data.
5. `backend/crates/application/src/documents.rs` dan `worker/scan.rs`: alur yang paling rumit,
   dibaca terakhir.
