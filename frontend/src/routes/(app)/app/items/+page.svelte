<script lang="ts">
  import { untrack } from 'svelte';
  import { afterNavigate, beforeNavigate, goto } from '$app/navigation';
  import Icon from '#lib/components/Icon.svelte';
  import { formatDateOnly, formatPrice } from '#lib/format';
  import type { PageData } from './$types';

  let { data }: { data: PageData } = $props();

  let query = $state(untrack(() => data.search));
  let timer: ReturnType<typeof setTimeout> | undefined;

  function searchSoon() {
    clearTimeout(timer);
    timer = setTimeout(() => {
      const search = query.trim();
      // Selalu bernavigasi, juga bila teksnya kembali semula: itu membatalkan pencarian yang masih berjalan.
      void goto(search ? `/app/items?${new URLSearchParams({ search })}` : '/app/items', {
        reset: false,
        replace: true
      });
    }, 300);
  }

  beforeNavigate(() => clearTimeout(timer));
  // Hasil pencarian langsung ('goto') tidak boleh menimpa huruf yang sedang diketik.
  afterNavigate(({ type }) => {
    if (type !== 'goto' && type !== 'enter') query = data.search;
  });

  function nextHref(cursor: string): string {
    const params = new URLSearchParams();
    if (data.search) params.set('search', data.search);
    params.set('cursor', cursor);
    return `?${params.toString()}`;
  }
</script>

<svelte:head>
  <title>Barang — KeepSafe</title>
</svelte:head>

<header class="flex flex-col gap-4 sm:flex-row sm:items-end sm:justify-between">
  <div>
    <p class="eyebrow">Barang</p>
    <h1 class="mt-2 text-3xl sm:text-4xl">Daftar barang</h1>
    <p class="mt-2 text-ink-soft">Setiap barang menyimpan metadata, garansi, dan dokumen pendukungnya.</p>
  </div>
  <a href="/app/items/new" class="btn btn-primary btn-sm shrink-0">
    <Icon name="plus" size={16} /> Tambah barang
  </a>
</header>

<div class="mt-6 card p-4 sm:p-5">
  <form method="GET" class="flex flex-col gap-2.5 sm:flex-row" role="search">
    <div class="relative flex-1">
      <span class="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-ink-faint">
        <Icon name="search" size={17} />
      </span>
      <label class="sr-only" for="search">Cari barang</label>
      <input
        class="input pl-10"
        id="search"
        name="search"
        type="search"
        placeholder="Cari nama, toko, atau deskripsi barang…"
        bind:value={query}
        oninput={searchSoon}
        maxlength="100"
      />
    </div>
    <div class="flex gap-2">
      <button class="btn btn-primary flex-1 sm:flex-none" type="submit">Cari</button>
      {#if data.search}
        <a class="btn btn-secondary" href="/app/items">Hapus filter</a>
      {/if}
    </div>
  </form>
  {#if data.search}
    <p class="mt-3 text-sm text-ink-soft" aria-live="polite">
      Filter aktif: menampilkan hasil untuk <span class="font-semibold text-ink">“{data.search}”</span>.
    </p>
  {/if}
</div>

{#if data.items.length === 0}
  <div class="card mt-5 border-dashed p-8 text-center">
    <span class="mx-auto grid h-12 w-12 place-items-center rounded-xl bg-muted text-ink-soft">
      <Icon name={data.search ? 'search' : 'box'} size={23} />
    </span>
    {#if data.search}
      <h2 class="mt-3 text-xl">Tidak ada barang yang cocok</h2>
      <p class="mt-1.5 text-sm text-ink-soft">Coba kata kunci lain atau hapus filter pencarian.</p>
      <a class="btn btn-secondary btn-sm mt-4" href="/app/items">Tampilkan semua barang</a>
    {:else}
      <h2 class="mt-3 text-xl">Belum ada barang</h2>
      <p class="mt-1.5 text-sm text-ink-soft">
        Catat barang pertama Anda — misalnya laptop, kamera, atau perabot yang masih bergaransi.
      </p>
      <a class="btn btn-primary btn-sm mt-4" href="/app/items/new">
        <Icon name="plus" size={16} /> Tambah barang
      </a>
    {/if}
  </div>
{:else}
  <ul class="mt-5 grid gap-3">
    {#each data.items as item (item.id)}
      <li class="card group p-4 transition hover:-translate-y-0.5 hover:shadow-lift sm:p-5">
        <div class="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
          <div class="min-w-0">
            <a href="/app/items/{item.id}" class="font-display text-[1.35rem] font-semibold leading-tight hover:text-brand hover:underline">
              {item.name}
            </a>
            {#if item.description}
              <p class="mt-1 line-clamp-2 text-sm text-ink-soft">{item.description}</p>
            {/if}
            <dl class="mt-2.5 flex flex-wrap gap-x-5 gap-y-1 text-sm text-ink-soft">
              {#if item.purchased_on}
                <div class="flex gap-1.5">
                  <dt class="text-ink-faint">Dibeli</dt>
                  <dd class="font-medium font-numeric">{formatDateOnly(item.purchased_on)}</dd>
                </div>
              {/if}
              {#if item.merchant}
                <div class="flex gap-1.5">
                  <dt class="text-ink-faint">Toko</dt>
                  <dd class="font-medium">{item.merchant}</dd>
                </div>
              {/if}
              {#if item.price}
                <div class="flex gap-1.5">
                  <dt class="text-ink-faint">Harga</dt>
                  <dd class="font-medium font-numeric">{formatPrice(item.price, item.currency)}</dd>
                </div>
              {/if}
            </dl>
          </div>
          <a href="/app/items/{item.id}" class="btn btn-secondary btn-sm shrink-0 self-start sm:self-center">
            Buka <Icon name="chevron-right" size={15} />
          </a>
        </div>
      </li>
    {/each}
  </ul>

  {#if data.nextCursor}
    <div class="mt-6 flex justify-center">
      <a class="btn btn-secondary" href={nextHref(data.nextCursor)}>Muat berikutnya</a>
    </div>
  {/if}
{/if}
