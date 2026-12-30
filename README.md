<div align="center">
  <img src="frontend/static/logo.svg" alt="Logo KeepSafe" width="96">
  <h1>KeepSafe</h1>
  <p><strong>Arsip pribadi untuk nota, kartu garansi, dan manual, dengan pengingat sebelum garansi habis.</strong></p>
  <p>Rust · Axum · PostgreSQL · SvelteKit · TypeScript · Tailwind CSS · Docker</p>
  <p><strong><a href="https://keepsafe-demo.vercel.app/login">Coba demo online</a></strong> (contoh terpisah yang hanya bisa dilihat; untuk memakainya sungguhan, <a href="docs/rumah.md">pasang sendiri</a>)</p>
</div>

![Dasbor KeepSafe: jumlah barang, dokumen, dan garansi yang segera berakhir](docs/images/dasbor.png)

> **In English:** KeepSafe is a self-hosted web app for storing receipts and warranty
> documents, with reminders before a warranty expires. The backend is a Rust modular
> monolith (Axum, SQLx, PostgreSQL) with a separate background worker; the frontend is
> SvelteKit. Every upload is quarantined and scanned by ClamAV before it can be
> downloaded. The interface and docs are in Indonesian.

## Kenapa KeepSafe

Nota kertas memudar dan foto nota tenggelam di galeri, sehingga garansi sering hangus
karena buktinya tidak ketemu. KeepSafe menghubungkan nota, kartu garansi, dan manual ke
barangnya, lalu mengingatkan 30, 14, dan 7 hari sebelum garansi berakhir.

## Tampilan

| Detail barang dan garansinya | Kotak masuk pengingat |
|---|---|
| ![Detail barang beserta masa garansinya](docs/images/detail-barang.png) | ![Daftar pengingat garansi yang belum dibaca](docs/images/pengingat.png) |
| **Daftar barang dengan pencarian** | **Mode gelap** |
| ![Daftar barang dengan kotak pencarian](docs/images/barang.png) | ![Dasbor dalam mode gelap](docs/images/dasbor-gelap.png) |

<details>
<summary>Beranda dan tampilan ponsel</summary>

![Halaman beranda](docs/images/beranda.png)

<img src="docs/images/ponsel.png" alt="Dasbor di layar ponsel" width="300">

</details>

Semua gambar memakai data contoh.

## Fitur

- **Barang dan garansi:** satu barang bisa punya beberapa garansi. Statusnya (aktif,
  segera berakhir, kedaluwarsa) dihitung dari tanggal.
- **Dokumen:** unggah PDF, JPEG, atau PNG sampai 15 MiB, lewat tombol atau seret berkas.
- **Pengingat** di dalam aplikasi.
- **Kendali atas data:** ekspor semuanya ke ZIP, atau hapus akun beserta berkasnya.
- **Akun:** lewat undangan, verifikasi dua langkah, atur ulang kata sandi, dan pencabutan
  sesi perangkat lain.
- Mode terang dan gelap, serta tampilan yang menyesuaikan layar ponsel.

## Sorotan teknis

- **Berkas dianggap berbahaya sampai terbukti aman.** Unggahan masuk karantina, dipindai
  ClamAV, lalu baru bisa diunduh. Jika pemindai mati, berkas tetap terkunci.
- **Pekerjaan latar tidak hilang saat proses mati.** Perubahan data dan antrean pekerjaan
  disimpan dalam satu transaksi (*transactional outbox*). Worker mengambilnya dengan
  `FOR UPDATE SKIP LOCKED`.
- **Data antar akun terpisah.** Setiap kueri memeriksa pemilik; data milik akun lain
  selalu dijawab `404`.
- **Sesi dan kata sandi.** Kata sandi di-hash dengan Argon2id. Token sesi hanya disimpan
  sebagai hash dan dikirim lewat cookie `HttpOnly`.
- **Batas percobaan bersama.** Pembatas login disimpan di PostgreSQL, sehingga berlaku
  untuk semua instance API sekaligus.

### Studi kasus: audit keamanan

Tinjauan keamanan atas kode sendiri pada Desember 2026 menemukan enam celah. Semuanya
sudah diperbaiki, dan tes regresi ditambahkan. Tiga di antaranya:

