# Peta data dan ROPA-lite

Dokumen ini memetakan data apa yang diproses KeepSafe, mengapa, di mana, siapa
yang dapat mengaksesnya, dan berapa lama disimpan. Ini adalah rancangan teknis
yang harus ditinjau penasihat hukum sebelum beta publik; bukan nasihat hukum.

## 1. Klasifikasi data

| Kelas | Contoh | Penanganan |
|---|---|---|
| **Publik** | Halaman landing, kebijakan hukum, teks bantuan | Boleh di-cache publik; tidak memuat data pengguna |
| **Internal** | Konfigurasi non-rahasia, metrik agregat, dokumentasi | Akses operator terbatas |
| **Pribadi (PII)** | Email, zona waktu, nama barang, merchant, harga, tanggal, metadata dokumen, log dengan ID | Akses berbasis pemilik/operator; tidak di log mentah |
| **Sensitif/rahasia** | Isi berkas dokumen, hash kata sandi, token sesi/reset, kredensial S3/Resend | Enkripsi transport; akses minimum; tidak pernah di log; token hanya hash |

KeepSafe **bukan** layanan untuk dokumen identitas (KTP/SIM/paspor), kesehatan,
keuangan sangat sensitif, atau data anak. Peringatan ini ditampilkan di
antarmuka unggah.

## 2. Inventaris tabel (PostgreSQL)

| Tabel | Data | Tujuan | Klasifikasi | Retensi (usulan) |
|---|---|---|---|---|
| `users` | id, email, password_hash, timezone, email_verified_at, last_login_at, created_at, updated_at, deleted_at | Akun & autentikasi | PII + rahasia | Aktif; setelah hapus: baris dianonimkan dan dipertahankan untuk pelacakan/audit (lihat kebijakan retensi) |
| `sessions` | id, user_id, token_hash, created_at, last_seen_at, expires_at, revoked_at | Sesi login | Rahasia (hash) | Sampai kedaluwarsa/dicabut; worker menghapus baris > 1 hari setelah kedaluwarsa/dicabut |
| `auth_tokens` | user_id, purpose, token_hash, expires_at, used_at | Verifikasi email & reset sandi | Rahasia (hash) | 24 jam / 30 menit; worker menghapus token kedaluwarsa > 1 hari |
| `items` | id, owner_user_id, name, description, purchased_on, price, currency, merchant, timestamps, deleted_at | Barang | PII | Selama akun aktif; soft delete; ikut terhapus saat akun dihapus |
| `file_objects` | id, owner_user_id, object_key, quarantine_key, status, original_filename_sanitized, content_type_verified, sha256, size_bytes, scan_result, scan_at, timestamps, deleted_at | Metadata & status berkas | PII + internal | Sampai dokumen/akun dihapus lalu objek fisik dibersihkan |
| `documents` | id, owner_user_id, title, category, notes, item_id, file_id, timestamps, deleted_at | Metadata dokumen | PII | Selama akun aktif; soft delete |
| `warranties` | id, owner_user_id, item_id, provider, start_date, end_date, terms, timestamps, deleted_at | Garansi | PII | Selama akun aktif; soft delete |
| `warranty_documents` | warranty_id, document_id, owner_user_id | Tautan garansi–dokumen | PII (relasi) | Selama keduanya ada; dihapus saat akun dihapus |
| `reminders` | id, owner_user_id, warranty_id, offset_days, scheduled_for, status, delivered_at, read_at, cancelled_at | Pengingat dalam aplikasi | PII | Selama akun aktif; dibatalkan saat garansi/akun dihapus |
| `idempotency_keys` | owner_user_id, endpoint, key, request_hash, response, expires_at | Mencegah duplikasi reservasi unggah | Internal (memuat respons dokumen) | 24 jam; worker menghapus yang kedaluwarsa |
| `outbox_events` | aggregate_type, aggregate_id, event_type, payload, attempts, timestamps, last_error | Konsistensi pekerjaan latar | Internal | 30 hari setelah diproses; 90 hari setelah dead-letter (dihapus worker) |
| `export_requests` | id, user_id, status, object_key, size_bytes, error_code, expires_at, timestamps | Ekspor data | PII + rahasia (ZIP) | ZIP maks 1 jam (default); metadata terminal 90 hari (`EXPORT_METADATA_RETENTION_DAYS`) |
| `deletion_requests` | id, user_id, scope, status, failure_reason_code, timestamps | Pelacakan penghapusan akun | PII minimal | 365 hari setelah selesai/gagal (`DELETION_REQUEST_RETENTION_DAYS`; untuk pembuktian) |
| `audit_events` | occurred_at, actor_user_id, action, aggregate_type, aggregate_id, request_id, outcome | Keamanan & forensik | PII minimal/pseudonim | 90 hari (`AUDIT_RETENTION_DAYS`; dihapus worker) |
| `rate_limit_buckets` | scope, bucket_key (SHA-256 hex dari scope + kunci), window_start, count | Rate limit bersama antar-instance API | Pseudonim (hash; tanpa email/IP mentah) | 2 jam; dibersihkan limiter & worker |

