# ADR 0003 — Autentikasi: Argon2id, sesi opaque ber-hash, dan cookie `__Host-`

- **Status:** Diterima
- **Tanggal:** 2026-12-17

## Konteks

KeepSafe menyimpan dokumen pribadi. Kebocoran basis data tidak boleh langsung
memberikan akses ke akun atau sesi aktif. PRD menetapkan: Argon2id, kata sandi
minimal 15 karakter dengan blocklist, sesi opaque ber-hash, cookie
`__Host-` + `Secure` + `HttpOnly` + `SameSite` di produksi, token email/reset
sekali pakai ber-hash, rate limit, dan pesan anti-enumerasi.

## Keputusan

1. **Kata sandi** — 15–256 karakter (spasi dihitung), ditolak bila ada di
   blocklist offline (frasa umum panjang). Hash Argon2id dengan salt acak per
   hash; verifikasi dijalankan di `spawn_blocking`. Login dengan email tidak
   dikenal tetap menjalankan verifikasi dummy agar waktu respons mirip.
2. **Sesi opaque** — token acak 256-bit (hex) dari `OsRng`. Hanya SHA-256 token
   yang disimpan (`sessions.token_hash BYTEA UNIQUE`). Token mentah hanya ada
   di cookie browser dan tidak pernah di badan JSON.
3. **Cookie** — `Path=/; HttpOnly; SameSite=Lax`; `Max-Age` mengikuti sisa
   umur absolut sesi. Di produksi `Secure` wajib dan nama default
   `__Host-keepsafe_session` (divalidasi saat start: `__Host-` mensyaratkan
   `Secure`, `Path=/`, tanpa atribut `Domain`). Pengembangan memakai
   `keepsafe_session` tanpa `Secure` karena berjalan di HTTP lokal.
4. **Kedaluwarsa ganda** — idle `SESSION_IDLE_MINUTES` (default 30) diperiksa
   terhadap `last_seen_at` (diperbarui saat akses); absolut
   `SESSION_ABSOLUTE_HOURS` (default 24) disimpan di `expires_at`.
5. **Pencabutan** — logout mencabut sesi saat ini dan selalu menghapus cookie;
   pengguna dapat mencabut sesi tertentu atau semua sesi; reset kata sandi
   mencabut semua sesi; ubah kata sandi mencabut semua sesi lain; hapus akun
   mencabut semuanya.
6. **Token sekali pakai** — verifikasi email (24 jam) dan reset kata sandi (30
   menit; meminta ulang menggugurkan token sebelumnya). Disimpan sebagai
   SHA-256; dikonsumsi secara atomik (`UPDATE … WHERE used_at IS NULL AND
   expires_at > now() RETURNING`). Verifikasi email juga meminta kata sandi dari
   pendaftaran terakhir; tanpa itu, orang yang lebih dulu mendaftarkan email milik
   orang lain bisa mendapat akun yang diaktifkan pemiliknya.
7. **Anti-enumerasi** — register dan lupa kata sandi selalu `202` dengan pesan
   generik; login salah selalu `401 invalid_credentials`; sumber daya milik
   akun lain selalu `404`.
8. **Rate limit** (fixed window; adapter `memory` per proses untuk
   dev/single-instance, atau `postgres` bersama lewat tabel
   `rate_limit_buckets` — wajib di produksi; kunci disimpan sebagai hash
   SHA-256 dari `scope` + kunci, jendela memakai jam database, galat backend =
   fail-closed):

   | Scope | Batas | Kunci |
   |---|---|---|
   | `login:ip` | `MAX_LOGIN_ATTEMPTS_PER_IP` (default 30) / 15 menit | IP klien |
   | `login:email` | `MAX_LOGIN_ATTEMPTS_PER_EMAIL` (default 10) / 15 menit | email |
   | `register:ip` | 10 / jam | IP klien |
   | `register:email` | 5 / jam | email |
   | `forgot:ip` | 10 / jam | IP klien |
   | `forgot:email` | 5 / jam | email |
   | `reauth:user` | 5 / 15 menit | ID pengguna |
   | `export:user` | 3 / jam | ID pengguna |
   | `delete:user` | 5 / jam | ID pengguna |
   | `change_password:user` | 5 / 15 menit | ID pengguna |
   | `upload:user` | 60 / jam | ID pengguna |
   | scope tak dikenal | 10 / 15 menit (fail-closed) | — |

   Respons `429` selalu menyertakan `Retry-After`. Frasa konfirmasi hapus akun
   yang salah ditolak `422` sebelum kuota `delete:user`/`reauth:user` dipakai.

## Alternatif yang dipertimbangkan

- **JWT stateless di localStorage.** Ditolak: tidak dapat dicabut seketika,
  rentan XSS, dan memerlukan rotasi kunci.
- **Sesi di sisi server dengan cookie biasa tanpa `__Host-`.** Ditolak:
  `__Host-` mencegah cookie ditimpa oleh subdomain.
- **SameSite=Strict.** Ditolak: merusak navigasi dari tautan email verifikasi
  atau reset; `Lax` ditambah pemeriksaan `Origin` + Fetch Metadata pada semua
  metode tidak aman sudah memadai.

## Konsekuensi

- Positif: kebocoran tabel `sessions`/`auth_tokens` tidak dapat dipakai untuk
  mengambil alih akun; XSS tidak dapat membaca cookie sesi.
- Negatif: setiap permintaan terautentikasi melakukan satu kueri sesi + update
  `last_seen_at`; dengan `RATE_LIMIT_DRIVER=postgres` setiap aksi yang dibatasi
  menambah satu tulis ke PostgreSQL (belum diuji beban); blocklist offline
  dilengkapi pemeriksaan HIBP k-anonymity (`HIBP_ENABLED`) saat daftar, reset, dan
  ubah kata sandi; pemeriksaan dilewati bila layanan tak terjangkau.
