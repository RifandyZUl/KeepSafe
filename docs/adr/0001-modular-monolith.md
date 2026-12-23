# ADR 0001 — Modular monolith Rust + SvelteKit dengan satu origin publik

- **Status:** Diterima
- **Tanggal:** 2026-12-17

## Konteks

PRD meminta backend Rust (Axum + Tokio + SQLx), frontend SvelteKit + TypeScript +
Tailwind, PostgreSQL, dan object storage privat S3-compatible untuk produksi.
Timnya kecil dan rilis awal adalah beta tertutup. Yang penting: batas keamanan
yang jelas, transaksi metadata yang konsisten, dan jalur pengujian yang bisa
dijalankan siapa pun tanpa layanan berbayar.

## Keputusan

1. **Satu workspace Cargo modular** dengan arah ketergantungan
   `backend/apps/* → infra → application → domain`. `domain` murni tanpa I/O;
   `application` memegang use case dan mendefinisikan *port* (storage, scanner,
   mailer, hasher, rate limiter); `infra` menyediakan adapter; `backend/apps/api` dan
   `backend/apps/worker` hanya merangkai.
2. **Dua proses dari satu basis kode:** `keepsafe-api` (HTTP) dan
   `keepsafe-worker` (outbox, pengingat, rekonsiliasi). Keduanya berbagi crate
   `application` sehingga aturan tidak terduplikasi.
3. **Frontend SvelteKit terpisah** (`frontend`, adapter-node) yang berbicara ke
   API lewat HTTP internal. Reverse proxy (Caddy) menyajikan semuanya dari
   **satu origin publik**: `/api/v1/*` → API, path lain → web.
4. **Tanpa CORS.** Karena browser hanya memanggil origin yang sama, CORS
   dimatikan dan pemeriksaan `Origin` + Fetch Metadata pada API menjadi kontrol
   CSRF yang kuat.

## Alternatif yang dipertimbangkan

- **Microservices terpisah (auth, dokumen, notifikasi).** Ditolak untuk tahap
  ini: biaya operasional dan transaksi terdistribusi tidak sebanding dengan
  ukuran tim; batas modul di dalam satu workspace sudah cukup tegas.
- **Frontend SPA dengan API lintas origin (CORS + Bearer token).** Ditolak:
  memerlukan penyimpanan token yang dapat dibaca JavaScript, CORS permukaan
  luas, dan pengelolaan CSRF berbasis token di klien. Satu origin menghilangkan
  seluruh kelas masalah itu.
- **Semua dalam satu binary (SSR + API).** Ditolak: worker latar belakang dan
  batas kepercayaan API akan bercampur, dan penskalaan web vs API menjadi
  tidak independen.

## Konsekuensi

- Positif: transaksi PostgreSQL lokal untuk metadata + outbox; satu bahasa
  untuk aturan bisnis; mudah diuji (unit domain, integrasi API terhadap
  PostgreSQL nyata, smoke peramban).
- Negatif: API dan web di-deploy bersama sebagai satu unit logis; semua
  permintaan melewati reverse proxy. Bila suatu saat modul perlu diskalakan
  terpisah, port di `application` memudahkan pemindahan.
- Penskalaan horizontal API memakai rate limiter bersama PostgreSQL
  (`RATE_LIMIT_DRIVER=postgres`, tabel `rate_limit_buckets`); uji beban masih
  menjadi gerbang beta publik (lihat `docs/release-gates.md`). Worker sudah aman
  konkuren (`FOR UPDATE SKIP LOCKED`).
