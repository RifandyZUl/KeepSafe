<script lang="ts">
  import { goto, invalidateAll } from '$app/navigation';
  import Icon from '#lib/components/Icon.svelte';
  import ProgressBar from '#lib/components/ProgressBar.svelte';
  import type { Outcome } from '#lib/api';
  import { UPLOAD_ACCEPT, fileProblem, putFile } from '#lib/upload';
  import type { DocumentView } from '#lib/types';

  interface Props {
    doc: DocumentView;
    report: (outcome?: Outcome) => void;
  }

  let { doc, report }: Props = $props();

  let input = $state<HTMLInputElement | null>(null);
  let file = $state<File | null>(null);
  let problem = $state('');
  let uploading = $state(false);
  let progress = $state(0);

  function pick() {
    const picked = input?.files?.[0] ?? null;
    problem = (picked && fileProblem(picked)) ?? '';
    file = problem ? null : picked;
  }

  async function reupload(event: SubmitEvent) {
    event.preventDefault();
    if (uploading) return;
    problem = '';
    report();
    if (!file) {
      problem = 'Pilih berkas PDF, JPG, atau PNG terlebih dahulu.';
      return;
    }
    uploading = true;
    progress = 0;
    try {
      const response = await putFile(doc.id, file, (percent) => (progress = percent));
      if (response.status === 202) {
        progress = 100;
        report({ notice: 'Berkas diterima dan sedang dipindai. Halaman ini akan diperbarui otomatis.' });
        file = null;
        if (input) input.value = '';
        await invalidateAll();
      } else if (response.status === 401) {
        await goto(`/login?next=${encodeURIComponent(`/app/documents/${doc.id}`)}`);
      } else {
        problem =
          response.body?.error?.message ??
          (response.status === 409
            ? 'Dokumen ini tidak dapat diunggah ulang pada status saat ini.'
            : 'Berkas gagal diunggah. Coba lagi.');
        await invalidateAll();
      }
    } catch {
      problem = 'Koneksi terputus saat mengunggah. Periksa status dokumen sebelum mencoba lagi.';
    } finally {
      uploading = false;
    }
  }
</script>

<section class="card mt-5 p-5 sm:p-6" aria-labelledby="unggah-ulang-judul">
  <h2 id="unggah-ulang-judul" class="text-xl">Unggah berkas</h2>
  <p class="mt-1 text-sm text-ink-soft">
    Berkas PDF, JPG, atau PNG maksimal 15 MiB. Nama berkas asli akan tercatat.
  </p>
  {#if problem}
    <p class="alert alert-error mt-4 text-sm" role="alert">{problem}</p>
  {/if}
  <form class="mt-4 grid gap-4" novalidate onsubmit={reupload}>
    <div>
      <label class="label" for="reupload-file">Pilih berkas</label>
      <input
        class="input file:mr-3 file:rounded-md file:border-0 file:bg-brand-soft file:px-3 file:py-1.5 file:text-sm file:font-semibold file:text-brand hover:file:cursor-pointer"
        id="reupload-file"
        type="file"
        accept={UPLOAD_ACCEPT}
        bind:this={input}
        onchange={pick}
        disabled={uploading}
        aria-invalid={problem ? 'true' : undefined}
      />
    </div>
    {#if uploading}
      <div aria-live="polite">
        <div class="flex items-center justify-between text-sm">
          <span class="font-semibold">Mengunggah…</span>
          <span class="font-numeric font-semibold">{progress}%</span>
        </div>
        <div class="mt-2"><ProgressBar value={progress} /></div>
      </div>
    {/if}
    <div class="flex justify-end">
      <button class="btn btn-primary" type="submit" disabled={uploading || !file}>
        {#if uploading}
          <Icon name="loader" size={17} class="animate-spin" /> Mengunggah…
        {:else}
          <Icon name="upload" size={17} /> Unggah &amp; pindai
        {/if}
      </button>
    </div>
  </form>
</section>
