# Runbook respons insiden

> **Tidak ada on-call 24/7.** Dokumen ini adalah prosedur best-effort untuk
> operator yang tersedia. Jangan menjanjikan respons atau pemulihan 24/7 kepada
> pengguna. Kontak di bawah adalah placeholder dan wajib diganti sebelum beta
> publik.

## 1. Tujuan dan prinsip

- Menghentikan dampak lebih dulu (containment), lalu memulihkan, lalu belajar.
- Menjaga bukti (log, snapshot, timeline) sebelum membersihkan.
- Tidak menyalahkan individu; fokus pada kontrol dan proses.
- Melaporkan sesuai kewajiban hukum setelah dikoordinasikan dengan penasihat
  hukum. Jangan menebak tenggat atau isi pemberitahuan.

## 2. Peran (minimal)

| Peran | Tanggung jawab | Pengisi |
|---|---|---|
| Incident lead | Koordinasi, keputusan, komunikasi | _isi nama_ |
| Teknis | Investigasi, containment, pemulihan | _isi nama_ |
| Komunikasi/pengguna | Pesan ke pengguna, dukungan | _isi nama_ |
| Hukum/privasi | Penilaian kewajiban notifikasi | _isi nama/penasihat_ |

Satu orang boleh memegang beberapa peran, tetapi tanggung jawabnya harus
ditulis. Kontak darurat: `keamanan@keepsafe.example` (placeholder).

## 3. Tingkat keparahan

| Level | Contoh | Target awal |
|---|---|---|
| **SEV-1** | Akses lintas akun terbukti, bucket publik, kebocoran massal, kehilangan data, akun admin diambil alih | Mulai segera; hentikan paparan |
| **SEV-2** | Malware lolos ke `available`, penghapusan akun gagal berulang, autentikasi terganggu luas, backlog scan besar | Dalam beberapa jam |
| **SEV-3** | Rate limit tidak efektif terbatas, galat 5xx sebagian, satu akun terdampak | Hari kerja |
| **SEV-4** | Temuan rendah, pertanyaan pengguna, bug non-keamanan | Sesuai antrean |

## 4. Alur umum

### 4.1 Deteksi dan pencatatan (0–15 menit)

1. Catat waktu deteksi, sumber (alert, laporan pengguna, log), dan gejala.
2. Buat catatan insiden (dokumen terpisah) berisi timeline, orang, keputusan.
3. Tentukan level awal; naikkan bila ragu.
4. Jangan menghapus log/objek yang mungkin menjadi bukti.

### 4.2 Triase cepat

- Apakah ada akses data tanpa otorisasi? (periksa `audit_events` dengan
  `outcome = 'denied'`, lonjakan 401/403/404, log `http request`).
- Apakah bucket/URL dapat diakses publik?
- Apakah ada berkas yang seharusnya `rejected`/`failed` tetapi `available`?
- Apakah sesi/token dicurigai bocor?
- Apakah masalah hanya ketersediaan (DB/storage/scanner)?

### 4.3 Containment

Pilih tindakan minimal yang menghentikan dampak:

| Situasi | Tindakan |
|---|---|
| Kredensial operator/dependensi bocor | Rotasi rahasia, cabut kredensial lama, periksa log akses |
| Sesi pengguna dicurigai dicuri | Revoke sesi pengguna (via API/admin SQL terbatas), paksa reset sandi |
| Bucket publik | Blokir akses publik, putar kredensial, audit daftar objek yang terekspos |
| Malware `available` | Ubah status ke `failed`/`rejected`, hapus objek, hentikan unduhan, periksa riwayat unduhan |
| Scanner bermasalah | Biarkan fail-closed; jangan memaksa `available`; perbaiki scanner/backlog |
| Penghapusan gagal berulang | Periksa `deletion_requests.failure_reason_code`, `outbox_events` dead-letter, storage |
| DB terganggu | Aktifkan mode pemeliharaan/hentikan trafik bila perlu; jangan menulis perbaikan manual tanpa backup |

### 4.4 Investigasi

- Kumpulkan: log API/worker (dengan `request_id`), `audit_events`, status
  `file_objects`/`deletion_requests`, konfigurasi bucket/IAM, snapshot DB.
- Tentukan cakupan: akun/objek/waktu. Jangan mengakses isi berkas pengguna
  tanpa dasar yang sah; gunakan metadata bila cukup.
