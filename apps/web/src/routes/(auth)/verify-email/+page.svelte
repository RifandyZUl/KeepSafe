<script lang="ts">
  import { onMount } from 'svelte';
  import Icon from '#lib/components/Icon.svelte';
  import { api, failureMessage } from '#lib/api';
  import type { PageData } from './$types';

  let { data }: { data: PageData } = $props();

  let phase: 'missing' | 'working' | 'success' | 'error' = $state('missing');
  let errorText = $state('');

  async function verify(token: string) {
    if (!token) {
      phase = 'missing';
      return;
    }
    phase = 'working';
    errorText = '';
    const result = await api('POST', '/auth/verify-email', { body: { token } });
    if (result.ok) {
      phase = 'success';
    } else {
      phase = 'error';
      errorText = failureMessage(result);
    }
  }

  // The one-time token is consumed on mount only; it is never re-sent when the
  // component updates.
  onMount(() => {
    const token = data.token;
    if (token) {
      void verify(token);
    } else {
      phase = 'missing';
    }
  });
</script>

<svelte:head>
  <title>Verifikasi email — KeepSafe</title>
  <meta name="robots" content="noindex, nofollow" />
</svelte:head>

<div class="card p-6 sm:p-8" aria-live="polite">
  {#if phase === 'missing'}
    <span class="grid h-12 w-12 place-items-center rounded-xl bg-amber-soft text-amber">
      <Icon name="alert-triangle" size={24} />
    </span>
    <h1 class="mt-4 text-3xl">Tautan verifikasi tidak lengkap</h1>
    <p class="mt-3 leading-relaxed text-ink-soft">
      Alamat halaman ini tidak memuat token verifikasi. Buka kembali tautan dari email yang kami
      kirim, atau minta tautan baru dengan mendaftar ulang memakai email dan kata sandi yang sama.
    </p>
    <div class="mt-6 flex flex-col gap-2.5 sm:flex-row">
      <a class="btn btn-primary flex-1" href="/register">Daftar ulang untuk tautan baru</a>
      <a class="btn btn-secondary flex-1" href="/login">Ke halaman masuk</a>
    </div>
  {:else if phase === 'working'}
    <span class="grid h-12 w-12 place-items-center rounded-xl bg-sky-soft text-sky-ink">
      <Icon name="loader" size={24} class="animate-spin" />
    </span>
    <h1 class="mt-4 text-3xl">Memverifikasi email…</h1>
    <p class="mt-3 text-ink-soft">Mohon tunggu sebentar, kami sedang memeriksa tautan Anda.</p>
  {:else if phase === 'success'}
    <span class="grid h-12 w-12 place-items-center rounded-xl bg-forest-soft text-forest">
      <Icon name="check-circle" size={24} />
    </span>
    <h1 class="mt-4 text-3xl">Email berhasil diverifikasi</h1>
    <p class="mt-3 leading-relaxed text-ink-soft">
      Akun Anda sudah aktif. Silakan masuk menggunakan email dan kata sandi yang Anda daftarkan.
    </p>
    <a class="btn btn-primary mt-6 w-full" href="/login">Masuk ke akun Anda</a>
  {:else}
    <span class="grid h-12 w-12 place-items-center rounded-xl bg-rust-soft text-rust">
      <Icon name="x-circle" size={24} />
    </span>
    <h1 class="mt-4 text-3xl">Tautan tidak dapat digunakan</h1>
    <p class="alert alert-error mt-4 text-sm" role="alert">{errorText}</p>
    <p class="mt-4 text-sm leading-relaxed text-ink-soft">
      Tautan verifikasi hanya berlaku 24 jam dan sekali pakai. Jika sudah kedaluwarsa atau pernah
      dipakai, daftar ulang dengan email dan kata sandi yang sama untuk mendapatkan tautan baru —
      tautan lama otomatis dibatalkan. Jika akun Anda sudah terverifikasi, langsung saja masuk.
    </p>
    <div class="mt-6 flex flex-col gap-2.5 sm:flex-row">
      <a class="btn btn-primary flex-1" href="/register">Minta tautan baru</a>
      <a class="btn btn-secondary flex-1" href="/login">Ke halaman masuk</a>
    </div>
  {/if}
</div>
