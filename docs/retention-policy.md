# Kebijakan retensi dan penghapusan data

> **Status: usulan teknis untuk beta.** Angka retensi di bawah adalah default
> yang disarankan dan diterapkan oleh tugas retensi worker (lihat §4), bukan
> kewajiban hukum yang sudah disetujui. Tinjau dengan penasihat hukum dan
> sesuaikan dengan UU PDP, PP 33/2026, kewajiban PSE, dan kontrak penyedia
> sebelum publikasi.

## 1. Prinsip

1. **Minimisasi** — simpan hanya data yang diperlukan untuk layanan.
2. **Terbatas waktu** — data tidak disimpan lebih lama dari yang dijelaskan.
3. **Dapat dihapus** — permintaan pengguna diproses segera secara logis, lalu
   fisik.
4. **Dapat dibuktikan** — penghapusan dan akses sensitif diaudit tanpa
   menyimpan konten.
5. **Backup bukan pengecualian permanen** — backup mengikuti siklus penyedia
   dan tidak dipakai untuk menghidupkan kembali data yang dihapus.

## 2. Jadwal retensi

### Data aplikasi

| Data | Retensi | Mekanisme |
|---|---|---|
| Akun aktif (email, hash sandi, zona waktu) | Selama akun aktif | — |
| Barang, dokumen, garansi, pengingat | Selama akun aktif; soft delete saat dihapus pengguna | `deleted_at`; akses langsung ditutup |
| Berkas fisik (`clean/`, `quarantine/`) | Sampai dokumen/akun dihapus | Worker menghapus objek; objek tanpa baris hanya dilaporkan (`unknown_files`) |
| Sesi | Idle 30 menit; absolut 24 jam; atau saat dicabut | Kueri menolak sesi kedaluwarsa; worker menghapus baris kedaluwarsa/dicabut yang berumur > 1 hari |
| Token verifikasi email | 24 jam / sekali pakai | Validasi `expires_at` + `used_at`; worker menghapus token kedaluwarsa > 1 hari |
| Token reset sandi | 30 menit / sekali pakai | Idem |
| Idempotency key | 24 jam | Validasi `expires_at`; worker menghapus yang kedaluwarsa |
| ZIP ekspor | `EXPORT_TTL_HOURS` (default 1 jam) | Worker menandai `expired` dan menghapus objek |
| Metadata permintaan ekspor | `EXPORT_METADATA_RETENTION_DAYS` (default 90 hari) | Worker menghapus baris terminal (`ready`/`failed`/`expired`) yang lebih tua; baris aktif tidak disentuh |
| Permintaan penghapusan akun | `DELETION_REQUEST_RETENTION_DAYS` (default 365 hari) setelah `completed`/`failed` | Worker menghapus baris terminal yang lebih tua; permintaan terbuka tidak disentuh |
| `audit_events` | `AUDIT_RETENTION_DAYS` (default 90 hari) | Worker menghapus baris lebih tua dari jendela retensi |
| `outbox_events` selesai | 30 hari | Worker menghapus baris dengan `processed_at` lebih tua |
| `outbox_events` dead-letter | 90 hari | Worker menghapus baris dengan `dead_at` lebih tua |
| `rate_limit_buckets` | 2 jam | Kunci berupa hash SHA-256 (`scope` + kunci); dibersihkan oleh limiter dan worker |
| Log aplikasi | 30 hari (usulan) | Bergantung penyedia log; belum dikonfigurasi |

### Data akun yang dihapus

Saat pengguna meminta penghapusan:

1. **Segera (transaksi):** `users.deleted_at` diisi, email dianonimkan
   (`deleted+{id}@deleted.invalid`), hash kata sandi dinonaktifkan, semua sesi
   dan token dicabut, ekspor dibatalkan, cookie dihapus. Semua akses berhenti.
2. **Asinkron (worker):** pengingat dibatalkan, tautan garansi–dokumen dilepas,
   barang/dokumen/garansi dihapus lunak, berkas dipindahkan ke `deleting` dan
   objek fisik dihapus, objek ekspor dihapus.
3. **Penyelesaian:** `deletion_requests.status = 'completed'` setelah tidak ada
   berkas/objek ekspor tersisa. Kegagalan permanen menjadi `failed` dengan kode
   alasan untuk ditindaklanjuti operator.

Yang **tetap** disimpan: baris `deletion_requests` (ID, status, waktu, kode
kegagalan) dan `audit_events` terkait (ID pseudonim, aksi, hasil). Keduanya
tidak memuat isi berkas, kata sandi, atau token, dan tunduk pada jadwal retensi
di atas.

