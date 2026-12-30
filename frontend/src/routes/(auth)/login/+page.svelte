<script lang="ts">
  import Icon from '#lib/components/Icon.svelte';
  import { enhance } from '$app/forms';
  import type { ActionData, PageData } from './$types';

  let { data, form }: { data: PageData; form: ActionData } = $props();
  let submitting = $state(false);

  const deleted = $derived(data.deleted);
  const message = $derived(form && 'message' in form ? form.message : '');
  const code = $derived(form && 'code' in form ? form.code : '');
  const asksCode = $derived(code.startsWith('totp_'));
  const fields = $derived(form && 'fields' in form ? (form.fields as Record<string, string>) : {});
  // null, bukan '': string kosong menghapus isian yang diketik sebelum hidrasi.
  const emailValue = $derived(form && 'email' in form && form.email ? form.email : (data.demo?.email ?? null));
  const nextValue = $derived(form && 'next' in form && form.next ? form.next : data.next);
</script>

<svelte:head>
  <title>Masuk — KeepSafe</title>
  <meta name="robots" content="noindex, nofollow" />
</svelte:head>

<div class="card p-6 sm:p-8">
  <p class="eyebrow">Selamat datang kembali</p>
  <h1 class="mt-2 text-3xl">Masuk ke arsip Anda</h1>
  <p class="mt-2 text-sm text-ink-soft">Gunakan email dan kata sandi yang Anda daftarkan.</p>

  {#if deleted}
    <div class="alert alert-success mt-5" role="status">
      Akun Anda telah dihapus dan seluruh sesi telah diakhiri. Terima kasih telah menggunakan KeepSafe.
    </div>
  {/if}

  {#if data.demo}
    <div class="alert alert-info mt-5" role="note">
      Ini demo dengan data contoh yang hanya bisa dilihat. Akun demo sudah terisi, tinggal tekan
      <strong>Masuk</strong>.
    </div>
  {/if}

  {#if message}
    <div class={['alert mt-5', code === 'totp_required' ? 'alert-info' : 'alert-error']} role="alert">
      {message}
      {#if code === 'email_not_verified'}
        <span class="mt-1 block">
          {#if data.canRegister}
            Belum menerima tautan verifikasi? Daftar ulang dengan email dan kata sandi yang sama untuk
            mendapatkan tautan baru di <a class="font-semibold underline" href="/register">halaman pendaftaran</a>.
          {:else}
            Minta tautan undangan baru kepada pengelola.
          {/if}
        </span>
      {/if}
      {#if code === 'rate_limited'}
        <span class="mt-1 block">Tunggu beberapa saat sebelum mencoba lagi.</span>
      {/if}
    </div>
  {/if}

  <form
    method="POST"
    class="mt-6 grid gap-4"
    novalidate
    use:enhance={() => {
      submitting = true;
      return async ({ update }) => {
        await update({ reset: false });
        submitting = false;
      };
    }}
  >
    <input type="hidden" name="next" value={nextValue} />
    <div>
      <label class="label" for="email">Email</label>
      <input
        class="input"
        id="email"
        name="email"
        type="email"
        autocomplete="email"
        inputmode="email"
        required
        value={emailValue}
        aria-invalid={fields.email ? 'true' : undefined}
        aria-describedby={fields.email ? 'email-error' : undefined}
      />
      {#if fields.email}
        <p class="field-error" id="email-error">{fields.email}</p>
      {/if}
    </div>
    <div>
      <div class="flex items-baseline justify-between gap-2">
        <label class="label" for="password">Kata sandi</label>
        <a class="text-sm link" href="/forgot-password">Lupa kata sandi?</a>
      </div>
      <input
        class="input"
        id="password"
        name="password"
        type="password"
        autocomplete="current-password"
        required
        value={data.demo?.password ?? null}
        aria-invalid={fields.password ? 'true' : undefined}
        aria-describedby={fields.password ? 'password-error' : undefined}
      />
      {#if fields.password}
        <p class="field-error" id="password-error">{fields.password}</p>
      {/if}
    </div>
    {#if asksCode}
      <div>
        <label class="label" for="code">Kode 6 angka</label>
        <!-- svelte-ignore a11y_autofocus -->
        <input
          class="input"
          id="code"
          name="code"
          inputmode="numeric"
          autocomplete="one-time-code"
          maxlength="7"
          required
          autofocus
          aria-describedby="code-hint"
        />
        <p class="hint mt-1.5" id="code-hint">Buka aplikasi autentikator di ponsel Anda.</p>
      </div>
    {/if}
    <button class="btn btn-primary mt-1 w-full" type="submit" disabled={submitting}>
      {#if submitting}
        <Icon name="loader" size={17} class="animate-spin" /> Memeriksa…
      {:else}
        Masuk <Icon name="arrow-right" size={17} />
      {/if}
    </button>
  </form>

  <p class="mt-6 text-center text-sm text-ink-soft">
    {#if data.canRegister}
      Belum punya akun? <a class="link font-semibold" href="/register">Daftar sekarang</a>
    {:else}
      Belum punya akun? Minta tautan undangan kepada pengelola.
    {/if}
  </p>
</div>
