<script lang="ts">
  import Brand from '#lib/components/Brand.svelte';
  import Icon from '#lib/components/Icon.svelte';
  import ThemeToggle from '#lib/components/ThemeToggle.svelte';

  let { children } = $props();
  const year = new Date().getFullYear();
</script>

<div class="flex min-h-screen flex-col">
  <header class="sticky top-0 z-30 border-b border-line/80 bg-canvas/90 backdrop-blur">
    <div
      class="mx-auto flex w-full max-w-6xl items-center justify-between gap-4 px-4 py-3 sm:px-6"
    >
      <Brand />
      <nav aria-label="Navigasi utama" class="hidden items-center gap-6 text-sm font-medium text-ink-soft md:flex">
        <a class="hover:text-brand" href="/#cara-kerja">Cara kerja</a>
        <a class="hover:text-brand" href="/#keamanan">Keamanan</a>
        <a class="hover:text-brand" href="/legal/privacy">Privasi</a>
        <a class="hover:text-brand" href="/legal/terms">Ketentuan</a>
      </nav>
      <div class="flex items-center gap-0.5 sm:gap-2">
        <ThemeToggle />
        <a href="/login" class="btn btn-ghost btn-sm px-2 sm:px-3">Masuk</a>
        <a href="/register" class="btn btn-primary btn-sm">Daftar</a>
      </div>
    </div>
  </header>

  <main id="main" class="flex-1">
    {@render children()}
  </main>

  <footer class="mt-16 border-t border-line bg-muted/60">
    <div class="mx-auto grid w-full max-w-6xl gap-8 px-4 py-10 sm:px-6 md:grid-cols-[1.4fr_1fr_1fr]">
      <div>
        <Brand />
        <p class="mt-3 max-w-sm text-sm leading-relaxed text-ink-soft">
          Arsip pribadi untuk nota, kartu garansi, dan manual barang Anda. Dibangun dengan
          prinsip minimisasi data: simpan yang perlu, jangan yang berisiko.
        </p>
        <p class="mt-3 text-xs text-ink-faint">
          Versi pratinjau beta. Kebijakan dan ketentuan di situs ini masih berupa draf yang
          perlu ditinjau sebelum peluncuran publik.
        </p>
      </div>
      <div>
        <h2 class="font-sans text-xs font-bold uppercase tracking-[0.14em] text-ink-faint">Produk</h2>
        <ul class="mt-3 grid gap-2 text-sm">
          <li><a class="link" href="/#cara-kerja">Cara kerja</a></li>
          <li><a class="link" href="/#keamanan">Keamanan &amp; privasi</a></li>
          <li><a class="link" href="/register">Buat akun</a></li>
          <li><a class="link" href="/login">Masuk</a></li>
        </ul>
      </div>
      <div>
        <h2 class="font-sans text-xs font-bold uppercase tracking-[0.14em] text-ink-faint">Legal &amp; kontak</h2>
        <ul class="mt-3 grid gap-2 text-sm">
          <li><a class="link" href="/legal/privacy">Kebijakan Privasi</a></li>
          <li><a class="link" href="/legal/terms">Ketentuan Penggunaan</a></li>
          <li>
            <span class="inline-flex items-center gap-1.5 text-ink-soft">
              <Icon name="shield" size={14} />
              Laporan keamanan: <span class="font-mono text-[0.8rem]">keamanan@keepsafe.example</span>
            </span>
          </li>
        </ul>
      </div>
    </div>
    <div class="border-t border-line/70">
      <div
        class="mx-auto flex w-full max-w-6xl flex-col gap-1 px-4 py-4 text-xs text-ink-faint sm:flex-row sm:items-center sm:justify-between sm:px-6"
      >
        <p>© {year} KeepSafe. Pratinjau beta — bukan layanan siaga 24/7.</p>
        <p>Alamat email kontak di atas adalah placeholder yang wajib diganti sebelum rilis publik.</p>
      </div>
    </div>
  </footer>
</div>
