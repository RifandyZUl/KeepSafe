<script lang="ts">
  import Icon from '#lib/components/Icon.svelte';
  import StatusBadge from '#lib/components/StatusBadge.svelte';
  import DocumentUploader from '#lib/components/DocumentUploader.svelte';
  import { formatBytes, formatDateOnly } from '#lib/format';
  import {
    CATEGORY_LABELS,
    DOCUMENT_STATUS,
    categoryLabel,
    documentStatusInfo,
    scanResultLabel
  } from '#lib/labels';
  import type { PageData } from './$types';

  let { data }: { data: PageData } = $props();

  const filters = $derived(data.filters);
  const hasFilters = $derived(
    Boolean(filters.search || filters.category || filters.status || filters.itemId)
  );
  const selectedItem = $derived(data.items.find((item) => item.id === filters.itemId) ?? null);

  function nextHref(cursor: string): string {
    const params = new URLSearchParams();
    if (filters.search) params.set('search', filters.search);
    if (filters.category) params.set('category', filters.category);
    if (filters.status) params.set('status', filters.status);
    if (filters.itemId) params.set('item', filters.itemId);
    params.set('cursor', cursor);
    return `?${params.toString()}`;
  }
</script>

<svelte:head>
  <title>Dokumen — KeepSafe</title>
</svelte:head>

<header class="flex flex-col gap-4 sm:flex-row sm:items-end sm:justify-between">
  <div>
    <p class="eyebrow">Dokumen</p>
    <h1 class="mt-2 text-3xl sm:text-4xl">Arsip berkas</h1>
    <p class="mt-2 text-ink-soft">
      Nota, kartu garansi, dan manual yang sudah lolos pemindaian. Hanya dokumen berstatus
      Tersedia yang dapat diunduh.
    </p>
  </div>
  <a href="#unggah" class="btn btn-primary btn-sm shrink-0">
    <Icon name="upload" size={16} /> Unggah dokumen
  </a>
</header>

<div id="unggah" class="mt-6 scroll-mt-24">
  <DocumentUploader items={data.items} preselectItem={filters.itemId} />
</div>

