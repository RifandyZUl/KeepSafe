# ADR 0002 — Siklus hidup berkas: karantina, pemindaian fail-closed, dan outbox transaksional

- **Status:** Diterima
- **Tanggal:** 2026-12-17

## Konteks

PostgreSQL dan object storage tidak dapat berbagi transaksi. Unggahan pengguna
adalah masukan tidak tepercaya (bisa berupa malware, polyglot, atau berkas
rusak). PRD mewajibkan: hanya PDF/JPEG/PNG hingga 15 MiB, validasi *magic
bytes*, karantina → pindai → `available`/`rejected`/`failed`, pemindaian
fail-closed, tanpa bucket publik/presigned URL, dan EICAR tidak pernah menjadi
`available`.

## Keputusan

### State machine eksplisit

`file_objects.status`:

```
pending_upload ──(PUT valid)──▶ scanning ──▶ available
      │                            ├──────▶ rejected   (malware_detected, content_invalid)
      │                            └──────▶ failed     (scan_unavailable, object_missing, macet)
      ├──(PUT 415)──▶ rejected (content_type_unsupported)
      └──(PUT ulang hanya dari pending_upload/failed)

dokumen/akun dihapus ──▶ deleting ──(worker)──▶ deleted
```

### Dua wilayah objek + ekspor

- `quarantine/{file_id}` — hanya untuk berkas belum tepercaya.
- `clean/{file_id}` — hanya ditulis worker setelah pemindai menyatakan bersih.
- `exports/{export_id}.zip` — arsip ekspor sementara ber-TTL.

Kunci objek tidak pernah dikirim ke klien. Tidak ada bucket publik dan tidak
ada presigned URL; semua unduhan diproksikan API setelah pemeriksaan pemilik
dan status `available`.

### Verifikasi di server

- Ukuran diperiksa di lapisan HTTP (`Content-Length` dan pembacaan badan
  dengan batas `UPLOAD_MAX_BYTES + 1`) serta ulang di lapisan aplikasi
  (`min(UPLOAD_MAX_BYTES, 15 MiB)`), ditambah kuota akun.
- *Magic bytes* menentukan jenis konten (`application/pdf`, `image/jpeg`,
  `image/png`). Header `Content-Type` klien diabaikan. Nama berkas dari
  `X-File-Name` (percent-decoded) disanitasi; ekstensi diselaraskan dengan jenis
  terverifikasi.
- Berkas ditulis ke karantina, lalu baris `file_objects` diubah menjadi
  `scanning` dan event `scan.requested` ditulis **dalam transaksi yang sama**.
- `scan.requested` ditangani worker: membaca objek karantina, menjalankan
  pemindai (`clamav` di produksi; `builtin` di pengembangan hanya memeriksa
  struktur + pola EICAR), lalu:
  - bersih → tulis `clean/{file_id}`, ubah status ke `available` secara
    bersyarat (`WHERE status = 'scanning' AND deleted_at IS NULL`), hapus objek
    karantina;
  - malware/struktur tidak valid → `rejected` + `scan_result`, hapus kedua
    objek;
  - galat sementara → lempar untuk retry dengan backoff eksponensial
    (5s…300s). Setelah `max_attempts` habis, event di-*dead-letter* dan berkas
    menjadi `failed`/`scan_unavailable`.

### Penghapusan

- `DELETE /documents/{id}` menghapus lunak dokumen dalam transaksi, menandai
  `file_objects` sebagai `deleting`, dan menulis `file.delete_requested`.
  Akses langsung tertutup (kueri baca menyaring `deleted_at IS NULL`).
- `handle_file_delete` menghapus objek `clean/` dan `quarantine/` (tidak ada
  dianggap sukses) lalu menandai `deleted`. Idempoten.

### Rekonsiliasi

`run_reconcile` berkala: `available` tanpa objek `clean/` → `failed`
(`object_missing`), pulih saat objek ditemukan lagi; `scanning` macet > 15 menit tanpa job aktif → `failed`
(`scan_unavailable`); `deleting` macet > 5 menit tanpa job aktif → daftar ulang;
objek `exports/` yatim > 60 menit dihapus, berkas pengguna hanya dilaporkan; ekspor kedaluwarsa dibersihkan.

## Alternatif yang dipertimbangkan

- **Upload langsung ke S3 dengan presigned PUT.** Ditolak untuk rilis ini:
  membocorkan kredensial/URL sementara, menyulitkan penegakan batas ukuran dan
  magic bytes sebelum data masuk bucket, serta memerlukan webhook/notifikasi
  storage untuk memicu pemindaian.
- **Pemindaian sinkron di request unggah.** Ditolak: waktu respons tidak
  terprediksi (ClamAV bisa lambat), dan kegagalan scanner akan menggantung
  koneksi pengguna.
- **Transaksi dua fase/queue eksternal.** Ditolak: outbox PostgreSQL sudah
  memberikan jaminan at-least-once tanpa komponen baru.

## Konsekuensi

- Positif: tidak ada jalur di mana berkas yang belum lolos pemindaian dapat
  diunduh; status selalu dapat diaudit; kegagalan apa pun berakhir di status
  aman (`failed`/`rejected`).
- Negatif: terdapat jendela eventual consistency (`scanning`) yang harus
  ditangani UI dengan polling. Berkas di buffer memori API/worker hingga 15 MiB
  per operasi; untuk beban tinggi, aliran streaming ke storage perlu
  dipertimbangkan.
- Integrasi dengan ClamAV dan S3 sungguhan belum diuji end-to-end (lihat
  `docs/release-gates.md`).
