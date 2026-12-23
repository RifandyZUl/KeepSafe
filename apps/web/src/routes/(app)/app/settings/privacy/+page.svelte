<script lang="ts">
  import { goto, invalidateAll } from '$app/navigation';
  import Icon from '#lib/components/Icon.svelte';
  import StatusBadge from '#lib/components/StatusBadge.svelte';
  import { api, failureMessage, type ApiFailure } from '#lib/api';
  import { formatBytes, formatDateTime } from '#lib/format';
  import { exportStatusInfo } from '#lib/labels';
  import type { DeleteAccountResponse, ExportRequestView } from '#lib/types';
  import type { PageData } from './$types';

  let { data }: { data: PageData } = $props();

  const tz = $derived(data.user.timezone);
  let notice = $state('');
  let errorText = $state('');
  let busy = $state<string | null>(null);

  // ------------------------------------------------------------- export data
  let exportPassword = $state('');
  let exportFailure = $state<ApiFailure | null>(null);

  const hasPendingExport = $derived(
    data.exports.some((e) => e.status === 'queued' || e.status === 'processing')
  );

  $effect(() => {
    if (!hasPendingExport) return;
    const timer = setInterval(() => {
      void invalidateAll();
    }, 2500);
    return () => clearInterval(timer);
  });

  function exportField(field: string): string | undefined {
    return exportFailure?.fields.find((f) => f.field === field)?.message;
  }

  async function requestExport(event: SubmitEvent) {
    event.preventDefault();
    if (busy === 'export') return;
    notice = '';
    errorText = '';
    exportFailure = null;
    if (!exportPassword) {
      exportFailure = {
        ok: false,
        status: 422,
        code: 'validation_error',
        message: 'Masukkan kata sandi akun Anda untuk melanjutkan.',
        fields: [{ field: 'password', message: 'Kata sandi wajib diisi.' }],
        requestId: ''
      };
      return;
    }
    busy = 'export';
    const result = await api<ExportRequestView>('POST', '/privacy/export', {
      body: { password: exportPassword },
      redirectOn401: true
    });
    busy = null;
    if (result.ok) {
      exportPassword = '';
      notice =
        'Permintaan ekspor diterima. Arsip ZIP sedang disiapkan dan akan muncul di daftar di bawah setelah siap.';
      await invalidateAll();
    } else {
      exportFailure = result;
    }
  }

  function exportHref(item: ExportRequestView): string {
    return item.download_url ?? `/api/v1/privacy/export/${item.id}/download`;
  }

  // ----------------------------------------------------------- delete account
  let deletePassword = $state('');
  let deleteConfirmation = $state('');
  let deleteFailure = $state<ApiFailure | null>(null);
  let showDeleteForm = $state(false);

  const canDelete = $derived(
    deletePassword.length > 0 && deleteConfirmation.trim() === 'HAPUS AKUN'
  );

  function deleteField(field: string): string | undefined {
    return deleteFailure?.fields.find((f) => f.field === field)?.message;
  }

  async function deleteAccount(event: SubmitEvent) {
    event.preventDefault();
    if (busy === 'delete') return;
    notice = '';
    errorText = '';
    deleteFailure = null;
    if (!canDelete) {
      deleteFailure = {
        ok: false,
        status: 422,
        code: 'validation_error',
        message: 'Masukkan kata sandi dan ketik HAPUS AKUN untuk mengonfirmasi.',
        fields: [],
        requestId: ''
      };
      return;
    }
    busy = 'delete';
    const result = await api<DeleteAccountResponse>('POST', '/privacy/delete-account', {
      body: { password: deletePassword, confirmation: deleteConfirmation.trim() },
      redirectOn401: true
    });
    busy = null;
    if (result.ok) {
      await goto('/login?akun=dihapus', { invalidateAll: true });
    } else if (result.status === 401 && result.code !== 'invalid_credentials') {
      await goto('/login', { invalidateAll: true });
    } else {
      deleteFailure = result;
    }
  }
</script>

<svelte:head>
  <title>Privasi &amp; data — KeepSafe</title>
</svelte:head>

<header>
  <p class="eyebrow">Pengaturan</p>
  <h1 class="mt-2 text-3xl sm:text-4xl">Privasi &amp; data</h1>
  <p class="mt-2 max-w-2xl text-ink-soft">
    Data arsip ini milik Anda. Unduh salinannya dalam satu arsip ZIP, atau hapus akun beserta
    seluruh isinya.
  </p>
</header>

