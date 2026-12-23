<script lang="ts">
  import { page } from '$app/state';
  import Brand from '#lib/components/Brand.svelte';
  import Icon from '#lib/components/Icon.svelte';

  const status = $derived(page.status);
  const message = $derived(page.error?.message ?? 'Terjadi kendala yang tidak terduga.');
  const notFound = $derived(status === 404);
</script>

<svelte:head>
  <title>{notFound ? 'Halaman tidak ditemukan' : 'Terjadi kendala'} — KeepSafe</title>
  <meta name="robots" content="noindex, nofollow" />
</svelte:head>

<div class="flex min-h-screen flex-col">
  <header class="mx-auto w-full max-w-5xl px-4 py-4 sm:px-6">
    <Brand />
  </header>
  <main id="main" class="flex flex-1 items-center justify-center px-4 pb-16 sm:px-6">
    <div class="card w-full max-w-lg p-6 text-center sm:p-8">
      <span
        class="mx-auto grid h-12 w-12 place-items-center rounded-xl {notFound
          ? 'bg-paper-deep text-ink-soft'
          : 'bg-amber-soft text-amber'}"
      >
        <Icon name={notFound ? 'search' : 'alert-triangle'} size={23} />
      </span>
      <p class="eyebrow mt-5">Kode {status ?? 'kesalahan'}</p>
      <h1 class="mt-2 text-3xl">
        {notFound ? 'Halaman tidak ditemukan' : status && status >= 500 ? 'Layanan sedang bermasalah' : 'Permintaan tidak dapat diproses'}
      </h1>
      <p class="mt-3 text-sm leading-relaxed text-ink-soft">
        {#if notFound}
          Alamat yang Anda buka tidak tersedia, sudah dipindahkan, atau bukan milik akun Anda.
        {:else if status && status >= 500}
          Server KeepSafe sedang mengalami gangguan. Coba muat ulang beberapa saat lagi.
        {:else}
          {message}
        {/if}
      </p>
      <div class="mt-6 flex flex-col justify-center gap-2.5 sm:flex-row">
        {#if notFound}
          <a class="btn btn-primary" href="/">Kembali ke beranda</a>
          <a class="btn btn-secondary" href="/app">Buka dasbor</a>
        {:else}
          <a class="btn btn-primary" href={page.url.pathname + page.url.search}>Coba lagi</a>
          <a class="btn btn-secondary" href="/app">Ke dasbor</a>
        {/if}
      </div>
    </div>
  </main>
</div>
