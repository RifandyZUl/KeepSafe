# Runbook pemulihan bencana (DR)

> **Target belum terbukti.** RPO ≤ 24 jam dan RTO ≤ 8 jam adalah target desain
> untuk private beta, bukan jaminan. Latihan restore lokal 22 Desember 2026
> (lihat §8.1) baru membuktikan langkah dump/restore dasar terhadap container
> dan volume di satu host. Target baru sah setelah latihan terhadap backup
> penyedia/PITR dan off-site. Tidak ada jaminan HA atau SLA.

Perintah cadangan dan pemulihan untuk satu server ada di [server.md](../server.md).

## 1. Ruang lingkup

Mencakup kehilangan/kerusakan:

- PostgreSQL (metadata, outbox, audit);
- object storage (berkas `quarantine/`, `clean/`, `exports/`);
- konfigurasi/rahasia aplikasi;
- host/container atau region.

Tidak mencakup pemulihan perangkat pengguna atau penyedia email.

## 2. Target dan asumsi

| Metrik | Target usulan | Cara membuktikan |
|---|---|---|
| RPO (kehilangan data maksimum) | ≤ 24 jam | Waktu backup terakhir + PITR |
| RTO (waktu pulih) | ≤ 8 jam | Latihan restore penuh |
| Frekuensi backup DB | Harian + PITR bila tersedia | Jadwal penyedia |
| Frekuensi backup objek | Sesuai penyedia (versioning/replikasi) | Kebijakan bucket |
| Latihan restore | Sebelum beta, lalu per kuartal | Laporan latihan |

Asumsi: backup dienkripsi, akses terpisah dari akun aplikasi, dan tidak dapat
dihapus oleh kredensial aplikasi.

## 3. Prasyarat

- Daftar rahasia yang diperlukan (DATABASE_URL, kredensial S3, kunci Resend,
  kunci enkripsi backup) tersimpan di secret manager, bukan di repo.
- Akses ke penyedia backup dan konsol storage oleh minimal dua orang.
- Versi image/aplikasi terakhir (digest) dan file migrasi.
- Kontak penyedia dan jalur eskalasi.
- Salinan konfigurasi non-rahasia (Caddy, env names, ukuran pool).

## 4. Skenario dan langkah

### 4.1 Database rusak/hilang

1. **Hentikan** API dan worker untuk mencegah penulisan.
2. Pilih titik pemulihan: backup terakhir atau PITR sebelum kerusakan.
3. Pulihkan ke instance baru (jangan menimpa yang rusak sebelum bukti
   dikumpulkan).
4. Jalankan migrasi yang belum diterapkan (bila ada) dengan `RUN_MIGRATIONS`
   pada satu proses.
5. Verifikasi: jumlah pengguna/barang/dokumen, constraint, `schema_migrations`,
   dan tidak ada transaksi menggantung.
6. Arahkan `DATABASE_URL` ke instance pulih.
7. Jalankan rekonsiliasi: `run_reconcile` (lewat worker atau pemicu manual)
   untuk menandai berkas hilang/macet. Berkas pengguna yang tidak dikenal hanya
   dilaporkan (`unknown_files`), tidak dihapus.
8. Uji login, unggah, unduh, ekspor, hapus dengan akun uji.
9. Buka trafik dan pantau.

### 4.2 Object storage rusak/hilang

1. Hentikan worker.
2. Pulihkan bucket/objek dari backup/versioning ke bucket baru.
3. Pastikan bucket privat dan kredensial baru.
4. Bandingkan kunci objek dengan `file_objects`:
   - baris `available` tanpa objek → `failed`/`object_missing` (fail-closed);
   - objek tanpa baris → kandidat yatim; **jangan langsung hapus** sebelum
     investigasi.
5. Perbarui kredensial/konfigurasi, jalankan rekonsiliasi.
6. Uji unduhan berkas `available` dan ekspor.

### 4.3 Kehilangan host/container

1. Provision host baru dengan image digest yang sama.
2. Suntikkan rahasia dari secret manager.
3. Jalankan migrasi (sekali), lalu API, worker, web, edge.
4. Verifikasi health, login, unggah/unduh, ekspor.
5. Pulihkan data hanya bila volume/DB/storage ikut hilang.

### 4.4 Kehilangan rahasia

1. Rotasi semua rahasia yang terpapar (DB, S3, Resend, sesi).
2. Mencabut sesi pengguna bila kunci sesi/token berisiko (sesi disimpan sebagai
   hash; rotasi rahasia aplikasi tidak otomatis mencabutnya — lakukan eksplisit
   bila perlu).
3. Periksa akses tidak sah di log/audit.
4. Perbarui secret manager dan deployment.

## 5. Konsistensi DB ↔ objek setelah restore

