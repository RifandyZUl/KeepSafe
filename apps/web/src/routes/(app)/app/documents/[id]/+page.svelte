<script lang="ts">
  import { invalidateAll, goto } from '$app/navigation';
  import Icon from '#lib/components/Icon.svelte';
  import StatusBadge from '#lib/components/StatusBadge.svelte';
  import { api, failureMessage } from '#lib/api';
  import { formatBytes, formatDateOnly, formatDateTime } from '#lib/format';
  import {
    CATEGORY_LABELS,
    WARRANTY_STATUS,
    categoryLabel,
    documentStatusInfo,
    scanResultLabel
  } from '#lib/labels';
  import type { ApiErrorBody, DocumentStatusView } from '#lib/types';
  import type { PageData } from './$types';

  let { data }: { data: PageData } = $props();

  const doc = $derived(data.doc);
  const statusInfo = $derived(documentStatusInfo(doc.status));

  let notice = $state('');
  let errorText = $state('');
  let busy = $state<string | null>(null);

  // ------------------------------------------------------- scan status poll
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

  // -------------------------------------------------------------- re-upload
  const MAX_UPLOAD_BYTES = 15 * 1024 * 1024;
  const canReupload = $derived(doc.status === 'pending_upload' || doc.status === 'failed');

  let reuploadInput = $state<HTMLInputElement | null>(null);
  let reuploadFile = $state<File | null>(null);
  let reuploadError = $state('');
  let uploading = $state(false);
  let progress = $state(0);

  function onReuploadPick(event: Event) {
    reuploadError = '';
    const input = event.currentTarget as HTMLInputElement;
    const picked = input.files && input.files[0] ? input.files[0] : null;
    if (!picked) {
      reuploadFile = null;
      return;
    }
    const lower = picked.name.toLowerCase();
    if (!['.pdf', '.jpg', '.jpeg', '.png'].some((ext) => lower.endsWith(ext))) {
      reuploadFile = null;
      reuploadError = 'Hanya berkas PDF, JPG, atau PNG yang dapat diunggah.';
      return;
    }
    if (picked.size === 0) {
      reuploadFile = null;
      reuploadError = 'Berkas kosong tidak dapat diunggah.';
      return;
    }
    if (picked.size > MAX_UPLOAD_BYTES) {
      reuploadFile = null;
      reuploadError = `Ukuran berkas ${formatBytes(picked.size)} melebihi batas 15 MiB.`;
      return;
    }
    reuploadFile = picked;
  }

  async function reupload(event: SubmitEvent) {
    event.preventDefault();
    if (uploading) return;
    reuploadError = '';
    errorText = '';
    notice = '';
    if (!reuploadFile) {
      reuploadError = 'Pilih berkas PDF, JPG, atau PNG terlebih dahulu.';
      return;
    }
    const payload = reuploadFile;
    uploading = true;
    progress = 0;
    try {
      const response = await new Promise<{ status: number; body: { error?: ApiErrorBody } | null }>(
        (resolve, reject) => {
          const xhr = new XMLHttpRequest();
          xhr.open('PUT', `/api/v1/documents/${doc.id}/content`);
          xhr.withCredentials = true;
          xhr.setRequestHeader('X-File-Name', encodeURIComponent(payload.name));
          xhr.setRequestHeader('Content-Type', payload.type || 'application/octet-stream');
          xhr.upload.onprogress = (e) => {
            if (e.lengthComputable && e.total > 0) {
              progress = Math.min(99, Math.round((e.loaded / e.total) * 100));
            }
          };
          xhr.onload = () => {
            let body: { error?: ApiErrorBody } | null = null;
            try {
              body = JSON.parse(xhr.responseText);
            } catch {
              body = null;
            }
            resolve({ status: xhr.status, body });
          };
          xhr.onerror = () => reject(new Error('network'));
          xhr.onabort = () => reject(new Error('abort'));
          xhr.send(payload);
        }
      );
      if (response.status === 202) {
        progress = 100;
        notice = 'Berkas diterima dan sedang dipindai. Halaman ini akan diperbarui otomatis.';
        reuploadFile = null;
        if (reuploadInput) reuploadInput.value = '';
        await invalidateAll();
      } else if (response.status === 401) {
        await goto(`/login?next=${encodeURIComponent(`/app/documents/${doc.id}`)}`);
      } else {
        const envelope = response.body?.error;
        reuploadError =
          envelope?.message ??
          (response.status === 409
            ? 'Dokumen ini tidak dapat diunggah ulang pada status saat ini.'
            : 'Berkas gagal diunggah. Coba lagi.');
        await invalidateAll();
      }
    } catch {
      reuploadError = 'Koneksi terputus saat mengunggah. Periksa status dokumen sebelum mencoba lagi.';
    } finally {
      uploading = false;
    }
  }

  // ------------------------------------------------------------ edit metadata
  const BASE_CATEGORIES = Object.keys(CATEGORY_LABELS);

  let editing = $state(false);
  let editForm = $state({ title: '', category: 'receipt', notes: '', item_id: '' });
  let editErrors = $state<Record<string, string>>({});

  function startEdit() {
    editForm = {
      title: doc.title,
      category: BASE_CATEGORIES.includes(doc.category) ? doc.category : 'receipt',
      notes: doc.notes ?? '',
      item_id: doc.item_id ?? ''
    };
    editErrors = {};
    errorText = '';
    notice = '';
    editing = true;
  }

  function categoryOptions(): string[] {
    return BASE_CATEGORIES.includes(editForm.category)
      ? BASE_CATEGORIES
      : [...BASE_CATEGORIES, editForm.category];
  }

  async function saveMetadata(event: SubmitEvent) {
    event.preventDefault();
    errorText = '';
    editErrors = {};
    busy = 'edit';
    const result = await api('PATCH', `/documents/${doc.id}`, {
      body: {
        title: editForm.title.trim(),
        category: editForm.category,
        notes: editForm.notes.trim() ? editForm.notes.trim() : null,
        item_id: editForm.item_id ? editForm.item_id : null
      },
      redirectOn401: true
    });
    busy = null;
    if (result.ok) {
      editing = false;
      notice = 'Informasi dokumen diperbarui.';
      await invalidateAll();
    } else {
      const fields: Record<string, string> = {};
      for (const f of result.fields) fields[f.field] = f.message;
      editErrors = fields;
      errorText = failureMessage(result);
    }
  }

  // ----------------------------------------------------- warranty link/unlink
  const linked = $derived(doc.linked_warranties);
  const linkedIds = $derived(new Set(linked.map((w) => w.id)));
  const linkable = $derived(data.warranties.filter((w) => !linkedIds.has(w.id)));
  const warrantyItemId = $derived(
    Object.fromEntries(data.warranties.map((w) => [w.id, w.item_id])) as Record<string, string>
  );

  let linkPick = $state('');
  let unlinkPick = $state('');

  async function linkWarranty(event: SubmitEvent) {
    event.preventDefault();
    if (!linkPick) return;
    errorText = '';
    notice = '';
    busy = 'link';
    const result = await api('POST', `/warranties/${linkPick}/documents`, {
      body: { document_id: doc.id },
      redirectOn401: true
    });
    busy = null;
    if (result.ok) {
      linkPick = '';
      notice = 'Dokumen ditautkan ke garansi.';
      await invalidateAll();
    } else {
      errorText = failureMessage(result);
    }
  }

  async function unlinkWarranty(warrantyId: string, label: string) {
    errorText = '';
    notice = '';
    busy = `unlink:${warrantyId}`;
    const result = await api('DELETE', `/warranties/${warrantyId}/documents`, {
      body: { document_id: doc.id },
      redirectOn401: true
    });
    busy = null;
    if (result.ok) {
      unlinkPick = '';
      notice = `Tautan ke garansi ${label} dilepas. Dokumen dan garansinya tetap tersimpan.`;
      await invalidateAll();
    } else {
      errorText = failureMessage(result);
    }
  }

  function warrantyTitle(w: { provider: string | null; end_date: string | null }): string {
    const provider = w.provider || 'Garansi tanpa nama';
    return w.end_date ? `${provider} (berakhir ${formatDateOnly(w.end_date)})` : provider;
  }

  // ------------------------------------------------------------------ delete
  let confirmDelete = $state(false);

  async function deleteDocument() {
    errorText = '';
    busy = 'delete';
    const result = await api('DELETE', `/documents/${doc.id}`, { redirectOn401: true });
    busy = null;
    if (result.ok) {
      await goto('/app/documents');
    } else {
      confirmDelete = false;
      errorText = failureMessage(result);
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

  {#if doc.status === 'scanning'}
    <div class="alert alert-info flex items-start gap-3" aria-live="polite">
      <Icon name="scan" size={20} class="mt-0.5 shrink-0 animate-pulse" />
      <div>
        <p class="font-semibold">Berkas sedang dipindai</p>
        <p class="mt-1 text-sm">
          Berkas berada di area karantina dan belum dapat diunduh. Halaman ini akan diperbarui
          otomatis setelah pemeriksaan selesai. Anda juga boleh menutup halaman ini.
        </p>
      </div>
    </div>
  {:else if doc.status === 'available'}
    <div class="alert alert-success flex items-start gap-3">
      <Icon name="check-circle" size={20} class="mt-0.5 shrink-0" />
      <div>
        <p class="font-semibold">Berkas tersedia</p>
        <p class="mt-1 text-sm">
          Berkas lolos pemeriksaan keamanan. Unduhan dikirim sebagai lampiran agar tidak dibuka
          langsung di peramban.
        </p>
      </div>
    </div>
  {:else if doc.status === 'rejected'}
    <div class="alert alert-error flex items-start gap-3">
      <Icon name="shield-x" size={20} class="mt-0.5 shrink-0" />
      <div>
        <p class="font-semibold">Berkas ditolak</p>
        <p class="mt-1 text-sm">
          {scanResultLabel(doc.scan_result)}. Berkas ini tidak dapat diunduh dan tidak akan
          tersedia kembali. Anda dapat menghapusnya lalu mengunggah berkas lain sebagai dokumen
          baru.
        </p>
      </div>
    </div>
  {:else if doc.status === 'failed'}
    <div class="alert alert-error flex items-start gap-3">
      <Icon name="alert-triangle" size={20} class="mt-0.5 shrink-0" />
      <div>
        <p class="font-semibold">Pemindaian tidak selesai</p>
        <p class="mt-1 text-sm">
          {scanResultLabel(doc.scan_result)}. Karena keamanan berkas tidak dapat dipastikan, berkas
          tidak dapat diunduh. Anda dapat mencoba mengunggah ulang berkasnya di bawah ini.
        </p>
      </div>
    </div>
  {:else if doc.status === 'pending_upload'}
    <div class="alert alert-warn flex items-start gap-3">
      <Icon name="upload" size={20} class="mt-0.5 shrink-0" />
      <div>
        <p class="font-semibold">Berkas belum diunggah</p>
        <p class="mt-1 text-sm">
          Metadata dokumen sudah tersimpan, tetapi isi berkasnya belum diterima server. Unggah
          berkas di bawah ini untuk melanjutkan.
        </p>
      </div>
    </div>
  {:else}
    <div class="alert alert-info flex items-start gap-3">
      <Icon name="info" size={20} class="mt-0.5 shrink-0" />
      <div>
        <p class="font-semibold">Status: {statusInfo.label}</p>
        <p class="mt-1 text-sm">{statusInfo.description}</p>
      </div>
    </div>
  {/if}
</section>

<!-- Re-upload (only pending_upload / failed) -->
{#if canReupload}
  <section class="card mt-5 p-5 sm:p-6" aria-labelledby="unggah-ulang-judul">
    <h2 id="unggah-ulang-judul" class="text-xl">Unggah berkas</h2>
    <p class="mt-1 text-sm text-ink-soft">
      Berkas PDF, JPG, atau PNG maksimal 15 MiB. Nama berkas asli akan tercatat.
    </p>
    {#if reuploadError}
      <p class="alert alert-error mt-4 text-sm" role="alert">{reuploadError}</p>
    {/if}
    <form class="mt-4 grid gap-4" novalidate onsubmit={reupload}>
      <div>
        <label class="label" for="reupload-file">Pilih berkas</label>
        <input
          class="input file:mr-3 file:rounded-md file:border-0 file:bg-forest-soft file:px-3 file:py-1.5 file:text-sm file:font-semibold file:text-forest hover:file:cursor-pointer"
          id="reupload-file"
          type="file"
          accept=".pdf,.jpg,.jpeg,.png,application/pdf,image/jpeg,image/png"
          bind:this={reuploadInput}
          onchange={onReuploadPick}
          disabled={uploading}
          aria-invalid={reuploadError ? 'true' : undefined}
        />
      </div>
      {#if uploading}
        <div aria-live="polite">
          <div class="flex items-center justify-between text-sm">
            <span class="font-semibold">Mengunggah…</span>
            <span class="font-numeric font-semibold">{progress}%</span>
          </div>
          <div
            class="mt-2 h-2.5 w-full overflow-hidden rounded-full bg-paper-deep"
            role="progressbar"
            aria-label="Progres unggahan berkas"
            aria-valuemin="0"
            aria-valuemax="100"
            aria-valuenow={progress}
          >
            <div class="h-full rounded-full bg-forest transition-[width]" style:width="{progress}%"></div>
          </div>
        </div>
      {/if}
      <div class="flex justify-end">
        <button class="btn btn-primary" type="submit" disabled={uploading || !reuploadFile}>
          {#if uploading}
            <Icon name="loader" size={17} class="animate-spin" /> Mengunggah…
          {:else}
            <Icon name="upload" size={17} /> Unggah &amp; pindai
          {/if}
        </button>
      </div>
    </form>
  </section>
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
      <button class="btn btn-danger btn-sm" type="button" onclick={deleteDocument} disabled={busy === 'delete'}>
        {#if busy === 'delete'}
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
  <form class="card mt-6 grid gap-5 p-5 sm:p-7" novalidate onsubmit={saveMetadata}>
    <h2 class="text-xl">Ubah informasi dokumen</h2>
    <div>
      <label class="label" for="edit-title">Judul dokumen <span class="text-rust" aria-hidden="true">*</span></label>
      <input
        class="input"
        id="edit-title"
        required
        maxlength="200"
        bind:value={editForm.title}
        aria-invalid={editErrors.title ? 'true' : undefined}
      />
      {#if editErrors.title}<p class="field-error">{editErrors.title}</p>{/if}
    </div>
    <div class="grid gap-5 sm:grid-cols-2">
      <div>
        <label class="label" for="edit-category">Kategori</label>
        <select class="input" id="edit-category" bind:value={editForm.category}>
          {#each categoryOptions() as value}
            <option {value}>{CATEGORY_LABELS[value as keyof typeof CATEGORY_LABELS] ?? value}</option>
          {/each}
        </select>
        {#if editErrors.category}<p class="field-error">{editErrors.category}</p>{/if}
      </div>
      <div>
        <label class="label" for="edit-item">Terkait barang</label>
        <select class="input" id="edit-item" bind:value={editForm.item_id}>
          <option value="">Tidak terkait barang tertentu</option>
          {#each data.items as item (item.id)}
            <option value={item.id}>{item.name}</option>
          {/each}
        </select>
        {#if editErrors.item_id}<p class="field-error">{editErrors.item_id}</p>{/if}
      </div>
    </div>
    <div>
      <label class="label" for="edit-notes">Catatan</label>
      <textarea
        class="input"
        id="edit-notes"
        rows="3"
        maxlength="2000"
        bind:value={editForm.notes}
        aria-invalid={editErrors.notes ? 'true' : undefined}
      ></textarea>
      {#if editErrors.notes}<p class="field-error">{editErrors.notes}</p>{/if}
    </div>
    <div class="flex flex-col-reverse gap-2.5 border-t border-line pt-5 sm:flex-row sm:justify-end">
      <button class="btn btn-ghost" type="button" onclick={() => (editing = false)}>Batal</button>
      <button class="btn btn-primary" type="submit" disabled={busy === 'edit'}>
        {#if busy === 'edit'}
          <Icon name="loader" size={17} class="animate-spin" /> Menyimpan…
        {:else}
          Simpan perubahan
        {/if}
      </button>
    </div>
  </form>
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

<!-- Warranty links -->
<section class="card mt-6 p-5 sm:p-6" aria-labelledby="tautan-garansi">
  <h2 id="tautan-garansi" class="text-xl">Garansi terkait</h2>
  <p class="mt-1 text-sm text-ink-soft">
    Hubungkan dokumen ini ke garansi barang agar mudah ditemukan saat klaim.
  </p>

  {#if linked.length === 0}
    <p class="mt-4 rounded-lg border border-dashed border-line-strong p-4 text-sm text-ink-soft">
      Dokumen ini belum ditautkan ke garansi mana pun.
    </p>
  {:else}
    <ul class="mt-4 grid gap-2.5">
      {#each linked as w (w.id)}
        {@const winfo = WARRANTY_STATUS[w.status]}
        <li class="flex flex-col gap-2.5 rounded-lg border border-line bg-paper p-3.5 sm:flex-row sm:items-center sm:justify-between">
          <div class="min-w-0">
            {#if warrantyItemId[w.id]}
              <a class="font-semibold hover:text-forest hover:underline" href="/app/items/{warrantyItemId[w.id]}">
                {warrantyTitle(w)}
              </a>
            {:else}
              <span class="font-semibold">{warrantyTitle(w)}</span>
            {/if}
            <div class="mt-1.5"><StatusBadge info={winfo} size="sm" /></div>
          </div>
          <button
            class="btn btn-danger-outline btn-sm shrink-0 self-start sm:self-center"
            type="button"
            onclick={() => unlinkWarranty(w.id, warrantyTitle(w))}
            disabled={busy === `unlink:${w.id}`}
          >
            {#if busy === `unlink:${w.id}`}
              <Icon name="loader" size={14} class="animate-spin" /> Melepas…
            {:else}
              Lepas tautan
            {/if}
          </button>
        </li>
      {/each}
    </ul>
  {/if}

  {#if linkable.length > 0}
    <form class="mt-5 grid gap-2.5 sm:grid-cols-[1fr_auto] sm:items-end" onsubmit={linkWarranty}>
      <div>
        <label class="label" for="link-warranty">Tautkan ke garansi</label>
        <select class="input" id="link-warranty" bind:value={linkPick}>
          <option value="">Pilih garansi…</option>
          {#each linkable as w (w.id)}
            <option value={w.id}>{w.item_name} — {warrantyTitle(w)}</option>
          {/each}
        </select>
      </div>
      <button class="btn btn-secondary" type="submit" disabled={!linkPick || busy === 'link'}>
        {#if busy === 'link'}
          <Icon name="loader" size={16} class="animate-spin" /> Menautkan…
        {:else}
          Tautkan
        {/if}
      </button>
    </form>
  {:else if linked.length === 0 && data.warranties.length === 0}
    <p class="mt-4 text-sm text-ink-faint">
      Anda belum memiliki garansi. Tambahkan garansi di halaman
      <a class="link" href="/app/items">barang</a> terlebih dahulu.
    </p>
  {:else if linkable.length === 0 && data.warranties.length > 0}
    <p class="mt-4 text-sm text-ink-faint">
      Semua garansi Anda sudah ditautkan ke dokumen ini.
    </p>
  {/if}
</section>
