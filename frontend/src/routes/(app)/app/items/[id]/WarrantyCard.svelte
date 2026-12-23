<script lang="ts">
  import { invalidateAll } from '$app/navigation';
  import Icon from '#lib/components/Icon.svelte';
  import StatusBadge from '#lib/components/StatusBadge.svelte';
  import { api, failureMessage, fieldErrors, type Outcome } from '#lib/api';
  import { formatDateOnly, formatDaysRemaining, shortId } from '#lib/format';
  import { WARRANTY_STATUS, documentStatusInfo } from '#lib/labels';
  import type { DocumentView, WarrantyView } from '#lib/types';
  import WarrantyFields from './WarrantyFields.svelte';
  import { rangeErrors, warrantyBody, warrantyFormValues } from './warranty-form';

  interface Props {
    warranty: WarrantyView;
    /** Dokumen milik barang ini, calon tautan. */
    documents: DocumentView[];
    titles: Record<string, string>;
    report: (outcome?: Outcome) => void;
  }

  let { warranty, documents, titles, report }: Props = $props();

  const info = $derived(WARRANTY_STATUS[warranty.status]);
  const linkable = $derived(documents.filter((doc) => !warranty.document_ids.includes(doc.id)));

  let editing = $state(false);
  let confirmDelete = $state(false);
  let busy = $state<string | null>(null);
  let form = $state(warrantyFormValues());
  let errors = $state<Record<string, string>>({});
  let linkPick = $state('');

  function startEdit() {
    report();
    errors = {};
    confirmDelete = false;
    form = warrantyFormValues(warranty);
    editing = true;
  }

  async function save(event: SubmitEvent) {
    event.preventDefault();
    report();
    const invalid = rangeErrors(form);
    errors = invalid ?? {};
    if (invalid) return;
    busy = 'save';
    const result = await api<WarrantyView>('PATCH', `/warranties/${warranty.id}`, {
      body: warrantyBody(form),
      redirectOn401: true
    });
    busy = null;
    if (result.ok) {
      editing = false;
      report({
        notice: 'Garansi diperbarui. Pengingat dijadwalkan ulang bila tanggal berakhir berubah.'
      });
      await invalidateAll();
    } else {
      errors = fieldErrors(result);
      report({ error: failureMessage(result) });
    }
  }

  async function remove() {
    report();
    busy = 'delete';
    const result = await api('DELETE', `/warranties/${warranty.id}`, { redirectOn401: true });
    busy = null;
    confirmDelete = false;
    if (result.ok) {
      report({ notice: 'Garansi dihapus dan pengingat terjadwalnya dibatalkan.' });
      await invalidateAll();
    } else {
      report({ error: failureMessage(result) });
    }
  }

  async function linkDocument() {
    if (!linkPick) return;
    report();
    busy = 'link';
    const result = await api('POST', `/warranties/${warranty.id}/documents`, {
      body: { document_id: linkPick },
      redirectOn401: true
    });
    busy = null;
    if (result.ok) {
      linkPick = '';
      report({ notice: 'Dokumen ditautkan ke garansi.' });
      await invalidateAll();
    } else {
      report({ error: failureMessage(result) });
    }
  }

  async function unlinkDocument(documentId: string) {
    report();
    busy = `unlink:${documentId}`;
    const result = await api('DELETE', `/warranties/${warranty.id}/documents`, {
      body: { document_id: documentId },
      redirectOn401: true
    });
    busy = null;
    if (result.ok) {
      report({ notice: 'Tautan dokumen ke garansi dilepas. Dokumen tetap tersimpan.' });
      await invalidateAll();
    } else {
      report({ error: failureMessage(result) });
    }
  }
</script>

