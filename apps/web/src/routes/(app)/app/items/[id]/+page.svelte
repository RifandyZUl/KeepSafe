<script lang="ts">
  import { invalidateAll, goto } from '$app/navigation';
  import Icon from '#lib/components/Icon.svelte';
  import StatusBadge from '#lib/components/StatusBadge.svelte';
  import { api, failureMessage, fieldMessage, type ApiFailure } from '#lib/api';
  import {
    dateInputValue,
    formatDateOnly,
    formatDateTime,
    formatDaysRemaining,
    formatPrice,
    shortId
  } from '#lib/format';
  import { WARRANTY_STATUS, documentStatusInfo } from '#lib/labels';
  import type { ItemView, WarrantyView } from '#lib/types';
  import type { PageData } from './$types';

  let { data }: { data: PageData } = $props();

  const item = $derived(data.item);
  const warranties = $derived(data.warranties);
  const documents = $derived(data.documents);
  const titles = $derived(data.documentTitles);

  let notice = $state('');
  let errorText = $state('');
  let busy = $state<string | null>(null);

  // ------------------------------------------------------------------ item
  let editingItem = $state(false);
  let confirmDeleteItem = $state(false);
  let itemForm = $state({
    name: '',
    description: '',
    purchased_on: '',
    price: '',
    currency: 'IDR',
    merchant: ''
  });
  let itemFieldErrors = $state<Record<string, string>>({});

  const BASE_CURRENCIES = ['IDR', 'USD', 'SGD', 'MYR', 'EUR', 'AUD', 'JPY'];

  function currencyOptions(): string[] {
    return BASE_CURRENCIES.includes(itemForm.currency)
      ? BASE_CURRENCIES
      : [...BASE_CURRENCIES, itemForm.currency];
  }

  function startEditItem() {
    itemForm = {
      name: item.name,
      description: item.description ?? '',
      purchased_on: dateInputValue(item.purchased_on),
      price: item.price ?? '',
      currency: item.currency,
      merchant: item.merchant ?? ''
    };
    itemFieldErrors = {};
    errorText = '';
    editingItem = true;
  }

  async function saveItem(event: SubmitEvent) {
    event.preventDefault();
    errorText = '';
    itemFieldErrors = {};
    const body: Record<string, unknown> = {
      name: itemForm.name.trim(),
      currency: itemForm.currency,
      description: itemForm.description.trim() ? itemForm.description.trim() : null,
      purchased_on: itemForm.purchased_on ? itemForm.purchased_on : null,
      price: itemForm.price.trim() ? itemForm.price.trim() : null,
      merchant: itemForm.merchant.trim() ? itemForm.merchant.trim() : null
    };
    busy = 'item-save';
    const result = await api<ItemView>('PATCH', `/items/${item.id}`, {
      body,
      redirectOn401: true
    });
    busy = null;
    if (result.ok) {
      editingItem = false;
      notice = 'Perubahan barang disimpan.';
      await invalidateAll();
    } else {
      const fields: Record<string, string> = {};
      for (const f of result.fields) fields[f.field] = f.message;
      itemFieldErrors = fields;
      errorText = failureMessage(result);
    }
  }

  async function deleteItem() {
    errorText = '';
    busy = 'item-delete';
    const result = await api('DELETE', `/items/${item.id}`, { redirectOn401: true });
    busy = null;
    if (result.ok) {
      await goto('/app/items');
    } else {
      errorText = failureMessage(result);
      confirmDeleteItem = false;
      await invalidateAll();
    }
  }

  // ------------------------------------------------------------- warranties
  type WarrantyForm = { provider: string; start_date: string; end_date: string; terms: string };

  const emptyWarranty = (): WarrantyForm => ({ provider: '', start_date: '', end_date: '', terms: '' });

  let newWarranty = $state<WarrantyForm>(emptyWarranty());
  let newWarrantyErrors = $state<Record<string, string>>({});
  let editingWarrantyId = $state<string | null>(null);
  let warrantyForm = $state<WarrantyForm>(emptyWarranty());
  let warrantyFieldErrors = $state<Record<string, string>>({});
  let confirmDeleteWarrantyId = $state<string | null>(null);
  let linkPick = $state<Record<string, string>>({});

  function warrantyBody(form: WarrantyForm): Record<string, unknown> {
    return {
      provider: form.provider.trim() ? form.provider.trim() : null,
      start_date: form.start_date ? form.start_date : null,
      end_date: form.end_date ? form.end_date : null,
      terms: form.terms.trim() ? form.terms.trim() : null
    };
  }

  function validateRange(form: WarrantyForm): string | null {
    if (form.start_date && form.end_date && form.end_date < form.start_date) {
      return 'Tanggal berakhir tidak boleh lebih awal dari tanggal mulai.';
    }
    return null;
  }

  function collectFields(failure: ApiFailure): Record<string, string> {
    const fields: Record<string, string> = {};
    for (const f of failure.fields) fields[f.field] = f.message;
    return fields;
  }

  async function createWarranty(event: SubmitEvent) {
    event.preventDefault();
    errorText = '';
    newWarrantyErrors = {};
    const rangeError = validateRange(newWarranty);
    if (rangeError) {
      newWarrantyErrors = { end_date: rangeError };
      return;
    }
    busy = 'warranty-create';
    const result = await api<WarrantyView>('POST', '/warranties', {
      body: { item_id: item.id, ...warrantyBody(newWarranty) },
      redirectOn401: true
    });
    busy = null;
    if (result.ok) {
      newWarranty = emptyWarranty();
      notice = result.data.status === 'unknown'
        ? 'Garansi ditambahkan. Isi tanggal berakhir agar status dan pengingat dapat dihitung.'
        : 'Garansi ditambahkan dan jadwal pengingat disiapkan.';
      await invalidateAll();
    } else {
      newWarrantyErrors = collectFields(result);
      errorText = failureMessage(result);
    }
  }

  function startEditWarranty(w: WarrantyView) {
    editingWarrantyId = w.id;
    warrantyFieldErrors = {};
    errorText = '';
    confirmDeleteWarrantyId = null;
    warrantyForm = {
      provider: w.provider ?? '',
      start_date: dateInputValue(w.start_date),
      end_date: dateInputValue(w.end_date),
      terms: w.terms ?? ''
    };
  }

  async function saveWarranty(event: SubmitEvent, w: WarrantyView) {
    event.preventDefault();
    errorText = '';
    warrantyFieldErrors = {};
    const rangeError = validateRange(warrantyForm);
    if (rangeError) {
      warrantyFieldErrors = { end_date: rangeError };
      return;
    }
    busy = `warranty-save:${w.id}`;
    const result = await api<WarrantyView>('PATCH', `/warranties/${w.id}`, {
      body: warrantyBody(warrantyForm),
      redirectOn401: true
    });
    busy = null;
    if (result.ok) {
      editingWarrantyId = null;
      notice = 'Garansi diperbarui. Pengingat dijadwalkan ulang bila tanggal berakhir berubah.';
      await invalidateAll();
    } else {
      warrantyFieldErrors = collectFields(result);
      errorText = failureMessage(result);
    }
  }

  async function deleteWarranty(w: WarrantyView) {
    errorText = '';
    busy = `warranty-delete:${w.id}`;
    const result = await api('DELETE', `/warranties/${w.id}`, { redirectOn401: true });
    busy = null;
    confirmDeleteWarrantyId = null;
    if (result.ok) {
      notice = 'Garansi dihapus dan pengingat terjadwalnya dibatalkan.';
      await invalidateAll();
    } else {
      errorText = failureMessage(result);
    }
  }

  async function linkDocument(w: WarrantyView) {
    const documentId = linkPick[w.id];
    if (!documentId) return;
    errorText = '';
    busy = `warranty-link:${w.id}`;
    const result = await api('POST', `/warranties/${w.id}/documents`, {
      body: { document_id: documentId },
      redirectOn401: true
    });
    busy = null;
    if (result.ok) {
      linkPick = { ...linkPick, [w.id]: '' };
      notice = 'Dokumen ditautkan ke garansi.';
      await invalidateAll();
    } else {
      errorText = failureMessage(result);
    }
  }

  async function unlinkDocument(w: WarrantyView, documentId: string) {
    errorText = '';
    busy = `warranty-unlink:${w.id}:${documentId}`;
    const result = await api('DELETE', `/warranties/${w.id}/documents`, {
      body: { document_id: documentId },
      redirectOn401: true
    });
    busy = null;
    if (result.ok) {
      notice = 'Tautan dokumen ke garansi dilepas. Dokumen tetap tersimpan.';
      await invalidateAll();
    } else {
      errorText = failureMessage(result);
    }
  }

  function linkableDocuments(w: WarrantyView) {
    return documents.filter((doc) => !w.document_ids.includes(doc.id));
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
      <button class="btn btn-secondary btn-sm" type="button" onclick={startEditItem}>
        <Icon name="edit" size={15} /> Ubah barang
      </button>
      <button
        class="btn btn-danger-outline btn-sm"
        type="button"
        onclick={() => (confirmDeleteItem = true)}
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

{#if confirmDeleteItem}
  <div class="alert alert-warn mt-5" role="alertdialog" aria-labelledby="hapus-barang-judul">
    <h2 id="hapus-barang-judul" class="font-sans text-base font-bold">Hapus barang ini?</h2>
    <p class="mt-1.5 text-sm">
      Garansi milik barang ini ikut dihapus dan pengingat terjadwalnya dibatalkan. Dokumen Anda
      tetap tersimpan, tetapi tidak lagi terhubung ke barang. Tindakan ini tidak dapat dibatalkan.
    </p>
    <div class="mt-3 flex flex-wrap gap-2">
      <button class="btn btn-danger btn-sm" type="button" onclick={deleteItem} disabled={busy === 'item-delete'}>
        {#if busy === 'item-delete'}
          <Icon name="loader" size={15} class="animate-spin" /> Menghapus…
        {:else}
          Ya, hapus barang
        {/if}
      </button>
      <button class="btn btn-secondary btn-sm" type="button" onclick={() => (confirmDeleteItem = false)}>
        Batal
      </button>
    </div>
  </div>
{/if}

{#if editingItem}
  <form class="card mt-6 grid gap-5 p-5 sm:p-7" novalidate onsubmit={saveItem}>
    <h2 class="text-xl">Ubah informasi barang</h2>
    <div>
      <label class="label" for="edit-name">Nama barang <span class="text-rust" aria-hidden="true">*</span></label>
      <input
        class="input"
        id="edit-name"
        required
        maxlength="120"
        bind:value={itemForm.name}
        aria-invalid={itemFieldErrors.name ? 'true' : undefined}
      />
      {#if itemFieldErrors.name}<p class="field-error">{itemFieldErrors.name}</p>{/if}
    </div>
    <div>
      <label class="label" for="edit-description">Deskripsi</label>
      <textarea class="input" id="edit-description" rows="3" maxlength="2000" bind:value={itemForm.description}></textarea>
      {#if itemFieldErrors.description}<p class="field-error">{itemFieldErrors.description}</p>{/if}
    </div>
    <div class="grid gap-5 sm:grid-cols-2">
      <div>
        <label class="label" for="edit-purchased">Tanggal pembelian</label>
        <input class="input" id="edit-purchased" type="date" bind:value={itemForm.purchased_on} />
        {#if itemFieldErrors.purchased_on}<p class="field-error">{itemFieldErrors.purchased_on}</p>{/if}
      </div>
      <div>
        <label class="label" for="edit-merchant">Toko / penjual</label>
        <input class="input" id="edit-merchant" maxlength="160" bind:value={itemForm.merchant} />
        {#if itemFieldErrors.merchant}<p class="field-error">{itemFieldErrors.merchant}</p>{/if}
      </div>
    </div>
    <div class="grid gap-5 sm:grid-cols-[1fr_9rem]">
      <div>
        <label class="label" for="edit-price">Harga</label>
        <input
          class="input font-numeric"
          id="edit-price"
          inputmode="decimal"
          placeholder="Contoh: 12500000.50"
          bind:value={itemForm.price}
          aria-invalid={itemFieldErrors.price ? 'true' : undefined}
          aria-describedby="edit-price-hint"
        />
        <p class="hint mt-1.5" id="edit-price-hint">Kosongkan untuk menghapus harga. Tanpa titik ribuan, maksimal dua desimal.</p>
        {#if itemFieldErrors.price}<p class="field-error">{itemFieldErrors.price}</p>{/if}
      </div>
      <div>
        <label class="label" for="edit-currency">Mata uang</label>
        <select class="input" id="edit-currency" bind:value={itemForm.currency}>
          {#each currencyOptions() as code}
            <option value={code}>{code}</option>
          {/each}
        </select>
        {#if itemFieldErrors.currency}<p class="field-error">{itemFieldErrors.currency}</p>{/if}
      </div>
    </div>
    <div class="flex flex-col-reverse gap-2.5 border-t border-line pt-5 sm:flex-row sm:justify-end">
      <button class="btn btn-ghost" type="button" onclick={() => (editingItem = false)}>Batal</button>
      <button class="btn btn-primary" type="submit" disabled={busy === 'item-save'}>
        {#if busy === 'item-save'}
          <Icon name="loader" size={17} class="animate-spin" /> Menyimpan…
        {:else}
          Simpan perubahan
        {/if}
      </button>
    </div>
  </form>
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
      {#each warranties as w (w.id)}
        {@const info = WARRANTY_STATUS[w.status]}
        <li class="card p-5">
          {#if editingWarrantyId === w.id}
            <form class="grid gap-4" novalidate onsubmit={(event) => saveWarranty(event, w)}>
              <h3 class="text-lg">Ubah garansi</h3>
              <div class="grid gap-4 sm:grid-cols-2">
                <div>
                  <label class="label" for="w-provider-{w.id}">Penyedia / jenis garansi</label>
                  <input class="input" id="w-provider-{w.id}" maxlength="160" bind:value={warrantyForm.provider} placeholder="Contoh: Garansi resmi pabrikan" />
                  {#if warrantyFieldErrors.provider}<p class="field-error">{warrantyFieldErrors.provider}</p>{/if}
                </div>
                <div>
                  <span class="label">Status saat ini</span>
                  <div class="pt-1"><StatusBadge {info} /></div>
                </div>
                <div>
                  <label class="label" for="w-start-{w.id}">Tanggal mulai</label>
                  <input class="input" id="w-start-{w.id}" type="date" bind:value={warrantyForm.start_date} />
                  {#if warrantyFieldErrors.start_date}<p class="field-error">{warrantyFieldErrors.start_date}</p>{/if}
                </div>
                <div>
                  <label class="label" for="w-end-{w.id}">Tanggal berakhir</label>
                  <input
                    class="input"
                    id="w-end-{w.id}"
                    type="date"
                    bind:value={warrantyForm.end_date}
                    aria-invalid={warrantyFieldErrors.end_date ? 'true' : undefined}
                  />
                  {#if warrantyFieldErrors.end_date}<p class="field-error">{warrantyFieldErrors.end_date}</p>{/if}
                </div>
              </div>
              <div>
                <label class="label" for="w-terms-{w.id}">Catatan / ketentuan</label>
                <textarea class="input" id="w-terms-{w.id}" rows="2" maxlength="2000" bind:value={warrantyForm.terms}></textarea>
                {#if warrantyFieldErrors.terms}<p class="field-error">{warrantyFieldErrors.terms}</p>{/if}
              </div>
              <p class="hint">
                Mengosongkan tanggal berakhir membuat status kembali “Tanggal tidak diketahui” dan
                membatalkan pengingat yang belum terkirim. Mengubah tanggal berakhir menjadwalkan
                ulang pengingat untuk offset 30, 14, dan 7 hari yang belum lewat.
              </p>
              <div class="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
                <button class="btn btn-ghost btn-sm" type="button" onclick={() => (editingWarrantyId = null)}>Batal</button>
                <button class="btn btn-primary btn-sm" type="submit" disabled={busy === `warranty-save:${w.id}`}>
                  {#if busy === `warranty-save:${w.id}`}
                    <Icon name="loader" size={15} class="animate-spin" /> Menyimpan…
                  {:else}
                    Simpan garansi
                  {/if}
                </button>
              </div>
            </form>
          {:else}
            <div class="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
              <div class="min-w-0">
                <div class="flex flex-wrap items-center gap-2">
                  <h3 class="text-lg">{w.provider || 'Garansi tanpa nama penyedia'}</h3>
                  <StatusBadge {info} size="sm" />
                </div>
                <p class="mt-1.5 text-sm text-ink-soft">
                  {#if w.start_date || w.end_date}
                    {w.start_date ? formatDateOnly(w.start_date) : 'Awal tidak diketahui'} –
                    {w.end_date ? formatDateOnly(w.end_date) : 'akhir tidak diketahui'}
                  {:else}
                    Tanggal mulai dan berakhir belum diisi
                  {/if}
                  {#if w.end_date}
                    <span class="text-ink-faint"> · {formatDaysRemaining(w.days_remaining)}</span>
                  {/if}
                </p>
                {#if w.terms}
                  <p class="mt-2 whitespace-pre-line text-sm text-ink-soft">{w.terms}</p>
                {/if}
                <p class="mt-2 text-xs text-ink-faint">{info.description}</p>
              </div>
              <div class="flex shrink-0 flex-wrap gap-2">
                <button class="btn btn-secondary btn-sm" type="button" onclick={() => startEditWarranty(w)}>
                  <Icon name="edit" size={14} /> Ubah
                </button>
                <button
                  class="btn btn-danger-outline btn-sm"
                  type="button"
                  onclick={() => (confirmDeleteWarrantyId = confirmDeleteWarrantyId === w.id ? null : w.id)}
                >
                  <Icon name="trash" size={14} /> Hapus
                </button>
              </div>
            </div>

            {#if confirmDeleteWarrantyId === w.id}
              <div class="alert alert-warn mt-4 text-sm" role="alertdialog" aria-label="Konfirmasi hapus garansi">
                <p>
                  Hapus garansi ini? Pengingat yang masih terjadwal akan dibatalkan. Tautan ke
                  dokumen ikut dilepas; dokumennya tidak dihapus.
                </p>
                <div class="mt-3 flex flex-wrap gap-2">
                  <button
                    class="btn btn-danger btn-sm"
                    type="button"
                    onclick={() => deleteWarranty(w)}
                    disabled={busy === `warranty-delete:${w.id}`}
                  >
                    {#if busy === `warranty-delete:${w.id}`}
                      <Icon name="loader" size={14} class="animate-spin" /> Menghapus…
                    {:else}
                      Ya, hapus garansi
                    {/if}
                  </button>
                  <button class="btn btn-secondary btn-sm" type="button" onclick={() => (confirmDeleteWarrantyId = null)}>
                    Batal
                  </button>
                </div>
              </div>
            {/if}

            <div class="rule-dashed mt-4 pt-3.5">
              <p class="font-sans text-xs font-bold uppercase tracking-[0.12em] text-ink-faint">
                Dokumen garansi
              </p>
              {#if w.document_ids.length === 0}
                <p class="mt-1.5 text-sm text-ink-soft">Belum ada dokumen yang ditautkan ke garansi ini.</p>
              {:else}
                <ul class="mt-2 flex flex-wrap gap-2">
                  {#each w.document_ids as docId (docId)}
                    <li class="inline-flex items-center gap-1.5 rounded-lg border border-line bg-paper px-2.5 py-1 text-sm">
                      <Icon name="file-text" size={14} class="text-ink-faint" />
                      <a class="font-medium hover:text-forest hover:underline" href="/app/documents/{docId}">
                        {titles[docId] ?? `Dokumen ${shortId(docId)}`}
                      </a>
                      <button
                        class="ml-0.5 rounded p-0.5 text-ink-faint hover:bg-rust-soft hover:text-rust"
                        type="button"
                        aria-label="Lepas tautan dokumen {titles[docId] ?? docId} dari garansi"
                        title="Lepas tautan"
                        onclick={() => unlinkDocument(w, docId)}
                        disabled={busy === `warranty-unlink:${w.id}:${docId}`}
                      >
                        <Icon name="x" size={13} strokeWidth={2.2} />
                      </button>
                    </li>
                  {/each}
                </ul>
              {/if}
              {#if linkableDocuments(w).length > 0}
                <div class="mt-3 flex flex-col gap-2 sm:flex-row sm:items-end">
                  <div class="flex-1">
                    <label class="sr-only" for="link-doc-{w.id}">Pilih dokumen barang untuk ditautkan</label>
                    <select class="input" id="link-doc-{w.id}" bind:value={linkPick[w.id]}>
                      <option value="">Pilih dokumen barang ini…</option>
                      {#each linkableDocuments(w) as doc (doc.id)}
                        <option value={doc.id}>{doc.title} ({documentStatusInfo(doc.status).label})</option>
                      {/each}
                    </select>
                  </div>
                  <button
                    class="btn btn-secondary btn-sm"
                    type="button"
                    onclick={() => linkDocument(w)}
                    disabled={!linkPick[w.id] || busy === `warranty-link:${w.id}`}
                  >
                    Tautkan dokumen
                  </button>
                </div>
              {:else if documents.length === 0}
                <p class="mt-2 text-xs text-ink-faint">
                  Unggah dokumen untuk barang ini terlebih dahulu, lalu tautkan ke garansi.
                </p>
              {/if}
            </div>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}

  <!-- Add warranty -->
  <form class="card mt-5 grid gap-5 p-5 sm:p-6" novalidate onsubmit={createWarranty}>
    <div>
      <h3 class="text-xl">Tambah garansi</h3>
      <p class="mt-1 text-sm text-ink-soft">
        Isi minimal tanggal berakhir bila sudah tahu. Pengingat dijadwalkan otomatis untuk 30, 14,
        dan 7 hari sebelum tanggal berakhir yang belum lewat.
      </p>
    </div>
    <div class="grid gap-5 sm:grid-cols-2">
      <div>
        <label class="label" for="new-provider">Penyedia / jenis garansi <span class="font-normal text-ink-faint">(opsional)</span></label>
        <input class="input" id="new-provider" maxlength="160" placeholder="Contoh: Garansi resmi toko" bind:value={newWarranty.provider} />
        {#if newWarrantyErrors.provider}<p class="field-error">{newWarrantyErrors.provider}</p>{/if}
      </div>
      <div></div>
      <div>
        <label class="label" for="new-start">Tanggal mulai <span class="font-normal text-ink-faint">(opsional)</span></label>
        <input class="input" id="new-start" type="date" bind:value={newWarranty.start_date} />
        {#if newWarrantyErrors.start_date}<p class="field-error">{newWarrantyErrors.start_date}</p>{/if}
      </div>
      <div>
        <label class="label" for="new-end">Tanggal berakhir <span class="font-normal text-ink-faint">(opsional)</span></label>
        <input
          class="input"
          id="new-end"
          type="date"
          bind:value={newWarranty.end_date}
          aria-invalid={newWarrantyErrors.end_date ? 'true' : undefined}
        />
        {#if newWarrantyErrors.end_date}<p class="field-error">{newWarrantyErrors.end_date}</p>{/if}
      </div>
    </div>
    <div>
      <label class="label" for="new-terms">Catatan / ketentuan <span class="font-normal text-ink-faint">(opsional)</span></label>
      <textarea class="input" id="new-terms" rows="2" maxlength="2000" placeholder="Syarat klaim, nomor polis, atau kontak layanan." bind:value={newWarranty.terms}></textarea>
      {#if newWarrantyErrors.terms}<p class="field-error">{newWarrantyErrors.terms}</p>{/if}
    </div>
    {#if newWarrantyErrors.item_id || newWarrantyErrors.body}
      <p class="field-error">{newWarrantyErrors.item_id ?? newWarrantyErrors.body}</p>
    {/if}
    <div class="flex justify-end">
      <button class="btn btn-primary" type="submit" disabled={busy === 'warranty-create'}>
        {#if busy === 'warranty-create'}
          <Icon name="loader" size={17} class="animate-spin" /> Menyimpan…
        {:else}
          <Icon name="plus" size={16} /> Tambah garansi
        {/if}
      </button>
    </div>
  </form>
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
              <a href="/app/documents/{doc.id}" class="font-semibold hover:text-forest hover:underline">{doc.title}</a>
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
