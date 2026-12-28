# Aplikasi mobile

Aplikasi Expo di [mobile/](../mobile/) memakai API yang sama dengan web. Yang sudah ada:
masuk, dasbor, daftar dan detail barang dengan kartu arsip, tambah barang dan garansi, foto nota
dari kamera atau galeri, daftar dokumen, dan pengingat. PDF dibuka lewat menu berbagi ponsel.
Mengubah atau menghapus data dan membuat akun dilakukan di web. Notifikasi ponsel belum ada.

## Mencoba di ponsel

1. Pasang **Expo Go** dari Play Store atau App Store.
2. Jalankan di komputer:

   ```bash
   cd mobile
   npm install
   npm start
   ```

3. Hubungkan ponsel ke Wi-Fi yang sama, lalu pindai kode QR: dengan Expo Go di Android, dengan
   aplikasi Kamera di iPhone.

Tanpa pengaturan, aplikasi memakai [demo online](demo.md) dan akun demo sudah terisi. Demo
hanya bisa dilihat, jadi menyimpan barang atau foto di sana akan ditolak.

## Memakai data sendiri

Salin `mobile/.env.example` menjadi `mobile/.env.local`, isi alamat komputer Anda di jaringan
Wi-Fi (lihat `ipconfig`), lalu jalankan ulang `npm start`. KeepSafe harus sedang menyala.

Alamat `http://` hanya untuk mencoba di jaringan rumah, karena kata sandi dan token terkirim
tanpa enkripsi. Untuk pemakaian di luar rumah, server harus memakai HTTPS.

## Cara kerja

- **Login** lewat `POST /api/v1/auth/token`, yang mengembalikan token sesi. Token disimpan di
  Keychain (iOS) atau Keystore (Android) dan dikirim sebagai `Authorization: Bearer`.
- **CSRF** tidak berlaku untuk token, karena browser tidak pernah menyertakannya sendiri.
  Permintaan yang membawa cookie tetap diperiksa, walaupun juga membawa token.
- **Umur sesi** sama dengan web: berakhir setelah 30 menit tidak dipakai, paling lama 24 jam.
  Batasnya diatur server lewat `SESSION_IDLE_MINUTES` dan `SESSION_ABSOLUTE_HOURS`, dan berlaku
  juga untuk web.
- **Foto nota** dikirim sebagai JPEG ke jalur unggah yang sama dengan web, termasuk pemindaian
  virus. Kalau koneksi putus, **Kirim ulang** melanjutkan dokumen yang sama.
- **Kode bersama** dengan web (tipe, label, format tanggal) diambil langsung dari
  `frontend/src/lib` lewat alias `#lib`, jadi tidak ada salinannya.