- Simpan bukti di lokasi terbatas akses; catat chain of custody.

### 4.5 Pemulihan

- Perbaiki akar masalah sebelum membuka trafik.
- Jalankan rekonsiliasi (`run_reconcile`) dan periksa backlog.
- Uji login, unggah, unduh, ekspor, hapus dengan akun uji.
- Pantau 5xx, 401/403, backlog, dan kegagalan pekerjaan.

### 4.6 Komunikasi

- **Internal**: status, dampak, tindakan berikutnya, pemilik, waktu.
- **Pengguna**: bahasa jelas, apa yang terjadi, apa yang harus dilakukan
  (mis. ganti kata sandi), apa yang belum diketahui. Jangan mengklaim E2EE,
  HA, atau kepatuhan yang tidak terbukti.
- **Regulator/pihak berwenang**: hanya setelah penilaian hukum. UU PDP
  mengatur pemberitahuan kegagalan paling lambat 3×24 jam sesuai kondisi;
  konfirmasi kewajiban dan format dengan penasihat hukum.

### 4.7 Penutupan dan postmortem

- Pastikan dampak berhenti, data konsisten, dan pemantauan aktif.
- Tulis postmortem tanpa menyalahkan: timeline, akar penyebab, kontrol yang
  gagal/berhasil, tindakan perbaikan dengan pemilik dan tenggat.
- Perbarui threat model, checklist, dan runbook bila perlu.

## 5. Playbook spesifik

### 5.1 Credential stuffing / brute force

1. Identifikasi pola di log (banyak 401, email/IP berulang).
2. Pastikan rate limit aktif; blokir IP/ASN bila perlu di edge.
3. Beri tahu akun yang terdampak (jika ada login berhasil mencurigakan),
   revoke sesi, paksa reset.
4. Pertimbangkan menambahkan CAPTCHA/MFA (belum ada).

### 5.2 Dugaan pengambilalihan akun

1. Revoke semua sesi pengguna dan token reset.
2. Paksa reset kata sandi melalui email terverifikasi.
3. Periksa `audit_events` untuk aksi mencurigakan dan perubahan data.
4. Beri tahu pengguna; jangan membocorkan detail yang dapat membantu penyerang.

### 5.3 Kebocoran berkas/bucket

1. Blokir akses publik dan putar kredensial storage.
2. Daftar objek yang terekspos dan periode paparan.
3. Identifikasi pemilik data; nilai kewajiban notifikasi.
4. Hapus/mitigasi sesuai kebijakan; simpan bukti.

### 5.4 Malware lolos pemindaian

1. Ubah status berkas menjadi `failed`, hapus objek `clean/` dan
   `quarantine/`, dan pastikan tidak ada unduhan baru.
2. Periksa apakah ada unduhan sebelumnya (`audit_events`).
3. Perbaiki penyebab (ClamAV mati, signature kedaluwarsa, bug pemetaan status).
4. Pertimbangkan memindai ulang berkas lain yang diproses pada periode sama.

### 5.5 Kehilangan akses database

1. Hentikan API/worker bila integritas diragukan.
2. Pulihkan dari backup/PITR sesuai
   [disaster-recovery.md](disaster-recovery.md).
3. Rekonsiliasi metadata ↔ objek; periksa `scanning`/`deleting` macet.
4. Buka trafik setelah verifikasi.

## 6. Daftar periksa bukti

- [ ] Timeline dengan zona waktu (UTC dan lokal).
- [ ] `request_id` dan log terkait.
- [ ] `audit_events` untuk periode insiden.
- [ ] Snapshot konfigurasi (bucket policy, IAM, env non-rahasia).
- [ ] Daftar akun/objek terdampak dan dasar penentuannya.
- [ ] Keputusan containment dan siapa yang menyetujui.
- [ ] Komunikasi yang dikirim dan waktunya.
- [ ] Tindakan perbaikan dan statusnya.

## 7. Setelah insiden

- Perbarui [threat-model.md](../threat-model.md) dan
  [security-checklist.md](../security-checklist.md).
- Tambahkan tes regresi untuk akar penyebab.
- Tinjau retensi bukti dan hapus sesuai kebijakan setelah tidak diperlukan.
- Tinjau ulang kesiapan operasional; jangan mengklaim peningkatan jaminan
  tanpa bukti.