Objek di storage:

| Prefix | Isi | Retensi |
|---|---|---|
| `quarantine/{file_id}` | Berkas belum dipindai | Sampai pemindaian selesai; dihapus saat bersih/ditolak, atau oleh rekonsiliasi |
| `clean/{file_id}` | Berkas lolos pemindaian | Sampai dokumen/akun dihapus; objek yatim > 60 menit dibersihkan |
| `exports/{export_id}.zip` | Arsip ekspor | `EXPORT_TTL_HOURS` (default 1 jam), lalu dihapus worker |

Di peramban hanya ada dua cookie: cookie sesi (esensial, HttpOnly) dan `theme`
(preferensi mode gelap/terang, bukan data pribadi, 1 tahun, dibuat hanya saat tombol
tema ditekan).

## 3. Alur data

### Pengumpulan

- **Registrasi/login**: email, kata sandi (hanya hash yang disimpan), zona waktu.
- **Barang**: nama, deskripsi, tanggal pembelian, harga, mata uang, merchant —
  diisi pengguna.
- **Dokumen**: judul, kategori, catatan, tautan barang, berkas PDF/JPEG/PNG.
- **Garansi**: penyedia, tanggal mulai/berakhir, ketentuan, tautan dokumen.
- **Operasional**: log permintaan (tanpa PII), audit event, status pekerjaan.

### Penyimpanan dan akses

- PostgreSQL menyimpan metadata, hash, status, outbox, audit.
- Object storage privat menyimpan isi berkas dan ZIP ekspor.
- API mengakses keduanya dengan kredensial runtime; worker berbagi konfigurasi.
- Tidak ada akses langsung dari browser ke database/storage.
- Operator dengan akses infrastruktur secara teknis dapat membaca data
  (bukan E2EE); akses harus dibatasi, dicatat, dan melalui prosedur.

### Ekspor

ZIP dibuat worker berisi `metadata.json`, `items.csv`, `documents.csv`,
`warranties.csv`, `reminders.csv`, dan berkas `available`. Tautan unduhan
berlaku singkat, hanya untuk pemilik, dan setiap unduhan diaudit.

### Penghapusan

Soft delete menutup akses seketika. Worker menghapus objek fisik dan metadata
terkait. Baris `deletion_requests` dan `audit_events` dipertahankan minimal
sesuai kebijakan retensi untuk pembuktian. Backup mengikuti siklus penyedia
(lihat [retention-policy.md](retention-policy.md)).

### Log dan audit

Log aplikasi: `request_id`, metode, path, status, durasi; tanpa badan, query
string, email, token, atau isi berkas. Audit: aksi, aktor (ID), agregat,
`request_id`, hasil. Keduanya tidak memuat konten dokumen.

