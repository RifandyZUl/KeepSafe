<script lang="ts">
  import { invalidateAll, goto } from '$app/navigation';
  import Icon from '#lib/components/Icon.svelte';
  import StatusBadge from '#lib/components/StatusBadge.svelte';
  import { api, failureMessage, type Outcome } from '#lib/api';
  import { formatBytes, formatDateTime } from '#lib/format';
  import {
    categoryLabel,
    documentStatusInfo,
    scanResultLabel
  } from '#lib/labels';
  import type { DocumentStatusView } from '#lib/types';
  import type { PageData } from './$types';
  import EditDocumentForm from './EditDocumentForm.svelte';
  import ReuploadForm from './ReuploadForm.svelte';
  import StatusNotice from './StatusNotice.svelte';
  import WarrantyLinks from './WarrantyLinks.svelte';

  let { data }: { data: PageData } = $props();

  const doc = $derived(data.doc);
  const statusInfo = $derived(documentStatusInfo(doc.status));

  let notice = $state('');
  let errorText = $state('');
  let editing = $state(false);
  let confirmDelete = $state(false);
  let deleting = $state(false);

  const canReupload = $derived(doc.status === 'pending_upload' || doc.status === 'failed');

  function report(outcome: Outcome = {}) {
    notice = outcome.notice ?? '';
    errorText = outcome.error ?? '';
  }

  function startEdit() {
    report();
    editing = true;
  }

  // Pantau pemindaian sampai selesai.
  $effect(() => {
    if (doc.status !== 'scanning') return;
    let cancelled = false;
    const timer = setInterval(async () => {
      const result = await api<DocumentStatusView>('GET', `/documents/${doc.id}/status`);
      if (cancelled) return;
      if (result.ok && result.data.status !== 'scanning') {
        await invalidateAll();
      }
    }, 2000);
    return () => {
      cancelled = true;
      clearInterval(timer);
    };
  });

  async function deleteDocument() {
    report();
    deleting = true;
    const result = await api('DELETE', `/documents/${doc.id}`, { redirectOn401: true });
    deleting = false;
    if (result.ok) {
      await goto('/app/documents');
    } else {
      confirmDelete = false;
      report({ error: failureMessage(result) });
    }
  }
</script>

<svelte:head>
  <title>{doc.title} — KeepSafe</title>
</svelte:head>

<a href="/app/documents" class="link inline-flex items-center gap-1.5 text-sm font-semibold">
  <Icon name="arrow-left" size={15} /> Semua dokumen
</a>