### Backup

- Backup database dan objek mengikuti kebijakan penyedia (mis. PITR 7–30 hari).
- Backup dienkripsi dan aksesnya terpisah dari akun aplikasi.
- Penghapusan dari sistem aktif **tidak** menjamin penghapusan seketika dari
  backup; backup akan kedaluwarsa sesuai siklusnya dan tidak dipulihkan hanya
  untuk memenuhi permintaan akses.
- Target usulan: RPO ≤ 24 jam, RTO ≤ 8 jam — **belum terbukti** sampai latihan
  restore dilakukan (lihat [runbooks/disaster-recovery.md](runbooks/disaster-recovery.md)).

## 3. Pengecualian

Data dapat dipertahankan lebih lama bila:

- diwajibkan hukum (mis. sengketa, permintaan otoritas yang sah);
- diperlukan untuk keamanan/fraud (log audit minimal);
- terdapat persetujuan eksplisit dengan jangka waktu yang dijelaskan.

Pengecualian harus dicatat (alasan, dasar, pemilik, tanggal berakhir) dan
diinformasikan kepada pengguna bila relevan.

## 4. Pelaksanaan operasional

Saat ini penghapusan otomatis yang **sudah** berjalan:

- objek berkas saat dokumen/akun dihapus (worker);
- ekspor kedaluwarsa (worker/rekonsiliasi);
- objek ekspor yatim > 60 menit (rekonsiliasi);
- penyelesaian permintaan penghapusan akun (rekonsiliasi);
- **tugas retensi worker** (`worker::run_retention`): dijalankan saat worker
  start lalu setiap 6 jam. Tugas ini menghapus sesi kedaluwarsa/dicabut > 1
  hari, token verifikasi/reset kedaluwarsa > 1 hari, idempotency key
  kedaluwarsa, outbox selesai > 30 hari / dead-letter > 90 hari, `audit_events`
  lebih tua dari `AUDIT_RETENTION_DAYS`, metadata ekspor terminal lebih tua
  dari `EXPORT_METADATA_RETENTION_DAYS`, permintaan penghapusan akun terminal
  lebih tua dari `DELETION_REQUEST_RETENTION_DAYS`, dan `rate_limit_buckets`
  yang berumur > 2 jam. Setiap pernyataan idempoten dan hanya menyentuh baris
  yang sudah melewati jendela retensi; jumlah baris yang dihapus dicatat di log
  `retention`. Perilakunya diuji terhadap PostgreSQL nyata
  (`retention_job_prunes_aged_rows_and_keeps_active_ones`).

Konfigurasi (semua dibatasi 7–3650 hari oleh validasi settings):

| Variabel | Default | Mengatur |
|---|---|---|
| `AUDIT_RETENTION_DAYS` | `90` | Umur maksimum `audit_events` |
| `EXPORT_METADATA_RETENTION_DAYS` | `90` | Umur metadata ekspor terminal |
| `DELETION_REQUEST_RETENTION_DAYS` | `365` | Umur permintaan penghapusan akun terminal |

Belum berjalan otomatis (tugas operator):

- rotasi dan retensi log aplikasi (tergantung penyedia log);
- penghapusan objek `unknown_files` setelah pemulihan basis data.

Cadangan basis data harian ditimpa menurut tanggal, jadi data terhapus dapat bertahan
di cadangan hingga sekitar dua bulan ([server.md](server.md)).

Catatan operasional: jangan menurunkan `AUDIT_RETENTION_DAYS` di bawah
kebutuhan investigasi insiden yang sedang berjalan; jika ada investigasi,
naikkan sementara nilainya atau ekspor baris audit terkait sebelum jendela
retensi berakhir. Pembersihan berjalan tanpa batch besar; untuk tabel yang
sangat besar, pantau durasi dan indeks (`occurred_at`, `processed_at`,
`dead_at`) saat pertama kali dijalankan di produksi.

## 5. Hak pengguna

- **Akses & koreksi** — melalui halaman aplikasi.
- **Ekspor** — `/app/settings/privacy`, ZIP berumur pendek.
- **Penghapusan** — `/app/settings/privacy`, kata sandi + `HAPUS AKUN`.
- **Kontak** — alamat di variabel `CONTACT_EMAIL`.

## 6. Tinjauan

Kebijakan ini harus ditinjau:

- sebelum beta publik;
- setelah perubahan regulasi (UU PDP, PP 33/2026, aturan PSE);
- setelah insiden kebocoran;
- minimal setiap 12 bulan.

Perubahan harus dicatat dengan tanggal, alasan, dan penanggung jawab.
