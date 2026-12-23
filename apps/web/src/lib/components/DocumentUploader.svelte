<script lang="ts">
  import { untrack } from 'svelte';
  import { invalidateAll } from '$app/navigation';
  import Icon from '#lib/components/Icon.svelte';
  import { api, failureMessage, type ApiFailure } from '#lib/api';
  import { formatBytes } from '#lib/format';
  import { CATEGORY_LABELS, documentStatusInfo, scanResultLabel } from '#lib/labels';
  import type { ApiErrorBody, DocumentStatusView, DocumentView, ItemView } from '#lib/types';

  interface Props {
    items: ItemView[];
    preselectItem?: string;
  }

  let { items, preselectItem = '' }: Props = $props();

  /** Mirrors the PRD ceiling of 15 MiB; the server enforces its own limit too. */
  const MAX_UPLOAD_BYTES = 15 * 1024 * 1024;
  const ACCEPTED_EXTENSIONS = ['.pdf', '.jpg', '.jpeg', '.png'];

  const TITLE_MAX = 200;

  // Form fields
  let title = $state('');
  let category = $state('receipt');
  // `preselectItem` is only a starting value; changing the filter later must
  // not silently overwrite a choice the user already made in this form.
  let itemId = $state(untrack(() => preselectItem));
  let notes = $state('');
  let file = $state<File | null>(null);
  let fileInput = $state<HTMLInputElement | null>(null);
  let formErrors = $state<Record<string, string>>({});

  // Upload lifecycle
  type Phase = 'idle' | 'reserving' | 'uploading' | 'scanning' | 'available' | 'rejected' | 'failed' | 'error';
  let phase = $state<Phase>('idle');
  let progress = $state(0);
  let documentId = $state<string | null>(null);
  let docStatus = $state<DocumentStatusView | null>(null);
  let failure = $state<ApiFailure | null>(null);
  let errorText = $state('');
  let idempotencyKey = $state<string | null>(null);
  let uploadNote = $state('');
  let pollToken = 0;

  const busy = $derived(phase === 'reserving' || phase === 'uploading');
  const statusInfo = $derived(documentStatusInfo(docStatus?.status));
  const inProgress = $derived(phase === 'reserving' || phase === 'uploading' || phase === 'scanning');

  function newKey(): string {
    if (typeof crypto !== 'undefined' && 'randomUUID' in crypto) return crypto.randomUUID();
    return `k-${Date.now()}-${Math.random().toString(16).slice(2)}`;
  }

  function resetForm() {
    title = '';
    category = 'receipt';
    notes = '';
    itemId = preselectItem;
    file = null;
    if (fileInput) fileInput.value = '';
    formErrors = {};
  }

  function resetUploader() {
    pollToken += 1;
    phase = 'idle';
    progress = 0;
    documentId = null;
    docStatus = null;
    failure = null;
    errorText = '';
    uploadNote = '';
    idempotencyKey = null;
    resetForm();
  }

  function onFieldChange() {
    // A new payload must not reuse an idempotency key from a previous attempt.
    if (phase === 'idle' || phase === 'error') idempotencyKey = null;
    formErrors = {};
  }

  function onFileChange(event: Event) {
    onFieldChange();
    const input = event.currentTarget as HTMLInputElement;
    file = input.files && input.files[0] ? input.files[0] : null;
    if (!file) return;
    const lower = file.name.toLowerCase();
    if (!ACCEPTED_EXTENSIONS.some((ext) => lower.endsWith(ext))) {
      formErrors = { ...formErrors, file: 'Hanya berkas PDF, JPG, atau PNG yang dapat diunggah.' };
    } else if (file.size === 0) {
      formErrors = { ...formErrors, file: 'Berkas kosong tidak dapat diunggah.' };
    } else if (file.size > MAX_UPLOAD_BYTES) {
      formErrors = {
        ...formErrors,
        file: `Ukuran berkas ${formatBytes(file.size)} melebihi batas 15 MiB.`
      };
    }
  }

  function asFailure(status: number, body: { error?: ApiErrorBody } | null): ApiFailure {
    const envelope = body?.error;
    return {
      ok: false,
      status,
      code: envelope?.code ?? 'upload_failed',
      message: envelope?.message ?? 'Berkas gagal diunggah. Coba lagi.',
      fields: envelope?.fields ?? [],
      requestId: envelope?.request_id ?? ''
    };
  }

  function putFile(docId: string, payload: File): Promise<{ status: number; body: { error?: ApiErrorBody } | null }> {
    return new Promise((resolve, reject) => {
      const xhr = new XMLHttpRequest();
      xhr.open('PUT', `/api/v1/documents/${docId}/content`);
      xhr.withCredentials = true;
      xhr.setRequestHeader('X-File-Name', encodeURIComponent(payload.name));
      xhr.setRequestHeader('Content-Type', payload.type || 'application/octet-stream');
      xhr.upload.onprogress = (event) => {
        if (event.lengthComputable && event.total > 0) {
          // Leave a little room for the server-side response before reaching 100%.
          progress = Math.min(99, Math.round((event.loaded / event.total) * 100));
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
      xhr.ontimeout = () => reject(new Error('network'));
      xhr.onabort = () => reject(new Error('abort'));
      xhr.send(payload);
    });
  }

  const sleep = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));

  async function applyStatus(status: DocumentStatusView, token: number) {
    docStatus = status;
    if (token !== pollToken) return;
    if (status.status === 'available') {
      phase = 'available';
      progress = 100;
      await invalidateAll();
    } else if (status.status === 'rejected') {
      phase = 'rejected';
      progress = 100;
      await invalidateAll();
    } else if (status.status === 'failed') {
      phase = 'failed';
      await invalidateAll();
    } else if (status.status === 'pending_upload') {
      // The server never received the file (or it was rejected before storing).
      phase = 'error';
      errorText = 'Berkas belum diterima server. Silakan coba unggah lagi.';
    } else {
      phase = 'scanning';
    }
  }

  async function pollStatus(docId: string, token: number, attempts = 40) {
    for (let i = 0; i < attempts; i += 1) {
      await sleep(1500);
      if (token !== pollToken) return;
      const result = await api<DocumentStatusView>('GET', `/documents/${docId}/status`);
      if (token !== pollToken) return;
      if (!result.ok) {
        if (result.status === 401) {
          window.location.assign(`/login?next=${encodeURIComponent('/app/documents')}`);
          return;
        }
        if (result.status === 404) {
          phase = 'error';
          errorText = 'Dokumen tidak ditemukan. Mungkin sudah dihapus.';
          return;
        }
        // Transient failure: keep polling until attempts run out.
        continue;
      }
      if (result.data.status !== 'scanning') {
        await applyStatus(result.data, token);
        return;
      }
      docStatus = result.data;
    }
    if (token === pollToken) {
      phase = 'scanning';
      uploadNote = 'Pemindaian masih berjalan lebih lama dari biasanya. Anda dapat memeriksa lagi nanti.';
    }
  }

  async function resumeUpload() {
    if (!documentId || !file) return;
    pollToken += 1;
    const token = pollToken;
    failure = null;
    errorText = '';
    uploadNote = '';
    phase = 'uploading';
    progress = 0;
    try {
      const response = await putFile(documentId, file);
      if (token !== pollToken) return;
      if (response.status === 202) {
        docStatus = response.body as unknown as DocumentStatusView;
        phase = 'scanning';
        progress = 100;
        await invalidateAll();
        void pollStatus(documentId, token);
        return;
      }
      if (response.status === 401) {
        window.location.assign(`/login?next=${encodeURIComponent('/app/documents')}`);
        return;
      }
      if (response.status === 409) {
        // The previous attempt may have reached the server; check real status.
        const current = await api<DocumentStatusView>('GET', `/documents/${documentId}/status`);
        if (current.ok) {
          if (current.data.status === 'scanning') {
            await applyStatus(current.data, token);
            void pollStatus(documentId, token);
          } else {
            await applyStatus(current.data, token);
          }
        } else {
          phase = 'error';
          errorText = failureMessage(asFailure(response.status, response.body));
        }
        return;
      }
      const parsed = asFailure(response.status, response.body);
      if (response.status === 415) {
        phase = 'rejected';
        errorText = parsed.message;
        docStatus = { id: documentId, status: 'rejected', scan_result: 'content_type_unsupported', updated_at: new Date().toISOString() };
        await invalidateAll();
        return;
      }
      failure = parsed;
      phase = 'error';
      errorText = failureMessage(parsed);
      if (response.status === 413 || response.status === 400) {
        // The reserved document is still `pending_upload`; another file may be chosen.
        uploadNote = 'Pilih berkas lain yang memenuhi ketentuan lalu coba unggah lagi.';
      }
      await invalidateAll();
    } catch {
      if (token !== pollToken) return;
      // The connection dropped. The server may or may not have received the file.
      phase = 'error';
      errorText = 'Koneksi terputus saat mengunggah. Berkas mungkin sudah diterima server.';
      uploadNote = 'Tekan “Periksa status & lanjutkan” untuk memastikan.';
    }
  }

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (busy) return;
    failure = null;
    errorText = '';
    uploadNote = '';

    const localErrors: Record<string, string> = {};
    if (!title.trim()) localErrors.title = 'Judul dokumen wajib diisi.';
    else if (title.trim().length > TITLE_MAX) localErrors.title = `Judul maksimal ${TITLE_MAX} karakter.`;
    if (!file) localErrors.file = 'Pilih berkas PDF, JPG, atau PNG yang akan diunggah.';
    if (Object.keys(localErrors).length > 0) {
      formErrors = localErrors;
      return;
    }
    const payload = file as File;

    pollToken += 1;
    const token = pollToken;
    phase = 'reserving';
    progress = 0;
    if (!idempotencyKey) idempotencyKey = newKey();

    const reserve = await api<DocumentView>('POST', '/documents', {
      body: {
        title: title.trim(),
        category,
        notes: notes.trim() ? notes.trim() : null,
        item_id: itemId ? itemId : null
      },
      headers: { 'Idempotency-Key': idempotencyKey },
      redirectOn401: true
    });
    if (token !== pollToken) return;
    if (!reserve.ok) {
      const fields: Record<string, string> = {};
      for (const f of reserve.fields) fields[f.field] = f.message;
      formErrors = fields;
      // Keep the idempotency key only for transport failures / rate limits so a
      // retry with the same payload cannot create a duplicate document.
      if (reserve.status !== 0 && reserve.status !== 429) idempotencyKey = null;
      failure = reserve;
      phase = 'idle';
      return;
    }
    documentId = reserve.data.id;
    await resumeUpload();
  }

  async function checkAgain() {
    if (!documentId) return;
    pollToken += 1;
    const token = pollToken;
    const current = await api<DocumentStatusView>('GET', `/documents/${documentId}/status`);
    if (!current.ok) {
      errorText = failureMessage(current);
      return;
    }
    if (current.data.status === 'scanning') {
      phase = 'scanning';
      uploadNote = '';
      void pollStatus(documentId, token);
    } else if (current.data.status === 'pending_upload') {
      await resumeUpload();
    } else {
      await applyStatus(current.data, token);
    }
  }

  async function discardDocument() {
    if (!documentId) {
      resetUploader();
      return;
    }
    await api('DELETE', `/documents/${documentId}`, { redirectOn401: true });
    resetUploader();
    await invalidateAll();
  }