<header class="mt-4 flex flex-col gap-4 sm:flex-row sm:items-start sm:justify-between">
  <div class="min-w-0">
    <div class="flex flex-wrap items-center gap-2">
      <StatusBadge info={statusInfo} />
      <span class="text-xs font-semibold uppercase tracking-wide text-ink-faint">
        {categoryLabel(doc.category)}
      </span>
    </div>
    <h1 class="mt-2 break-words text-3xl sm:text-4xl">{doc.title}</h1>
    <p class="mt-2 text-sm text-ink-faint">
      Ditambahkan {formatDateTime(doc.created_at, data.user.timezone)} · Diperbarui
      {formatDateTime(doc.updated_at, data.user.timezone)}
    </p>
  </div>
  <div class="flex shrink-0 flex-wrap gap-2">
    {#if doc.status === 'available'}
      <a
        class="btn btn-primary btn-sm"
        href="/api/v1/documents/{doc.id}/content"
        download
        rel="noopener"
      >
        <Icon name="download" size={15} /> Unduh berkas
      </a>
    {/if}
    {#if !editing}
      <button class="btn btn-secondary btn-sm" type="button" onclick={startEdit}>
        <Icon name="edit" size={15} /> Ubah
      </button>
    {/if}
    <button
      class="btn btn-danger-outline btn-sm"
      type="button"
      onclick={() => (confirmDelete = true)}
      disabled={doc.status === 'deleted'}
    >
      <Icon name="trash" size={15} /> Hapus
    </button>
  </div>
</header>

{#if notice}
  <div class="alert alert-success mt-5" role="status">{notice}</div>
{/if}
{#if errorText}
  <div class="alert alert-error mt-5" role="alert">{errorText}</div>
{/if}

<!-- Status explanation -->
<section class="mt-6" aria-labelledby="status-berkas">
  <h2 id="status-berkas" class="sr-only">Status berkas</h2>

  <StatusNotice {doc} />
</section>

<!-- Re-upload (only pending_upload / failed) -->
{#if canReupload}
  <ReuploadForm {doc} {report} />
{/if}

<!-- Delete confirmation -->
{#if confirmDelete}
  <div class="alert alert-warn mt-5" role="alertdialog" aria-labelledby="hapus-dokumen-judul">
    <h2 id="hapus-dokumen-judul" class="font-sans text-base font-bold">Hapus dokumen ini?</h2>
    <p class="mt-1.5 text-sm">
      Dokumen langsung tidak dapat diakses setelah dihapus, tautan ke garansi dilepas, dan worker
      akan membersihkan berkas fisiknya. Tindakan ini tidak dapat dibatalkan.
    </p>
    <div class="mt-3 flex flex-wrap gap-2">
      <button class="btn btn-danger btn-sm" type="button" onclick={deleteDocument} disabled={deleting}>
        {#if deleting}
          <Icon name="loader" size={15} class="animate-spin" /> Menghapus…
        {:else}
          Ya, hapus dokumen
        {/if}
      </button>
      <button class="btn btn-secondary btn-sm" type="button" onclick={() => (confirmDelete = false)}>
        Batal
      </button>
    </div>
  </div>
{/if}

<!-- Edit metadata -->
{#if editing}
  <EditDocumentForm {doc} items={data.items} {report} onclose={() => (editing = false)} />
{:else}
  <section class="card mt-6 p-5 sm:p-6" aria-labelledby="info-dokumen">
    <h2 id="info-dokumen" class="text-xl">Informasi dokumen</h2>
    <dl class="mt-4 grid gap-x-8 gap-y-3.5 text-sm sm:grid-cols-2">
      <div>
        <dt class="text-xs font-semibold uppercase tracking-wide text-ink-faint">Kategori</dt>
        <dd class="mt-1 font-medium">{categoryLabel(doc.category)}</dd>
      </div>
      <div>
        <dt class="text-xs font-semibold uppercase tracking-wide text-ink-faint">Terkait barang</dt>
        <dd class="mt-1 font-medium">
          {#if doc.item_id && doc.item_name}
            <a class="link" href="/app/items/{doc.item_id}">{doc.item_name}</a>
          {:else}
            Tidak terkait barang tertentu
          {/if}
        </dd>
      </div>
      <div>
        <dt class="text-xs font-semibold uppercase tracking-wide text-ink-faint">Nama berkas asli</dt>
        <dd class="mt-1 break-all font-medium">{doc.original_filename || 'Belum ada berkas'}</dd>
      </div>
      <div>
        <dt class="text-xs font-semibold uppercase tracking-wide text-ink-faint">Ukuran</dt>
        <dd class="mt-1 font-medium font-numeric">
          {doc.size_bytes !== null ? formatBytes(doc.size_bytes) : 'Belum diketahui'}
        </dd>
      </div>
      <div>
        <dt class="text-xs font-semibold uppercase tracking-wide text-ink-faint">Tipe isi terverifikasi</dt>
        <dd class="mt-1 font-medium">{doc.content_type || 'Belum terverifikasi'}</dd>
      </div>
      <div>
        <dt class="text-xs font-semibold uppercase tracking-wide text-ink-faint">Hasil pemeriksaan</dt>
        <dd class="mt-1 font-medium">{scanResultLabel(doc.scan_result)}</dd>
      </div>
      <div>
        <dt class="text-xs font-semibold uppercase tracking-wide text-ink-faint">Waktu pemeriksaan</dt>
        <dd class="mt-1 font-medium">
          {doc.scan_at ? formatDateTime(doc.scan_at, data.user.timezone) : 'Belum diperiksa'}
        </dd>
      </div>
      {#if doc.sha256_hex}
        <div class="sm:col-span-2">
          <dt class="text-xs font-semibold uppercase tracking-wide text-ink-faint">Sidik SHA-256</dt>
          <dd class="mt-1 break-all font-mono text-xs text-ink-soft">{doc.sha256_hex}</dd>
        </div>
      {/if}
      {#if doc.notes}
        <div class="sm:col-span-2">
          <dt class="text-xs font-semibold uppercase tracking-wide text-ink-faint">Catatan</dt>
          <dd class="mt-1 whitespace-pre-line text-ink-soft">{doc.notes}</dd>
        </div>
      {/if}
    </dl>
  </section>
{/if}

<WarrantyLinks {doc} warranties={data.warranties} {report} />
