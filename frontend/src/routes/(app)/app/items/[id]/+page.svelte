<script lang="ts">
  import { invalidateAll, goto } from '$app/navigation';
  import Icon from '#lib/components/Icon.svelte';
  import StatusBadge from '#lib/components/StatusBadge.svelte';
  import { api, failureMessage, type Outcome } from '#lib/api';
  import { formatDateOnly, formatDateTime, formatPrice } from '#lib/format';
  import { documentStatusInfo } from '#lib/labels';
  import type { PageData } from './$types';
  import EditItemForm from './EditItemForm.svelte';
  import NewWarrantyForm from './NewWarrantyForm.svelte';
  import WarrantyCard from './WarrantyCard.svelte';

  let { data }: { data: PageData } = $props();

  const item = $derived(data.item);
  const warranties = $derived(data.warranties);
  const documents = $derived(data.documents);

  let notice = $state('');
  let errorText = $state('');
  let editingItem = $state(false);
  let confirmDelete = $state(false);
  let deleting = $state(false);

  function report(outcome: Outcome = {}) {
    notice = outcome.notice ?? '';
    errorText = outcome.error ?? '';
  }

  function startEdit() {
    report();
    editingItem = true;
  }

  async function deleteItem() {
    report();
    deleting = true;
    const result = await api('DELETE', `/items/${item.id}`, { redirectOn401: true });
    deleting = false;
    if (result.ok) {
      await goto('/app/items');
    } else {
      confirmDelete = false;
      report({ error: failureMessage(result) });
      await invalidateAll();
    }
  }
</script>

<svelte:head>
  <title>{item.name} — KeepSafe</title>
</svelte:head>

<a href="/app/items" class="link inline-flex items-center gap-1.5 text-sm font-semibold">
  <Icon name="arrow-left" size={15} /> Semua barang
</a>