## 4. Pihak ketiga / subprosesor (rencana)

| Penyedia | Data | Lokasi | Status |
|---|---|---|---|
| Penyedia hosting/container | Seluruh data runtime | Ditentukan saat deployment | Belum dipilih |
| PostgreSQL terkelola | Metadata & hash | Region yang dipilih | Belum dipilih |
| Object storage S3-compatible | Berkas & ekspor | Region yang dipilih | Belum dipilih |
| Resend | Email, tautan token | Sesuai kebijakan Resend | Belum diuji produksi |
| Have I Been Pwned (Pwned Passwords) | 5 karakter pertama hash SHA-1 kata sandi (k-anonymity) + IP server; tanpa email/ID akun | Layanan publik pihak ketiga | Aktif bila `HIBP_ENABLED=true` (default produksi) |
| ClamAV | Isi berkas (diproses) | Self-hosted di jaringan privat | Belum diuji produksi |
| Monitoring/log (masa depan) | Log tanpa PII | Harus dievaluasi | Belum ada |

Setiap penyedia memerlukan due diligence, DPA/kontrak pemrosesan bila relevan,
dan pencatatan lokasi/transfer data. Jangan mengklaim data residency tertentu
tanpa konfigurasi dan bukti.

## 5. ROPA-lite

| Aktivitas | Data minimum | Tujuan | Akses | Dasar pemrosesan (usulan) | Retensi |
|---|---|---|---|---|---|
| Registrasi & login | Email, hash sandi, sesi | Menyediakan akun | Pengguna, layanan auth | Kontrak/layanan | Aktif + retensi akun |
| Simpan barang & garansi | Metadata barang/garansi | Mengelola inventaris & status | Pemilik | Kontrak/layanan | Aktif; hapus sesuai permintaan |
| Simpan & pindai berkas | Berkas, hash, metadata | Vault privat & keamanan | Pemilik, worker/pemindai | Kontrak/layanan + kepentingan sah keamanan | Aktif; purge saat dihapus |
| Pengingat | Tanggal, status | Notifikasi dalam aplikasi | Pemilik | Kontrak/layanan | Aktif |
| Ekspor data | Semua data pengguna | Hak portabilitas | Pemilik | Kewajiban hukum/permintaan pengguna | ZIP 1 jam |
| Penghapusan akun | ID, status | Hak penghapusan | Operator terbatas | Kewajiban hukum | 12 bulan (usulan) |
| Audit keamanan | Metadata aksi | Deteksi abuse/forensik | Operator terbatas | Kepentingan sah keamanan | 90 hari (usulan) |
| Email transaksional | Email, tautan token | Verifikasi/reset | Penyedia email | Kontrak/layanan | Sesuai TTL token |

## 6. Hak pengguna dan kanal

- **Akses/koreksi**: halaman barang, dokumen, garansi, dan pengaturan.
- **Portabilitas**: ekspor ZIP di `/app/settings/privacy`.
- **Penghapusan**: `/app/settings/privacy` dengan kata sandi + `HAPUS AKUN`.
- **Pertanyaan/keluhan**: alamat kontak placeholder
  `privasi@keepsafe.example` dan `keamanan@keepsafe.example` **wajib diganti**
  sebelum publikasi.
- **Kebocoran data**: ikuti [runbooks/incident-response.md](runbooks/incident-response.md);
  kewajiban notifikasi (termasuk tenggat 3×24 jam menurut UU PDP) harus
  dikonfirmasi dengan penasihat hukum.

## 7. Hal yang belum selesai

- Retensi log aplikasi (mengikuti penyedia log; tabel PostgreSQL sudah dibersihkan worker).
- DPIA formal, ROPA final, dan peninjauan UU PDP/PP 33/2026/PSE.
- Pencatatan lokasi hosting dan transfer lintas negara.
- Kebijakan backup dan retensi backup yang disetujui.
- Penggantian kontak placeholder dan penerbitan kebijakan hukum final.