| Celah | Perbaikan |
|---|---|
| Penyerang yang mendaftar lebih dulu dengan email korban bisa tetap memegang akses akun | Verifikasi email meminta kata sandi dari pendaftaran terakhir |
| Satu pengunjung bisa menghabiskan jatah percobaan login semua orang | Alamat asli pengunjung diteruskan dari web ke API |
| Ekspor besar bisa membuat worker mati berulang kali | ZIP dibuat di disk, dan pekerjaan yang melewati batas percobaan ditutup |

Tinjauan ini bukan audit independen. Rincian ancaman dan risiko yang tersisa ada di
[docs/threat-model.md](docs/threat-model.md).

## Arsitektur

```mermaid
flowchart LR
  B[Peramban] --> C[Caddy]
  C -->|"/api/v1"| A[API<br/>Rust + Axum]
  C -->|halaman| W[Web<br/>SvelteKit]
  W --> A
  A --> P[(PostgreSQL)]
  A --> S[(Penyimpanan berkas)]
  K[Worker<br/>Rust] --> P
  K --> S
  K --> V[ClamAV]
```

Peramban hanya mengenal satu alamat, sehingga CORS tidak diperlukan. Penjelasan lengkap ada
di [docs/architecture.md](docs/architecture.md), dan alasan setiap keputusan ada di
[docs/adr/](docs/adr/).

```
backend/    API dan worker Rust: apps/ (api, worker), crates/ (domain, application, infra)
frontend/   SvelteKit, komponen, dan tes E2E
mobile/     aplikasi ponsel Expo, lihat docs/mobile.md
infra/      Caddy dan contoh Compose untuk produksi
docs/       arsitektur, OpenAPI, model ancaman, runbook
scripts/    smoke test, uji gangguan, uji beban, latihan restore
```

## Setup dan menjalankan secara lokal

Yang dibutuhkan hanya Docker dengan Docker Compose.

```bash
docker compose up --build
```

Buka <http://localhost:8088>. Saat pertama kali, ClamAV perlu beberapa menit untuk mengunduh
data virus; selama itu unggahan berstatus `scanning`.

Email tidak benar-benar dikirim di mode lokal. Setelah mendaftar, ambil tautan verifikasinya
dengan:

```bash
docker compose exec api sh -c 'cat /data/mail/*.eml'
```

Menjalankan tiap bagian tanpa Docker, konfigurasi, dan perintah tes dijelaskan di
[docs/development.md](docs/development.md).

## Pengujian

Hasil per 28 Desember 2026:

| Tes | Hasil |
|---|---|
| Unit dan integrasi backend dengan PostgreSQL sungguhan | 65 lulus |
| Unit frontend | 23 lulus |
| E2E Playwright di Edge, Firefox, dan WebKit, termasuk audit aksesibilitas axe | 39 lulus |
| Smoke HTTP terhadap seluruh stack | 96 pemeriksaan lulus |
| Uji gangguan: database, penyimpanan, dan worker dimatikan | 16 pemeriksaan lulus |

GitHub Actions menjalankan tes, linter, Gitleaks, CodeQL, audit dependensi, dan pemindaian
image Trivy pada setiap push ke `main`. Setiap malam, seluruh stack diuji lagi bersama
pemindaian ZAP dan gladi konfigurasi produksi. Rinciannya ada di
[docs/test-plan.md](docs/test-plan.md).

## Batasan

KeepSafe adalah proyek portofolio dan pemakaian pribadi, **bukan layanan publik**.

- Bukan enkripsi end-to-end: pengelola server bisa membaca berkas.
- Pengingat hanya muncul di dalam aplikasi, tidak lewat email atau notifikasi ponsel.
- Belum diuji dengan S3, Resend, dan PostgreSQL terkelola yang sungguhan.
- Belum ada audit keamanan independen maupun tinjauan hukum.
- Jangan simpan KTP, paspor, atau dokumen kesehatan di sini.

Yang masih harus dipenuhi sebelum dibuka untuk umum: [docs/release-gates.md](docs/release-gates.md).

## Dokumentasi lain

[Kontrak API](docs/openapi.yaml) ·
[Daftar periksa keamanan](docs/security-checklist.md) ·
[Peta data](docs/data-map.md) ·
[Kebijakan retensi](docs/retention-policy.md) ·
[Pakai dari rumah](docs/rumah.md) ·
[Pasang di server](docs/server.md) ·
[Deployment](docs/deployment.md) ·
[Demo online](docs/demo.md) ·
[Runbook insiden](docs/runbooks/incident-response.md) ·
[Runbook pemulihan](docs/runbooks/disaster-recovery.md)

## Lisensi

[MIT](LICENSE)