</script>

<section id="unggah" class="card scroll-mt-24 p-5 sm:p-6" aria-labelledby="unggah-judul">
  <div class="flex items-start gap-3">
    <span class="grid h-10 w-10 shrink-0 place-items-center rounded-xl bg-forest-soft text-forest">
      <Icon name="upload" size={20} />
    </span>
    <div>
      <h2 id="unggah-judul" class="text-xl">Unggah dokumen</h2>
      <p class="mt-1 text-sm text-ink-soft">
        Berkas PDF, JPG, atau PNG maksimal 15 MiB. Setelah diunggah, berkas diperiksa lebih dulu
        dan baru dapat diunduh jika berstatus Tersedia.
      </p>
    </div>
  </div>

  {#if phase === 'idle' || phase === 'reserving'}
    {#if failure}
      <div class="alert alert-error mt-5" role="alert">{failureMessage(failure)}</div>
    {/if}
    <form class="mt-5 grid gap-4" novalidate onsubmit={submit}>
      <div class="grid gap-4 sm:grid-cols-2">
        <div class="sm:col-span-2">
          <label class="label" for="doc-title">Judul dokumen <span class="text-rust" aria-hidden="true">*</span></label>
          <input
            class="input"
            id="doc-title"
            name="title"
            required
            maxlength={TITLE_MAX}
            placeholder="Contoh: Nota pembelian laptop"
            bind:value={title}
            oninput={onFieldChange}
            aria-invalid={formErrors.title ? 'true' : undefined}
            aria-describedby={formErrors.title ? 'doc-title-error' : undefined}
            disabled={busy}
          />
          {#if formErrors.title}<p class="field-error" id="doc-title-error">{formErrors.title}</p>{/if}
        </div>

        <div>
          <label class="label" for="doc-category">Kategori</label>
          <select class="input" id="doc-category" name="category" bind:value={category} onchange={onFieldChange} disabled={busy}>
            {#each Object.entries(CATEGORY_LABELS) as [value, label]}
              <option {value}>{label}</option>
            {/each}
          </select>
          {#if formErrors.category}<p class="field-error">{formErrors.category}</p>{/if}
        </div>

        <div>
          <label class="label" for="doc-item">Terkait barang <span class="font-normal text-ink-faint">(opsional)</span></label>
          <select class="input" id="doc-item" name="item_id" bind:value={itemId} onchange={onFieldChange} disabled={busy}>
            <option value="">Tidak terkait barang tertentu</option>
            {#each items as item (item.id)}
              <option value={item.id}>{item.name}</option>
            {/each}
          </select>
          {#if formErrors.item_id}<p class="field-error">{formErrors.item_id}</p>{/if}
        </div>

        <div class="sm:col-span-2">
          <label class="label" for="doc-notes">Catatan <span class="font-normal text-ink-faint">(opsional)</span></label>
          <textarea
            class="input"
            id="doc-notes"
            name="notes"
            rows="2"
            maxlength="2000"
            placeholder="Misalnya: nomor nota, tanggal cetak, atau tempat menyimpan salinan kertas."
            bind:value={notes}
            oninput={onFieldChange}
            disabled={busy}
          ></textarea>
          {#if formErrors.notes}<p class="field-error">{formErrors.notes}</p>{/if}
        </div>

        <div class="sm:col-span-2">
          <label class="label" for="doc-file">Berkas <span class="text-rust" aria-hidden="true">*</span></label>
          <input
            class="input file:mr-3 file:rounded-md file:border-0 file:bg-forest-soft file:px-3 file:py-1.5 file:text-sm file:font-semibold file:text-forest hover:file:cursor-pointer"
            id="doc-file"
            name="file"
            type="file"
            accept=".pdf,.jpg,.jpeg,.png,application/pdf,image/jpeg,image/png"
            bind:this={fileInput}
            onchange={onFileChange}
            aria-invalid={formErrors.file ? 'true' : undefined}
            aria-describedby={formErrors.file ? 'doc-file-error' : 'doc-file-hint'}
            disabled={busy}
          />
          <p class="hint mt-1.5" id="doc-file-hint">
            Tipe berkas ditentukan dari isinya, bukan dari ekstensi. Berkas yang isinya tidak cocok
            akan ditolak.
          </p>
          {#if formErrors.file}<p class="field-error" id="doc-file-error">{formErrors.file}</p>{/if}
        </div>
      </div>

      <div class="alert alert-warn text-sm">
        Jangan mengunggah KTP, SIM, paspor, dokumen kesehatan, rekening, atau dokumen anak. KeepSafe
        hanya untuk nota, garansi, manual, dan dokumen barang yang tidak sensitif.
      </div>

      <div class="flex flex-col-reverse gap-2.5 sm:flex-row sm:items-center sm:justify-between">
        <p class="text-xs text-ink-faint">Progres unggahan dan status pemindaian akan tampil di sini.</p>
        <button class="btn btn-primary" type="submit" disabled={busy}>
          {#if phase === 'reserving'}
            <Icon name="loader" size={17} class="animate-spin" /> Menyiapkan…
          {:else}
            <Icon name="upload" size={17} /> Unggah &amp; pindai
          {/if}
        </button>
      </div>
    </form>
  {:else}
    <!-- Progress / result panel -->
    <div class="mt-5" aria-live="polite">
      {#if phase === 'uploading' || (phase === 'error' && documentId && docStatus?.status !== 'pending_upload')}
        <div class="rounded-xl border border-line bg-paper p-4">
          <div class="flex items-center justify-between gap-3">
            <p class="font-semibold">Mengunggah berkas…</p>
            <span class="text-sm font-numeric font-semibold">{progress}%</span>
          </div>
          <div
            class="mt-3 h-2.5 w-full overflow-hidden rounded-full bg-paper-deep"
            role="progressbar"
            aria-label="Progres unggahan berkas"
            aria-valuemin="0"
            aria-valuemax="100"
            aria-valuenow={progress}
          >
            <div class="h-full rounded-full bg-forest transition-[width] duration-200" style:width="{progress}%"></div>
          </div>
          <p class="mt-2 text-sm text-ink-soft">{file?.name ?? 'Berkas'} · {file ? formatBytes(file.size) : ''}</p>
        </div>
      {/if}

      {#if phase === 'scanning'}
        <div class="rounded-xl border border-sky-ink/25 bg-sky-soft p-4">
          <div class="flex items-start gap-3">
            <Icon name="scan" size={22} class="mt-0.5 shrink-0 animate-pulse text-sky-ink" />
            <div>
              <p class="font-semibold text-[#1e3c4c]">Berkas sedang dipindai…</p>
              <p class="mt-1 text-sm text-[#2d4e5f]">
                Berkas berada di area karantina dan belum dapat diunduh. Anda boleh meninggalkan
                halaman ini; pemindaian berlanjut di latar belakang.
              </p>
              {#if uploadNote}<p class="mt-2 text-sm font-medium text-[#1e3c4c]">{uploadNote}</p>{/if}
            </div>
          </div>
          <div class="mt-4 flex flex-wrap gap-2">
            <button class="btn btn-secondary btn-sm" type="button" onclick={checkAgain}>
              Periksa status
            </button>
            <a class="btn btn-ghost btn-sm" href="/app/documents/{documentId}">Buka halaman dokumen</a>
          </div>
        </div>
      {:else if phase === 'available'}
        <div class="rounded-xl border border-forest/30 bg-forest-soft p-4">
          <div class="flex items-start gap-3">
            <Icon name="check-circle" size={22} class="mt-0.5 shrink-0 text-forest" />
            <div>
              <p class="font-semibold text-forest-deep">Dokumen tersedia</p>
              <p class="mt-1 text-sm text-forest-deep/85">
                {title.trim() || 'Dokumen'} lolos pemindaian dan sekarang dapat diunduh.
              </p>
            </div>
          </div>
          <div class="mt-4 flex flex-wrap gap-2">
            <a class="btn btn-primary btn-sm" href="/app/documents/{documentId}">Lihat dokumen</a>
            {#if documentId}
              <a class="btn btn-secondary btn-sm" href="/api/v1/documents/{documentId}/content" download>
                <Icon name="download" size={15} /> Unduh
              </a>
            {/if}
            <button class="btn btn-ghost btn-sm" type="button" onclick={resetUploader}>Unggah dokumen lain</button>
          </div>
        </div>
      {:else if phase === 'rejected'}
        <div class="rounded-xl border border-rust/35 bg-rust-soft p-4">
          <div class="flex items-start gap-3">
            <Icon name="shield-x" size={22} class="mt-0.5 shrink-0 text-rust" />
            <div>
              <p class="font-semibold text-[#6f2116]">Berkas ditolak</p>
              <p class="mt-1 text-sm text-[#6f2116]">
                {errorText || 'Berkas tidak lolos pemeriksaan keamanan dan tidak dapat diunduh.'}
              </p>
              {#if docStatus?.scan_result}
                <p class="mt-2 text-sm text-[#6f2116]">
                  Hasil pemeriksaan: <span class="font-semibold">{scanResultLabel(docStatus.scan_result)}</span>
                </p>
              {/if}
              <p class="mt-2 text-xs text-[#6f2116]/85">
                Berkas yang ditolak tidak disimpan sebagai dokumen yang dapat diakses. Anda dapat
                mencoba mengunggah berkas lain sebagai dokumen baru.
              </p>
            </div>
          </div>
          <div class="mt-4 flex flex-wrap gap-2">
            <button class="btn btn-secondary btn-sm" type="button" onclick={resetUploader}>
              Unggah dokumen lain
            </button>
            <a class="btn btn-ghost btn-sm" href="/app/documents/{documentId}">Lihat status dokumen</a>
          </div>
        </div>
      {:else if phase === 'failed'}
        <div class="rounded-xl border border-rust/35 bg-rust-soft p-4">
          <div class="flex items-start gap-3">
            <Icon name="alert-triangle" size={22} class="mt-0.5 shrink-0 text-rust" />
            <div>
              <p class="font-semibold text-[#6f2116]">Pemindaian tidak selesai</p>
              <p class="mt-1 text-sm text-[#6f2116]">
                Kami tidak dapat memastikan berkas aman, sehingga berkas tidak dapat diunduh.
                {scanResultLabel(docStatus?.scan_result ?? 'scan_unavailable')}.
              </p>
              <p class="mt-2 text-xs text-[#6f2116]/85">
                Anda dapat mencoba mengunggah ulang berkas yang sama, atau menghapus dokumen ini lalu
                membuat dokumen baru.
              </p>
            </div>
          </div>
          <div class="mt-4 flex flex-wrap gap-2">
            {#if file}
              <button class="btn btn-primary btn-sm" type="button" onclick={resumeUpload}>
                Coba unggah ulang
              </button>
            {/if}
            <button class="btn btn-secondary btn-sm" type="button" onclick={discardDocument}>
              Hapus dokumen &amp; mulai baru
            </button>
            <a class="btn btn-ghost btn-sm" href="/app/documents/{documentId}">Lihat status dokumen</a>
          </div>
        </div>
      {:else if phase === 'error'}
        <div class="rounded-xl border border-amber/40 bg-amber-soft p-4">
          <div class="flex items-start gap-3">
            <Icon name="alert-triangle" size={22} class="mt-0.5 shrink-0 text-amber" />
            <div>
              <p class="font-semibold text-[#6a3c0d]">Unggahan belum selesai</p>
              <p class="mt-1 text-sm text-[#6a3c0d]">{errorText}</p>
              {#if uploadNote}<p class="mt-1.5 text-sm text-[#6a3c0d]">{uploadNote}</p>{/if}
              {#if failure && failure.requestId}
                <p class="mt-1 text-xs text-[#6a3c0d]/80">
                  Kode: {failure.code} · ID permintaan: {failure.requestId}
                </p>
              {/if}
            </div>
          </div>
          <div class="mt-4 flex flex-wrap gap-2">
            {#if documentId}
              <button class="btn btn-primary btn-sm" type="button" onclick={checkAgain}>
                Periksa status &amp; lanjutkan
              </button>
              {#if file}
                <button class="btn btn-secondary btn-sm" type="button" onclick={resumeUpload}>
                  Coba unggah lagi
                </button>
              {/if}
            {/if}
            {#if documentId}
              {#if docStatus?.status === 'pending_upload' || !docStatus}
                <button class="btn btn-danger-outline btn-sm" type="button" onclick={discardDocument}>
                  Batalkan &amp; hapus dokumen
                </button>
              {/if}
            {:else}
              <button class="btn btn-secondary btn-sm" type="button" onclick={resetUploader}>Kembali ke formulir</button>
            {/if}
          </div>
        </div>
      {/if}

      <dl class="mt-4 grid gap-x-6 gap-y-1.5 text-sm sm:grid-cols-2">
        <div class="flex gap-2">
          <dt class="text-ink-faint">Status:</dt>
          <dd class="font-medium">{docStatus ? statusInfo.label : documentStatusInfo('pending_upload').label}</dd>
        </div>
      </dl>
    </div>
  {/if}
</section>