<header class="mt-4 flex flex-col gap-4 sm:flex-row sm:items-start sm:justify-between">
  <div class="min-w-0">
    <p class="eyebrow">Barang</p>
    <h1 class="mt-2 break-words text-3xl sm:text-4xl">{item.name}</h1>
    <p class="mt-2 text-sm text-ink-faint">
      Dicatat {formatDateTime(item.created_at, data.user.timezone)} · Diperbarui
      {formatDateTime(item.updated_at, data.user.timezone)}
    </p>
  </div>
  {#if !editingItem}
    <div class="flex shrink-0 flex-wrap gap-2">
      <button class="btn btn-secondary btn-sm" type="button" onclick={startEdit}>
        <Icon name="edit" size={15} /> Ubah barang
      </button>
      <button
        class="btn btn-danger-outline btn-sm"
        type="button"
        onclick={() => (confirmDelete = true)}
      >
        <Icon name="trash" size={15} /> Hapus
      </button>
    </div>
  {/if}
</header>

{#if notice}
  <div class="alert alert-success mt-5" role="status">{notice}</div>
{/if}
{#if errorText}
  <div class="alert alert-error mt-5" role="alert">{errorText}</div>
{/if}

{#if confirmDelete}
  <div class="alert alert-warn mt-5" role="alertdialog" aria-labelledby="hapus-barang-judul">
    <h2 id="hapus-barang-judul" class="font-sans text-base font-bold">Hapus barang ini?</h2>
    <p class="mt-1.5 text-sm">
      Garansi milik barang ini ikut dihapus dan pengingat terjadwalnya dibatalkan. Dokumen Anda
      tetap tersimpan, tetapi tidak lagi terhubung ke barang. Tindakan ini tidak dapat dibatalkan.
    </p>
    <div class="mt-3 flex flex-wrap gap-2">
      <button class="btn btn-danger btn-sm" type="button" onclick={deleteItem} disabled={deleting}>
        {#if deleting}
          <Icon name="loader" size={15} class="animate-spin" /> Menghapus…
        {:else}
          Ya, hapus barang
        {/if}
      </button>
      <button class="btn btn-secondary btn-sm" type="button" onclick={() => (confirmDelete = false)}>
        Batal
      </button>
    </div>
  </div>
{/if}

{#if editingItem}
  <EditItemForm {item} {report} onclose={() => (editingItem = false)} />
{:else}
  <section class="card mt-6 p-5 sm:p-6" aria-labelledby="info-barang">
    <h2 id="info-barang" class="text-xl">Informasi barang</h2>
    <dl class="mt-4 grid gap-x-8 gap-y-3.5 text-sm sm:grid-cols-2">
      <div>
        <dt class="text-xs font-semibold uppercase tracking-wide text-ink-faint">Tanggal pembelian</dt>
        <dd class="mt-1 font-medium">{item.purchased_on ? formatDateOnly(item.purchased_on) : 'Belum dicatat'}</dd>
      </div>
      <div>
        <dt class="text-xs font-semibold uppercase tracking-wide text-ink-faint">Harga</dt>
        <dd class="mt-1 font-medium font-numeric">{item.price ? formatPrice(item.price, item.currency) : 'Belum dicatat'}</dd>
      </div>
      <div>
        <dt class="text-xs font-semibold uppercase tracking-wide text-ink-faint">Toko / penjual</dt>
        <dd class="mt-1 font-medium">{item.merchant || 'Belum dicatat'}</dd>
      </div>
      <div>
        <dt class="text-xs font-semibold uppercase tracking-wide text-ink-faint">Jumlah garansi</dt>
        <dd class="mt-1 font-medium">{warranties.length} garansi tercatat</dd>
      </div>
      {#if item.description}
        <div class="sm:col-span-2">
          <dt class="text-xs font-semibold uppercase tracking-wide text-ink-faint">Deskripsi</dt>
          <dd class="mt-1 whitespace-pre-line text-ink-soft">{item.description}</dd>
        </div>
      {/if}
    </dl>
  </section>
{/if}

<!-- Warranties -->
<section class="mt-8" aria-labelledby="garansi-judul">
  <div class="flex items-end justify-between gap-3">
    <div>
      <h2 id="garansi-judul" class="text-2xl">Garansi</h2>
      <p class="mt-1 text-sm text-ink-soft">
        Satu barang bisa punya beberapa garansi, misalnya garansi toko dan garansi pabrikan.
      </p>
    </div>
  </div>

  {#if warranties.length === 0}
    <div class="card-flat mt-4 border-dashed p-5 text-sm text-ink-soft">
      Belum ada garansi untuk barang ini. Tambahkan di formulir di bawah — tanggal berakhir
      menentukan status dan pengingat.
    </div>
  {:else}
    <ul class="mt-4 grid gap-4">
      {#each warranties as warranty (warranty.id)}
        <WarrantyCard {warranty} {documents} titles={data.documentTitles} {report} />
      {/each}
    </ul>
  {/if}

  <NewWarrantyForm itemId={item.id} {report} />
</section>

<!-- Documents -->
<section class="mt-8" aria-labelledby="dokumen-barang">
  <div class="flex flex-col gap-3 sm:flex-row sm:items-end sm:justify-between">
    <div>
      <h2 id="dokumen-barang" class="text-2xl">Dokumen barang ini</h2>
      <p class="mt-1 text-sm text-ink-soft">Unduhan hanya tersedia untuk dokumen berstatus Tersedia.</p>
    </div>
    <a href="/app/documents?item={item.id}#unggah" class="btn btn-secondary btn-sm shrink-0">
      <Icon name="upload" size={15} /> Unggah dokumen untuk barang ini
    </a>
  </div>

  {#if documents.length === 0}
    <div class="card-flat mt-4 border-dashed p-5 text-sm text-ink-soft">
      Belum ada dokumen yang terkait ke barang ini. Unggah nota atau kartu garansi agar mudah
      ditemukan saat dibutuhkan.
    </div>
  {:else}
    <ul class="mt-4 grid gap-3">
      {#each documents as doc (doc.id)}
        {@const statusInfo = documentStatusInfo(doc.status)}
        <li class="card flex flex-col gap-3 p-4 sm:flex-row sm:items-center sm:justify-between">
          <div class="min-w-0">
            <div class="flex flex-wrap items-center gap-2">
              <a href="/app/documents/{doc.id}" class="font-semibold hover:text-brand hover:underline">{doc.title}</a>
              <StatusBadge info={statusInfo} size="sm" />
            </div>
            <p class="mt-1 text-sm text-ink-soft">
              {doc.original_filename || 'Nama berkas belum ada'} · {doc.size_bytes
                ? `${Math.max(1, Math.round(doc.size_bytes / 1024))} KB`
                : 'Ukuran belum diketahui'}
            </p>
          </div>
          <div class="flex shrink-0 flex-wrap gap-2">
            <a href="/app/documents/{doc.id}" class="btn btn-secondary btn-sm">Detail</a>
            {#if doc.status === 'available'}
              <a href="/api/v1/documents/{doc.id}/content" class="btn btn-primary btn-sm" download>
                <Icon name="download" size={15} /> Unduh
              </a>
            {/if}
          </div>
        </li>
      {/each}
    </ul>
  {/if}
</section>