<!-- Filters -->
<div class="card mt-6 p-4 sm:p-5">
  <form method="GET" class="grid gap-3" aria-label="Filter dokumen">
    <div class="grid gap-3 sm:grid-cols-[1.6fr_1fr_1fr]">
      <div>
        <label class="label" for="doc-search">Cari judul, nama berkas, atau catatan</label>
        <div class="relative">
          <span class="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-ink-faint">
            <Icon name="search" size={17} />
          </span>
          <input
            class="input pl-10"
            id="doc-search"
            name="search"
            type="search"
            maxlength="100"
            placeholder="Contoh: nota laptop"
            value={filters.search || null}
          />
        </div>
      </div>
      <div>
        <label class="label" for="doc-filter-category">Kategori</label>
        <select class="input" id="doc-filter-category" name="category">
          <option value="">Semua kategori</option>
          {#each Object.entries(CATEGORY_LABELS) as [value, label]}
            <option {value} selected={filters.category === value}>{label}</option>
          {/each}
        </select>
      </div>
      <div>
        <label class="label" for="doc-filter-status">Status</label>
        <select class="input" id="doc-filter-status" name="status">
          <option value="">Semua status</option>
          {#each Object.entries(DOCUMENT_STATUS).filter(([value]) => value !== 'deleted') as [value, info]}
            <option {value} selected={filters.status === value}>{info.label}</option>
          {/each}
        </select>
      </div>
    </div>
    {#if data.items.length > 0}
      <div class="grid gap-3 sm:grid-cols-[1.6fr_auto] sm:items-end">
        <div>
          <label class="label" for="doc-filter-item">Terkait barang</label>
          <select class="input" id="doc-filter-item" name="item">
            <option value="">Semua barang</option>
            {#each data.items as item (item.id)}
              <option value={item.id} selected={filters.itemId === item.id}>{item.name}</option>
            {/each}
          </select>
        </div>
        <div class="flex gap-2">
          <button class="btn btn-primary flex-1 sm:flex-none" type="submit">Terapkan filter</button>
          {#if hasFilters}
            <a class="btn btn-secondary" href="/app/documents">Hapus filter</a>
          {/if}
        </div>
      </div>
    {:else if hasFilters}
      <div class="flex gap-2">
        <button class="btn btn-primary" type="submit">Terapkan filter</button>
        <a class="btn btn-secondary" href="/app/documents">Hapus filter</a>
      </div>
    {/if}
  </form>
  {#if selectedItem}
    <p class="mt-3 text-sm text-ink-soft" aria-live="polite">
      Menampilkan dokumen untuk barang
      <a class="link font-semibold" href="/app/items/{selectedItem.id}">{selectedItem.name}</a>.
    </p>
  {/if}
</div>

{#if data.documents.length === 0}
  <div class="card mt-5 border-dashed p-8 text-center">
    <span class="mx-auto grid h-12 w-12 place-items-center rounded-xl bg-paper-deep text-ink-soft">
      <Icon name={hasFilters ? 'search' : 'file-text'} size={23} />
    </span>
    {#if hasFilters}
      <h2 class="mt-3 text-xl">Tidak ada dokumen yang cocok</h2>
      <p class="mt-1.5 text-sm text-ink-soft">
        Coba longgarkan filter, atau unggah dokumen baru dengan formulir di atas.
      </p>
      <a class="btn btn-secondary btn-sm mt-4" href="/app/documents">Tampilkan semua dokumen</a>
    {:else}
      <h2 class="mt-3 text-xl">Belum ada dokumen</h2>
      <p class="mx-auto mt-1.5 max-w-md text-sm text-ink-soft">
        Unggah nota, kartu garansi, atau manual pertama Anda lewat formulir di atas. Berkas akan
        diperiksa lebih dulu sebelum bisa diunduh.
      </p>
    {/if}
  </div>
{:else}
  <ul class="mt-5 grid gap-3">
    {#each data.documents as doc (doc.id)}
      {@const statusInfo = documentStatusInfo(doc.status)}
      <li class="card flex flex-col gap-3 p-4 sm:p-5">
        <div class="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
          <div class="min-w-0">
            <div class="flex flex-wrap items-center gap-2">
              <a
                href="/app/documents/{doc.id}"
                class="font-display text-[1.2rem] font-semibold leading-snug hover:text-forest hover:underline"
              >
                {doc.title}
              </a>
              <StatusBadge info={statusInfo} size="sm" />
            </div>
            <p class="mt-1 text-sm text-ink-soft">
              {categoryLabel(doc.category)}
              {#if doc.item_id && doc.item_name}
                <span aria-hidden="true"> · </span>
                <a class="link" href="/app/items/{doc.item_id}">{doc.item_name}</a>
              {/if}
            </p>
            <dl class="mt-2 flex flex-wrap gap-x-5 gap-y-1 text-xs text-ink-faint">
              {#if doc.original_filename}
                <div class="flex gap-1">
                  <dt>Berkas</dt>
                  <dd class="max-w-[16rem] truncate font-medium text-ink-soft" title={doc.original_filename}>
                    {doc.original_filename}
                  </dd>
                </div>
              {/if}
              {#if doc.size_bytes}
                <div class="flex gap-1">
                  <dt>Ukuran</dt>
                  <dd class="font-medium text-ink-soft">{formatBytes(doc.size_bytes)}</dd>
                </div>
              {/if}
              <div class="flex gap-1">
                <dt>Diunggah</dt>
                <dd class="font-medium text-ink-soft">{formatDateOnly(doc.created_at)}</dd>
              </div>
            </dl>
            {#if doc.status === 'rejected' || doc.status === 'failed'}
              <p class="mt-2 text-xs font-medium text-rust">
                {scanResultLabel(doc.scan_result)}
              </p>
            {/if}
          </div>
          <div class="flex shrink-0 flex-wrap gap-2">
            {#if doc.status === 'available'}
              <a
                class="btn btn-primary btn-sm"
                href="/api/v1/documents/{doc.id}/content"
                download
                aria-label="Unduh {doc.title}"
              >
                <Icon name="download" size={15} /> Unduh
              </a>
            {/if}
            <a class="btn btn-secondary btn-sm" href="/app/documents/{doc.id}">
              Detail <Icon name="chevron-right" size={14} />
            </a>
          </div>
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