<li class="card p-5">
  {#if editing}
    <form class="grid gap-4" novalidate onsubmit={save}>
      <div class="flex flex-wrap items-center gap-2">
        <h3 class="text-lg">Ubah garansi</h3>
        <StatusBadge {info} size="sm" />
      </div>
      <WarrantyFields idPrefix="w-{warranty.id}" bind:form {errors} />
      <p class="hint">
        Mengosongkan tanggal berakhir membuat status kembali “Tanggal tidak diketahui” dan
        membatalkan pengingat yang belum terkirim. Mengubah tanggal berakhir menjadwalkan
        ulang pengingat untuk offset 30, 14, dan 7 hari yang belum lewat.
      </p>
      <div class="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
        <button class="btn btn-ghost btn-sm" type="button" onclick={() => (editing = false)}>Batal</button>
        <button class="btn btn-primary btn-sm" type="submit" disabled={busy === 'save'}>
          {#if busy === 'save'}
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
          <h3 class="text-lg">{warranty.provider || 'Garansi tanpa nama penyedia'}</h3>
          <StatusBadge {info} size="sm" />
        </div>
        <p class="mt-1.5 text-sm text-ink-soft">
          {#if warranty.start_date || warranty.end_date}
            {warranty.start_date ? formatDateOnly(warranty.start_date) : 'Awal tidak diketahui'} –
            {warranty.end_date ? formatDateOnly(warranty.end_date) : 'akhir tidak diketahui'}
          {:else}
            Tanggal mulai dan berakhir belum diisi
          {/if}
          {#if warranty.end_date}
            <span class="text-ink-faint"> · {formatDaysRemaining(warranty.days_remaining)}</span>
          {/if}
        </p>
        {#if warranty.terms}
          <p class="mt-2 whitespace-pre-line text-sm text-ink-soft">{warranty.terms}</p>
        {/if}
        <p class="mt-2 text-xs text-ink-faint">{info.description}</p>
      </div>
      <div class="flex shrink-0 flex-wrap gap-2">
        <button class="btn btn-secondary btn-sm" type="button" onclick={startEdit}>
          <Icon name="edit" size={14} /> Ubah
        </button>
        <button
          class="btn btn-danger-outline btn-sm"
          type="button"
          onclick={() => (confirmDelete = !confirmDelete)}
        >
          <Icon name="trash" size={14} /> Hapus
        </button>
      </div>
    </div>

    {#if confirmDelete}
      <div class="alert alert-warn mt-4 text-sm" role="alertdialog" aria-label="Konfirmasi hapus garansi">
        <p>
          Hapus garansi ini? Pengingat yang masih terjadwal akan dibatalkan. Tautan ke
          dokumen ikut dilepas; dokumennya tidak dihapus.
        </p>
        <div class="mt-3 flex flex-wrap gap-2">
          <button
            class="btn btn-danger btn-sm"
            type="button"
            onclick={remove}
            disabled={busy === 'delete'}
          >
            {#if busy === 'delete'}
              <Icon name="loader" size={14} class="animate-spin" /> Menghapus…
            {:else}
              Ya, hapus garansi
            {/if}
          </button>
          <button class="btn btn-secondary btn-sm" type="button" onclick={() => (confirmDelete = false)}>
            Batal
          </button>
        </div>
      </div>
    {/if}

    <div class="rule-dashed mt-4 pt-3.5">
      <p class="font-sans text-xs font-bold uppercase tracking-[0.12em] text-ink-faint">
        Dokumen garansi
      </p>
      {#if warranty.document_ids.length === 0}
        <p class="mt-1.5 text-sm text-ink-soft">Belum ada dokumen yang ditautkan ke garansi ini.</p>
      {:else}
        <ul class="mt-2 flex flex-wrap gap-2">
          {#each warranty.document_ids as docId (docId)}
            <li class="inline-flex items-center gap-1.5 rounded-lg border border-line bg-canvas px-2.5 py-1 text-sm">
              <Icon name="file-text" size={14} class="text-ink-faint" />
              <a class="font-medium hover:text-brand hover:underline" href="/app/documents/{docId}">
                {titles[docId] ?? `Dokumen ${shortId(docId)}`}
              </a>
              <button
                class="ml-0.5 rounded p-0.5 text-ink-faint hover:bg-rust-soft hover:text-rust"
                type="button"
                aria-label="Lepas tautan dokumen {titles[docId] ?? docId} dari garansi"
                title="Lepas tautan"
                onclick={() => unlinkDocument(docId)}
                disabled={busy === `unlink:${docId}`}
              >
                <Icon name="x" size={13} strokeWidth={2.2} />
              </button>
            </li>
          {/each}
        </ul>
      {/if}
      {#if linkable.length > 0}
        <div class="mt-3 flex flex-col gap-2 sm:flex-row sm:items-end">
          <div class="flex-1">
            <label class="sr-only" for="link-doc-{warranty.id}">Pilih dokumen barang untuk ditautkan</label>
            <select class="input" id="link-doc-{warranty.id}" bind:value={linkPick}>
              <option value="">Pilih dokumen barang ini…</option>
              {#each linkable as doc (doc.id)}
                <option value={doc.id}>{doc.title} ({documentStatusInfo(doc.status).label})</option>
              {/each}
            </select>
          </div>
          <button
            class="btn btn-secondary btn-sm"
            type="button"
            onclick={linkDocument}
            disabled={!linkPick || busy === 'link'}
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
