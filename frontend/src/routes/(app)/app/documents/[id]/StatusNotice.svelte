<script lang="ts">
  import Icon from '#lib/components/Icon.svelte';
  import { documentStatusInfo, scanResultLabel } from '#lib/labels';
  import type { DocumentView } from '#lib/types';

  let { doc }: { doc: DocumentView } = $props();

  const statusInfo = $derived(documentStatusInfo(doc.status));
</script>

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
