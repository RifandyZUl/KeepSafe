<script lang="ts">
  import { enhance } from '$app/forms';
  import Icon from '#lib/components/Icon.svelte';
  import type { ActionData, PageData } from './$types';

  let { data, form }: { data: PageData; form: ActionData } = $props();
  let submitting = $state(false);
</script>

<svelte:head>
  <title>Verifikasi email — KeepSafe</title>
  <meta name="robots" content="noindex, nofollow" />
</svelte:head>

<div class="card p-6 sm:p-8" aria-live="polite">
  {#if form?.done}
    <span class="grid h-12 w-12 place-items-center rounded-xl bg-brand-soft text-brand">
      <Icon name="check-circle" size={24} />
    </span>
    <h1 class="mt-4 text-3xl">Email berhasil diverifikasi</h1>
    <p class="mt-3 leading-relaxed text-ink-soft">
      Akun Anda sudah aktif. Silakan masuk menggunakan email dan kata sandi yang Anda daftarkan.
    </p>
    <a class="btn btn-primary mt-6 w-full" href="/login">Masuk ke akun Anda</a>
  {:else if !data.token}
    <span class="grid h-12 w-12 place-items-center rounded-xl bg-amber-soft text-amber">
      <Icon name="alert-triangle" size={24} />
    </span>
    <h1 class="mt-4 text-3xl">Tautan verifikasi tidak lengkap</h1>
    <p class="mt-3 leading-relaxed text-ink-soft">
      Alamat halaman ini tidak memuat token verifikasi. Buka kembali tautan dari email yang kami
      kirim, atau minta tautan baru dengan mendaftar ulang memakai email yang sama.
    </p>
    <div class="mt-6 flex flex-col gap-2.5 sm:flex-row">
      <a class="btn btn-primary flex-1" href="/register">Daftar ulang untuk tautan baru</a>
      <a class="btn btn-secondary flex-1" href="/login">Ke halaman masuk</a>
    </div>
  {:else if form?.linkDead}
    <span class="grid h-12 w-12 place-items-center rounded-xl bg-rust-soft text-rust">
      <Icon name="x-circle" size={24} />
    </span>
    <h1 class="mt-4 text-3xl">Tautan tidak dapat digunakan</h1>
    <p class="alert alert-error mt-4 text-sm" role="alert">{form.message}</p>
    <p class="mt-4 text-sm leading-relaxed text-ink-soft">
      Tautan verifikasi hanya berlaku 24 jam dan sekali pakai. Jika sudah kedaluwarsa atau pernah
      dipakai, daftar ulang dengan email yang sama untuk mendapatkan tautan baru —
      tautan lama otomatis dibatalkan. Jika akun Anda sudah terverifikasi, langsung saja masuk.
    </p>
    <div class="mt-6 flex flex-col gap-2.5 sm:flex-row">
      <a class="btn btn-primary flex-1" href="/register">Minta tautan baru</a>
      <a class="btn btn-secondary flex-1" href="/login">Ke halaman masuk</a>
    </div>
  {:else}
    <p class="eyebrow">Satu langkah lagi</p>
    <h1 class="mt-2 text-3xl">Verifikasi email Anda</h1>
    <p class="mt-2 text-sm leading-relaxed text-ink-soft">
      Masukkan kata sandi yang Anda buat saat mendaftar. Dengan begitu, orang lain yang mendaftar
      memakai email Anda tidak bisa mengaktifkan akunnya.
    </p>

    {#if form?.message}
      <div class="alert alert-error mt-5" role="alert">
        <p>{form.fields.password ?? form.message}</p>
      </div>
    {/if}

    <form
      method="POST"
      class="mt-6 grid gap-4"
      use:enhance={() => {
        submitting = true;
        return async ({ update }) => {
          // This page loads no data worth refreshing.
          await update({ reset: false, invalidateAll: false });
          submitting = false;
        };
      }}
    >
      <input type="hidden" name="token" value={data.token} />
      <div>
        <label class="label" for="password">Kata sandi</label>
        <input
          class="input"
          id="password"
          name="password"
          type="password"
          autocomplete="current-password"
          required
          maxlength="256"
          aria-invalid={form?.fields.password ? 'true' : undefined}
        />
      </div>
      <button class="btn btn-primary mt-1 w-full" type="submit" disabled={submitting}>
        {#if submitting}
          <Icon name="loader" size={17} class="animate-spin" /> Memverifikasi…
        {:else}
          Verifikasi email
        {/if}
      </button>
    </form>
    <p class="mt-5 text-sm text-ink-soft">
      Lupa kata sandinya, atau bukan Anda yang mendaftar?
      <a class="link font-semibold" href="/register">Daftar ulang</a> dengan kata sandi baru.
    </p>
  {/if}
</div>
