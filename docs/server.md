# Menjalankan KeepSafe di server sendiri

Panduan ini membuat KeepSafe bisa dipakai dari mana saja lewat `https://domain-anda`, tanpa
laptop harus menyala. Susunannya: satu server berisi aplikasi, basis data, dan pemindai virus;
berkas disimpan di bucket privat; basis data dicadangkan setiap hari ke bucket lain.

## Yang perlu disiapkan

| Kebutuhan | Catatan |
|---|---|
| Server Linux (VPS), RAM 4 GB, disk 40 GB | ClamAV sendiri memakai lebih dari 1 GB |
| Nama domain | Untuk HTTPS dan pengirim email |
| Dua bucket S3 privat, misalnya Cloudflare R2 | Satu untuk berkas, satu untuk cadangan. Buat kunci terpisah, masing-masing hanya untuk satu bucket |
| Akun Resend | Verifikasi domain Anda di sana, lalu buat kunci API |

Jangan aktifkan akses publik pada kedua bucket.

## Memasang

1. Arahkan DNS domain (catatan `A`) ke alamat IP server. Bila memakai Cloudflare, pilih
   "DNS only", karena KeepSafe mengharapkan tepat satu proxy di depannya.
2. Di server, buka port 22, 80, dan 443 saja, lalu pasang Docker dan Git.
3. Unduh kode dan isi konfigurasinya:

   ```bash
   git clone https://github.com/RifandyZUl/KeepSafe.git keepsafe && cd keepsafe
   cp infra/deploy/.env.example infra/deploy/.env
   chmod 600 infra/deploy/.env
   nano infra/deploy/.env
   ```

   Simpan salinan isi `.env` di pengelola kata sandi. Tanpa isinya, cadangan tidak bisa dibuka.
4. Jalankan. Pembuatan pertama bisa lebih dari 20 menit.

   ```bash
   docker compose -f infra/deploy/compose.prod.yaml up -d --build
   docker compose -f infra/deploy/compose.prod.yaml ps
   ```

5. Buat akun, termasuk akun Anda sendiri. Pendaftaran bebas tertutup, jadi setiap akun dibuat
   dengan perintah ini:

   ```bash
   docker compose -f infra/deploy/compose.prod.yaml exec api keepsafe-api invite nama@contoh.com
   ```

   Kirim tautan yang dicetaknya langsung ke orangnya. Tautan berlaku 3 hari dan sekali pakai.
   Perintah yang sama membuat tautan baru bila orang itu lupa kata sandi. Bila ponsel
   autentikatornya hilang, pakai `reset-2fa` sebagai ganti `invite`.
6. Masuk, unggah satu nota, dan pastikan statusnya menjadi tersedia. Lalu nyalakan
   **Pengaturan → Keamanan → Verifikasi dua langkah**.

Aplikasi ponsel: isi `mobile/.env.local` dengan alamat `https://` tersebut. Di iPhone, situsnya
juga bisa ditambahkan ke Layar Utama lewat Safari tanpa Expo Go.

## Cadangan

Layanan `backup` menyimpan basis data saat pertama menyala, lalu setiap 24 jam. Nama berkasnya
mengikuti tanggal, misalnya `keepsafe-07.dump`, sehingga tersedia cadangan sekitar sebulan.
Bila lebih dari 26 jam tanpa cadangan yang berhasil, `ps` menandainya `unhealthy`.

Berkas nota **tidak** ikut disalin; hanya ada di bucket berkas. Perubahan sejak cadangan terakhir
(paling lama sehari) bisa hilang.

Mencadangkan sekarang juga:

```bash
docker compose -f infra/deploy/compose.prod.yaml run --rm backup once
```

Memulihkan. Data di basis data saat ini diganti seluruhnya:

```bash
docker compose -f infra/deploy/compose.prod.yaml stop api worker backup
docker compose -f infra/deploy/compose.prod.yaml run --rm backup restore keepsafe-07.dump
docker compose -f infra/deploy/compose.prod.yaml up -d
```

Setelah itu periksa log worker. `unknown_files` adalah jumlah berkas di bucket yang tidak dikenal
basis data, misalnya yang diunggah setelah cadangan dibuat. Worker tidak menghapusnya.

Coba pemulihan sekali sebelum menyimpan data penting.

## Perawatan

- Memperbarui: `git pull`, lalu perintah `up -d --build` di atas. Buat cadangan lebih dulu.
- Pasang pemantau uptime gratis ke `https://domain-anda/api/v1/health/ready`. Itu
  satu-satunya cara tahu bahwa server mati.
- KeepSafe mengirim email ke `CONTACT_EMAIL`, paling banyak sekali sehari, bila ada pekerjaan
  latar yang gagal, berkas yang hilang, 20 percobaan masuk ditolak dalam sejam, atau cadangan
  terlambat lebih dari 2 hari. Periksa dengan `logs --since 24h worker api backup`.
- Image Docker dikunci ke versi persis. Versi baru datang lewat PR Dependabot tiap bulan;
  gabungkan, lalu perbarui server.
- Aktifkan pembaruan keamanan otomatis di sistem operasi server.

## Batas

- Satu server berarti layanan mati saat server mati.
- Pengelola server dapat membaca isi arsip; tidak ada enkripsi end-to-end.
- Untuk membuka pendaftaran bagi umum, penuhi dulu [release-gates.md](release-gates.md),
  termasuk tinjauan hukum.