{#if notice}
  <div class="alert alert-success mt-5" role="status">{notice}</div>
{/if}
{#if errorText}
  <div class="alert alert-error mt-5" role="alert">{errorText}</div>
{/if}

<section class="card mt-6 p-5 sm:p-6" aria-labelledby="ringkasan-privasi">
  <h2 id="ringkasan-privasi" class="text-xl">Ringkasan praktik data</h2>
  <ul class="mt-4 grid gap-2.5 text-sm leading-relaxed text-ink-soft">
    <li class="flex items-start gap-2">
      <Icon name="check" size={16} class="mt-0.5 shrink-0 text-forest" strokeWidth={2.2} />
      Kami menyimpan email, hash kata sandi, zona waktu, metadata barang/dokumen/garansi,
      berkas yang Anda unggah, dan log audit keamanan tanpa token atau kata sandi mentah.
    </li>
    <li class="flex items-start gap-2">
      <Icon name="check" size={16} class="mt-0.5 shrink-0 text-forest" strokeWidth={2.2} />
      Kami tidak menjual data, tidak memasang pelacak iklan, dan tidak menggunakan enkripsi
      end-to-end. Penyedia penyimpanan dan hosting dapat mengakses data sesuai konfigurasi
      operasional.
    </li>
    <li class="flex items-start gap-2">
      <Icon name="check" size={16} class="mt-0.5 shrink-0 text-forest" strokeWidth={2.2} />
      Saat Anda menghapus data, akses melalui aplikasi berhenti seketika dan worker membersihkan
      berkas fisik serta ekspor pada hitungan menit hingga jam berikutnya.
    </li>
  </ul>
  <p class="mt-4 text-sm text-ink-soft">
    Rincian lengkap ada di
    <a class="link font-semibold" href="/legal/privacy">Kebijakan Privasi</a> dan
    <a class="link font-semibold" href="/legal/terms">Ketentuan Penggunaan</a> (keduanya masih
    berstatus draf beta).
  </p>
</section>

<!-- Export -->
<section class="card mt-5 p-5 sm:p-6" aria-labelledby="ekspor-data">
  <div class="flex items-start gap-3">
    <span class="grid h-10 w-10 shrink-0 place-items-center rounded-xl bg-forest-soft text-forest">
      <Icon name="archive" size={19} />
    </span>
    <div>
      <h2 id="ekspor-data" class="text-xl">Ekspor data</h2>
      <p class="mt-1 text-sm text-ink-soft">
        Kami menyiapkan arsip ZIP berisi metadata (JSON dan CSV) serta semua berkas dokumen Anda
        yang berstatus tersedia. Tautan unduhan hanya berlaku singkat dan hanya untuk akun ini.
      </p>
    </div>
  </div>

  {#if exportFailure}
    <div class="alert alert-error mt-4" role="alert">{failureMessage(exportFailure)}</div>
  {/if}

  <form class="mt-5 grid gap-4 sm:grid-cols-[1fr_auto] sm:items-end" novalidate onsubmit={requestExport}>
    <div>
      <label class="label" for="export-password">Kata sandi akun saat ini</label>
      <input
        class="input"
        id="export-password"
        type="password"
        autocomplete="current-password"
        required
        bind:value={exportPassword}
        aria-invalid={exportField('password') ? 'true' : undefined}
        aria-describedby="export-password-hint export-password-error"
      />
      <p class="hint mt-1.5" id="export-password-hint">
        Diperlukan untuk memastikan permintaan berasal dari Anda. Permintaan dibatasi lajunya.
      </p>
      {#if exportField('password')}
        <p class="field-error" id="export-password-error">{exportField('password')}</p>
      {/if}
    </div>
    <button class="btn btn-primary" type="submit" disabled={busy === 'export'}>
      {#if busy === 'export'}
        <Icon name="loader" size={17} class="animate-spin" /> Mengirim permintaan…
      {:else}
        Minta ekspor
      {/if}
    </button>
  </form>

  <div class="mt-6" aria-live="polite">
    <h3 class="font-sans text-xs font-bold uppercase tracking-[0.12em] text-ink-faint">
      Permintaan terbaru
    </h3>
    {#if data.exports.length === 0}
      <p class="mt-2.5 rounded-lg border border-dashed border-line-strong p-4 text-sm text-ink-soft">
        Belum ada permintaan ekspor. Arsip yang siap akan tercantum di sini beserta tombol unduh.
      </p>
    {:else}
      <ul class="mt-2.5 grid gap-2.5">
        {#each data.exports as item (item.id)}
          {@const info = exportStatusInfo(item.status)}
          <li class="flex flex-col gap-3 rounded-xl border border-line bg-paper p-4 sm:flex-row sm:items-center sm:justify-between">
            <div class="min-w-0">
              <div class="flex flex-wrap items-center gap-2">
                <StatusBadge info={info} size="sm" />
                {#if item.size_bytes !== null}
                  <span class="text-xs font-numeric text-ink-faint">{formatBytes(item.size_bytes)}</span>
                {/if}
              </div>
              <dl class="mt-2 flex flex-wrap gap-x-5 gap-y-1 text-xs text-ink-faint">
                <div class="flex gap-1">
                  <dt>Diminta</dt>
                  <dd class="font-medium text-ink-soft">{formatDateTime(item.created_at, tz)}</dd>
                </div>
                {#if item.completed_at}
                  <div class="flex gap-1">
                    <dt>Selesai</dt>
                    <dd class="font-medium text-ink-soft">{formatDateTime(item.completed_at, tz)}</dd>
                  </div>
                {/if}
                {#if item.expires_at}
                  <div class="flex gap-1">
                    <dt>Berlaku sampai</dt>
                    <dd class="font-medium text-ink-soft">{formatDateTime(item.expires_at, tz)}</dd>
                  </div>
                {/if}
              </dl>
              {#if item.status === 'expired'}
                <p class="mt-1.5 text-xs text-ink-faint">
                  Arsip sudah dibersihkan. Ajukan permintaan ekspor baru bila masih diperlukan.
                </p>
              {:else if item.status === 'failed'}
                <p class="mt-1.5 text-xs text-rust">
                  Ekspor gagal disiapkan. Ajukan permintaan baru; bila terus gagal, hubungi kami.
                </p>
              {/if}
            </div>
            {#if item.status === 'ready' && item.download_url}
              <a class="btn btn-primary btn-sm shrink-0 self-start sm:self-center" href={exportHref(item)} download>
                <Icon name="download" size={15} /> Unduh ZIP
              </a>
            {/if}
          </li>
        {/each}
      </ul>
      {#if hasPendingExport}
        <p class="mt-3 flex items-center gap-2 text-xs text-ink-faint">
          <Icon name="loader" size={14} class="animate-spin" /> Status diperbarui otomatis selama
          ekspor diproses.
        </p>
      {/if}
    {/if}
  </div>
</section>

<!-- Delete account -->
<section class="card mt-5 border-rust/35 p-5 sm:p-6" aria-labelledby="hapus-akun">
  <div class="flex items-start gap-3">
    <span class="grid h-10 w-10 shrink-0 place-items-center rounded-xl bg-rust-soft text-rust">
      <Icon name="trash" size={19} />
    </span>
    <div>
      <h2 id="hapus-akun" class="text-xl">Hapus akun</h2>
      <p class="mt-1 text-sm leading-relaxed text-ink-soft">
        Penghapusan bersifat permanen. Setelah dikonfirmasi, akses ke akun ditutup seketika, semua
        sesi dicabut, email dianonimkan, dan worker menghapus barang, dokumen, garansi, pengingat,
        berkas fisik, serta arsip ekspor Anda. Tindakan ini tidak dapat dibatalkan.
      </p>
    </div>
  </div>

  <div class="alert alert-warn mt-4 text-sm">
    <p class="font-semibold">Simpan salinan Anda terlebih dahulu.</p>
    <p class="mt-1">
      Jika masih membutuhkan nota atau kartu garansi, ajukan ekspor data dan unduh ZIP-nya
      sebelum menghapus akun. Ekspor yang belum sempat diunduh juga akan dihapus.
    </p>
  </div>

  {#if !showDeleteForm}
    <button
      class="btn btn-danger-outline mt-5"
      type="button"
      onclick={() => {
        showDeleteForm = true;
        deleteFailure = null;
      }}
    >
      <Icon name="trash" size={16} /> Saya ingin menghapus akun
    </button>
  {:else}
    {#if deleteFailure}
      <div class="alert alert-error mt-4" role="alert">{failureMessage(deleteFailure)}</div>
    {/if}
    <form class="mt-5 grid gap-4" novalidate onsubmit={deleteAccount}>
      <div>
        <label class="label" for="delete-password">Kata sandi akun saat ini</label>
        <input
          class="input"
          id="delete-password"
          type="password"
          autocomplete="current-password"
          required
          bind:value={deletePassword}
          aria-invalid={deleteField('password') ? 'true' : undefined}
          aria-describedby={deleteField('password') ? 'delete-password-error' : undefined}
        />
        {#if deleteField('password')}
          <p class="field-error" id="delete-password-error">{deleteField('password')}</p>
        {/if}
      </div>
      <div>
        <label class="label" for="delete-confirmation">
          Ketik <span class="font-mono font-bold">HAPUS AKUN</span> untuk mengonfirmasi
        </label>
        <input
          class="input font-mono"
          id="delete-confirmation"
          autocomplete="off"
          autocapitalize="characters"
          spellcheck="false"
          placeholder="HAPUS AKUN"
          bind:value={deleteConfirmation}
          aria-invalid={deleteField('confirmation') ? 'true' : undefined}
          aria-describedby="delete-confirmation-hint delete-confirmation-error"
        />
        <p class="hint mt-1.5" id="delete-confirmation-hint">
          Harus diketik persis dengan huruf kapital: HAPUS AKUN.
        </p>
        {#if deleteField('confirmation')}
          <p class="field-error" id="delete-confirmation-error">{deleteField('confirmation')}</p>
        {/if}
      </div>
      <div class="flex flex-col-reverse gap-2.5 border-t border-line pt-4 sm:flex-row sm:justify-end">
        <button
          class="btn btn-ghost"
          type="button"
          onclick={() => {
            showDeleteForm = false;
            deletePassword = '';
            deleteConfirmation = '';
            deleteFailure = null;
          }}
          disabled={busy === 'delete'}
        >
          Batal
        </button>
        <button class="btn btn-danger" type="submit" disabled={!canDelete || busy === 'delete'}>
          {#if busy === 'delete'}
            <Icon name="loader" size={17} class="animate-spin" /> Menghapus akun…
          {:else}
            <Icon name="trash" size={16} /> Hapus akun secara permanen
          {/if}
        </button>
      </div>
    </form>
  {/if}
</section>
