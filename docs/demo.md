# Demo online

Demo publik di <https://keepsafe-demo.vercel.app/login> berjalan dalam **satu container** ([infra/demo/](../infra/demo/)) berisi
PostgreSQL, API, worker, web, dan Caddy. Pengunjung masuk dengan satu akun bersama yang
sudah terisi di halaman login.

- **Hanya bisa dilihat.** [Caddyfile](../infra/demo/Caddyfile) demo menolak semua permintaan
  yang menulis, kecuali masuk dan keluar. Pendaftaran dan unggahan ikut tertutup.
- **Data contoh dibuat ulang** setiap container mulai dan setiap hari, supaya "garansi
  berakhir 7 hari lagi" selalu benar. Tidak ada data yang perlu dicadangkan.
- **Bukan contoh deployment produksi.** S3, Resend, dan ClamAV tidak dipakai. Untuk itu
  lihat [deployment.md](deployment.md).

## Mencoba di komputer sendiri

```bash
docker build -f infra/demo/Dockerfile -t keepsafe-demo .
docker run --rm -p 8090:8080 -e PUBLIC_BASE_URL=http://localhost:8090 keepsafe-demo
```

Buka <http://localhost:8090/login> setelah muncul `demo data rebuilt`. Cookie login bertanda
`Secure`; Chrome, Edge, dan Firefox menerimanya di `localhost`.

## Vercel

[vercel.json](../vercel.json) menjalankan container ini di Vercel dan membangunnya ulang pada
setiap push ke `main`. Proyeknya memerlukan dua variabel:

| Variabel | Nilai |
|---|---|
| `PORT` | `8080` |
| `PUBLIC_BASE_URL` | alamat publiknya, misalnya `https://nama-proyek.vercel.app` |

Container berhenti setelah 5 menit tanpa pengunjung dan data contohnya dibuat ulang saat menyala
lagi. Karena itu halaman pertama bisa lambat, dan pengunjung kadang perlu masuk lagi.

Host lain yang menjalankan Dockerfile juga bisa dipakai, asalkan mengakhiri HTTPS sendiri dan
mengisi header `X-Real-IP` dengan alamat pengunjung.
