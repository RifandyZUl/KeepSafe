# ADR 0005 — Frontend SvelteKit same-origin dengan CSP ketat dan sesi di cookie

- **Status:** Diterima
- **Tanggal:** 2026-12-17

## Konteks

Antarmuka harus mobile-first, mudah diakses, dan tahan XSS. Token sesi tidak
boleh terbaca JavaScript. Halaman privat harus terlindungi bahkan bila API
sedang tidak dapat dijangkau. SvelteKit mendukung SSR dan *form action*, dan
adapter-node memungkinkan deployment container mandiri di belakang Caddy.

## Keputusan

1. **Semua panggilan API dari browser bersifat same-origin** ke `/api/v1/...`
   (`credentials: 'same-origin'`). Tidak ada token di JavaScript, tidak ada
   CORS.
2. **SSR memanggil API internal** (`API_INTERNAL_URL`, default
   `http://127.0.0.1:8080/api/v1`) dari kode server SvelteKit, meneruskan
   cookie pengguna dan header `Origin` (fallback `PUBLIC_BASE_URL` lalu
   `event.url.origin`).
3. **Form action autentikasi** (`/login`, `/register`, `/forgot-password`,
   `/reset-password`, `/verify-email`) berjalan di server. `Set-Cookie` dari API
   ditangkap ke `locals.pendingCookies` dan ditempelkan ke respons oleh hook.
4. **Gerbang `/app/*` fail-closed**: hook memanggil `GET /auth/me`; kegagalan
   apa pun (401, 5xx, timeout, API mati) dialihkan ke `/login?next=...`.
   `next` hanya diterima bila path relatif internal.
5. **Logout** selalu `POST /logout` yang memanggil API dan menghapus cookie.
6. **CSP ketat** dikonfigurasi di `svelte.config.js` dengan `mode: 'auto'`
   (nonce/hash untuk skrip): `default-src 'self'`; `script-src 'self'`;
   `style-src 'self'`; `style-src-attr 'unsafe-inline'`;
   `img-src 'self' data:`; `font-src 'self' data:`; `connect-src 'self'`;
   `object-src 'none'`; `base-uri 'self'`; `form-action 'self'`;
   `frame-ancestors 'none'`. Mode `dev` (terdeteksi dari argumen `dev`, bukan
   `NODE_ENV`) melonggarkan inline + `ws:`/`wss:` untuk HMR.
   `app.html` tidak memakai atribut `style` inline; aturan
   `#app-shell { display: contents; }` ada di `app.css`.
7. **Aset lokal**: font dibundel lewat `@fontsource-variable`; ikon berupa SVG
   inline yang dikendalikan kode (bukan `{@html}` dari data pengguna).
8. **Adapter-node** memerlukan `ORIGIN` yang sama dengan origin publik;
   `PUBLIC_BASE_URL`, `API_INTERNAL_URL`, `HOST`, `PORT` diatur lewat
   lingkungan.

## Alternatif yang dipertimbangkan

- **SPA murni (Vite + klien fetch).** Ditolak: kehilangan SSR, gerbang
  autentikasi server, dan memerlukan penanganan token di klien.
- **`style-src` dengan `'unsafe-inline'` di produksi.** Ditolak; hanya atribut
  `style` yang dilonggarkan (`style-src-attr`), sementara elemen `<style>` dan
  stylesheet tetap `'self'` + hash/nonce bila perlu.
- **Menyimpan sesi di `localStorage`.** Ditolak: dapat dibaca XSS.

## Konsekuensi

- Positif: diverifikasi di peramban nyata (Edge) bahwa halaman utama dan
  halaman privat terhidrasi tanpa pelanggaran CSP dan tanpa galat konsol; build
  `node build` mengirim CSP dengan nonce dan tanpa header CORS longgar.
- Negatif: `svelte.config.js` harus mengetahui mode dev dengan benar; HTML
  tidak boleh memuat skrip/gaya inline di luar mekanisme SvelteKit. Server
  SvelteKit harus dapat menjangkau API internal dan API harus mengenali origin
  publik (`ORIGIN`/`PUBLIC_BASE_URL` konsisten).
