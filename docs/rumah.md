# Memakai KeepSafe dari rumah

Panduan ini membuat KeepSafe di komputer Anda bisa dibuka oleh Anda dan orang terdekat lewat
alamat `https://`, tanpa menyewa server dan tanpa membeli domain. Komputer harus menyala saat
dipakai. Kalau ingin tetap jalan saat komputer mati, pakai [server.md](server.md).

Jalurnya memakai [Tailscale](https://tailscale.com/), jaringan pribadi antar perangkat. Paket
Personal gratis untuk sampai 6 orang (per Desember 2026). Hanya perangkat yang Anda undang yang
bisa membuka alamatnya; dari internet umum tidak terlihat.

## Memasang

1. Pasang Tailscale di komputer ini, buat akun, lalu masuk. Pasang juga di ponsel dengan akun
   yang sama.
2. Teruskan alamat HTTPS ke KeepSafe. Bila Tailscale meminta izin mengaktifkan HTTPS, setujui
   di halaman yang ditampilkannya.

   ```powershell
   tailscale serve --bg 8088
   ```

   Perintah itu menampilkan alamat seperti `https://nama-laptop.nama-jaringan.ts.net`.
3. Buat berkas `.env` di folder utama repositori, dengan alamat Anda sendiri:

   ```
   PUBLIC_BASE_URL=https://nama-laptop.nama-jaringan.ts.net
   COOKIE_SECURE=true
   COOKIE_NAME=__Host-keepsafe_session
   SESSION_IDLE_MINUTES=240
   SESSION_ABSOLUTE_HOURS=168
   CONTACT_EMAIL=email-anda
   ```

   Dua baris `SESSION` membuat ponsel tidak terus-menerus meminta masuk lagi. Hapus keduanya bila
   lebih suka batas bawaan yang ketat: 30 menit tidak dipakai, paling lama 24 jam.
4. Jalankan:

   ```powershell
   docker compose up -d --build
   ```

Setelah itu selalu buka lewat alamat `https://` tadi, juga di komputer ini. Alamat
`http://localhost:8088` tidak lagi bisa dipakai untuk masuk.

## Membuat akun

Pendaftaran bebas tertutup. Buat akun, termasuk akun Anda sendiri, dengan perintah ini:

```powershell
docker compose exec api keepsafe-api invite nama@contoh.com
```

Perintah itu mencetak satu tautan. Kirim langsung ke orangnya, misalnya lewat WhatsApp; ia
membukanya lalu membuat kata sandi. Tautan berlaku 3 hari dan sekali pakai. Siapa pun yang
memegang tautan itu bisa membuka akunnya, jadi jangan kirim ke grup.

- **Lupa kata sandi:** jalankan perintah yang sama untuk email itu. Tautan barunya mengganti kata
  sandi lama; isi arsip tetap ada.
- **Ponsel autentikator hilang:**

  ```powershell
  docker compose exec api keepsafe-api reset-2fa nama@contoh.com
  ```

Akun lama yang sudah ada tetap bisa dipakai masuk.

Sarankan setiap orang menyalakan **Pengaturan → Keamanan → Verifikasi dua langkah**.

## Aplikasi ponsel

Isi `mobile/.env.local` dengan `EXPO_PUBLIC_SERVER_URL=https://nama-laptop.nama-jaringan.ts.net`,
lalu jalankan ulang Expo. Tanpa Expo pun bisa: buka alamat itu di Safari, lalu **Bagikan → Tambah
ke Layar Utama**.

## Yang perlu diingat

- **Belum ada cadangan otomatis di jalur ini.** Semua data ada di volume Docker komputer ini.
  Simpan nota asli, dan pakai **Pengaturan → Privasi → Ekspor data** secara berkala.
- Jangan pernah menjalankan `docker compose down -v`; `-v` menghapus semua data.
- Email tidak terkirim sungguhan, karena itu undangan dan lupa sandi memakai tautan di atas. Untuk
  mengirim email, isi `MAIL_DRIVER=resend`, `RESEND_API_KEY`, dan `MAIL_FROM` di `.env`.
- Port 8088 hanya terbuka untuk komputer ini. Membukanya ke Wi-Fi (`KEEPSAFE_BIND=0.0.0.0`)
  mengirim kata sandi tanpa enkripsi; pakai hanya untuk mencoba.
- Anda sebagai pengelola secara teknis bisa membaca isi arsip semua orang. Beri tahu mereka.