Restore DB dan objek mungkin berasal dari waktu berbeda. Lakukan:

1. **Inventaris**: bandingkan `file_objects.object_key`/`quarantine_key` dengan
   daftar objek.
2. **Fail-closed**: berkas `available` tanpa objek → `failed` (`object_missing`),
   jangan pernah dibiarkan dapat diunduh.
3. **Scan macet**: `scanning` tanpa job aktif → `failed` (`scan_unavailable`).
4. **Hapus tertunda**: `deleting` tanpa job aktif → daftar ulang.
5. **Ekspor**: `ready` yang lewat TTL → `expired` dan objek dihapus.
6. **Penghapusan akun**: selesaikan `deletion_requests` yang semua objeknya
   sudah hilang; yang gagal ditandai untuk tindak lanjut.
7. Catat hasil rekonsiliasi (jumlah per kategori) dalam laporan latihan.

## 6. Verifikasi pasca-pemulihan

- [ ] `/health/live` dan `/health/ready` 200.
- [ ] Login akun uji; cookie sesi benar.
- [ ] Buat barang + garansi; status tanggal benar di zona waktu uji.
- [ ] Unggah PDF uji → `scanning` → `available`; unduh dengan header aman.
- [ ] EICAR dalam PDF valid → `rejected`.
- [ ] Ekspor → ZIP siap → unduh; setelah TTL → `410`.
- [ ] Hapus dokumen → akses 404; objek hilang setelah worker.
- [ ] Hapus akun uji → akses berhenti, `deletion_requests` selesai.
- [ ] Tidak ada 5xx berulang; backlog outbox kembali normal.
- [ ] Bucket tidak dapat diakses anonim.

## 7. Failback dan pembersihan

- Setelah sistem stabil, putuskan apakah instance pemulihan menjadi primer
  atau kembali ke infrastruktur semula.
- Hapus sumber daya sementara setelah backup bukti; jangan menghapus snapshot
  sebelum verifikasi selesai.
- Catat waktu, keputusan, dan penyimpangan dari target RPO/RTO.

## 8. Latihan

- Lakukan minimal satu restore penuh sebelum beta publik.
- Ulangi per kuartal atau setelah perubahan arsitektur/penyedia.
- Sertakan skenario objek hilang dan DB lebih lama dari objek (mismatch).
- Simpan laporan: tanggal, peserta, waktu mulai/selesai, RPO/RTO aktual,
  masalah, tindakan perbaikan.

### 8.1 Latihan lokal 22 Desember 2026

Skrip [`scripts/restore-drill.mjs`](../../scripts/restore-drill.mjs) dijalankan
terhadap stack Docker Compose lokal (`docker compose up -d`). Kolom hasil
menunjukkan run ulang final 22 Desember 2026 setelah rebuild image + smoke
(tanda kurung = run pertama pada hari yang sama):

| Langkah | Hasil |
|---|---|
| `pg_dump -Fc` database `keepsafe` di dalam `keepsafe-postgres-1`, disalin ke host | 55.777 byte (51.606 byte) |
| Restore ke database sementara `keepsafe_restore_drill_<acak>` via `pg_restore --no-owner --exit-on-error` | Berhasil |
| Bandingkan `count(*)` tiap tabel `public` sumber vs. hasil restore | 16 tabel, 182 baris (113), 0 selisih |
| Salin volume `keepsafe_storage-data` ke volume sementara, bandingkan manifes SHA-256 semua objek | 4 objek (2), 0 selisih |
| Bersihkan database + volume sementara | Berhasil |
| Total durasi | 14,8 detik (15,4) |

Laporan JSON disimpan di `BACKUP_DIR` (default `%TEMP%\keepsafe-restore-drill-<acak>`
di Windows). Catatan batasan: latihan ini memakai container PostgreSQL dan
volume lokal yang sama di satu host — **tidak** membuktikan backup penyedia,
PITR, salinan off-site, enkripsi backup, atau RPO ≤24 jam/RTO ≤8 jam. Latihan
belum mencakup skenario objek hilang atau DB lebih lama dari objek, dan belum
pernah dilakukan terhadap layanan terkelola.

## 9. Yang belum ada

- Backup otomatis dan PITR yang terkonfigurasi di lingkungan nyata.
- Enkripsi backup dengan kunci yang dikelola terpisah.
- Backup/versioning bucket storage di penyedia nyata.
- Otomatisasi provisioning dan pengujian restore di luar lokal.
- Pengukuran RPO/RTO aktual terhadap backup penyedia (latihan lokal 22 Des
  hanya membuktikan langkah dump/restore dasar).
- Latihan skenario mismatch DB ↔ objek dan objek hilang.
- Pemantauan kegagalan backup dan alert.
