# ADR 0004 — Ekspor data dan penghapusan akun yang terlacak

- **Status:** Diterima
- **Tanggal:** 2026-12-17

## Konteks

PRD (UU PDP Indonesia) meminta: ekspor data terlindungi (autentikasi ulang,
ZIP berumur pendek), penghapusan akun (autentikasi ulang + konfirmasi
`"HAPUS AKUN"`, dapat dilacak), kebijakan retensi, dan tidak ada klaim E2EE/HA.
Penghapusan harus langsung mencabut akses pengguna, tetapi penbersihan objek
fisik tidak dapat berada dalam satu transaksi dengan request HTTP.

## Keputusan

### Ekspor

- `POST /privacy/export` dengan `{ password }`: rate limit `export:user`
  (3/jam) dan `reauth:user` (5/15 menit), verifikasi kata sandi. Bila sudah ada
  ekspor `queued`/`processing` → `409 export_in_progress`.
- Transaksi membuat `export_requests(queued)` + outbox `export.requested`.
- Worker membangun ZIP: `metadata.json`, `items.csv`, `documents.csv`,
  `warranties.csv`, `reminders.csv`, dan `files/{doc_id}-{nama-aman}` hanya
  untuk berkas `available`. ZIP ditulis ke `exports/{export_id}.zip`, status
  `ready`, `expires_at = now() + EXPORT_TTL_HOURS` (default 1 jam).
- `GET /privacy/export/{id}/download`: hanya pemilik; `409 export_not_ready`
  bila belum siap, `410 export_expired` bila lewat TTL; respons attachment
  dengan header keamanan yang sama seperti unduhan dokumen. Tidak ada URL
  publik.
- Rekonsiliasi berkala menandai ekspor `ready` yang kedaluwarsa sebagai
  `expired` dan menghapus objeknya. Audit: `privacy.export_requested`,
  `privacy.export_ready`, `privacy.export_downloaded` (sukses/ditolak).

### Penghapusan akun

- `POST /privacy/delete-account` dengan `{ password, confirmation }`.
  `confirmation` harus persis `HAPUS AKUN`; kesalahan frasa → `422` tanpa
  memakai kuota.
- Verifikasi kata sandi dengan rate limit `reauth:user` dan `delete:user`
  (5/jam). Dalam satu transaksi:
  1. buat `deletion_requests(user_id, scope='account_delete', status='queued')`
     sebagai ID pelacakan;
  2. anonimkan email (`deleted+{user_id}@deleted.invalid`), ganti hash kata
     sandi menjadi nilai non-verifikasi (`disabled:{user_id}`), isi
     `deleted_at`;
  3. cabut semua sesi dan token; batalkan semua ekspor;
  4. tulis outbox `account.delete_requested`.
- Respons `202` berisi `{ request_id, status: "queued", message }` dan cookie
  dihapus. Akses langsung tertutup karena semua jalur autentikasi menolak
  pengguna dengan `deleted_at` terisi.
- Worker: membatalkan pengingat, melepas tautan garansi-dokumen, menghapus lunak
  barang/dokumen/garansi, memindahkan semua `file_objects` ke `deleting` +
  event `file.delete_requested` per berkas, menghapus objek ekspor.
  Rekonsiliasi menandai `deletion_requests.status = 'completed'` ketika tidak
  ada lagi berkas non-`deleted` dan objek ekspor tersisa. Kegagalan permanen
  ditandai `failed` dengan `failure_reason_code` untuk ditindaklanjuti operator.
- Jejak yang dipertahankan: baris `deletion_requests` dan `audit_events`
  (tanpa isi berkas/PII), untuk pembuktian dan pelacakan permintaan pengguna.
  Retensi keduanya diatur di [../retention-policy.md](../retention-policy.md).

## Alternatif yang dipertimbangkan

- **Ekspor sinkron dalam request HTTP.** Ditolak: akun besar dapat melewati
  batas waktu proxy/memori; membangun ZIP di worker memisahkan beban dan
  memungkinkan retry.
- **Penghapusan fisik langsung (hard delete) dalam transaksi.** Ditolak:
  objek storage tidak transaksional; kegagalan sebagian akan meninggalkan
  metadata tanpa objek atau sebaliknya tanpa jejak yang bisa dilacak.
- **Tautan unduhan bertanda tangan (presigned) untuk ekspor.** Ditolak agar
  konsisten dengan kebijakan tanpa URL publik; ekspor tetap melewati API.

## Konsekuensi

- Positif: hak pengguna terpenuhi dengan perlindungan penyalahgunaan
  (re-auth + rate limit + konfirmasi), status penghapusan dapat dilacak, dan
  kegagalan pembersihan fisik terlihat oleh operator (`failed`/dead-letter).
- Negatif: penghapusan fisik bersifat asinkron (bergantung worker); periode
  retensi `audit_events`/`deletion_requests` harus ditinjau penasihat hukum
  untuk kesesuaian dengan UU PDP.
