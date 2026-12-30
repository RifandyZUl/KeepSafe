<script lang="ts">
  import Icon from '#lib/components/Icon.svelte';
  import { enhance } from '$app/forms';
  import type { ActionData } from './$types';

  let { form }: { form: ActionData } = $props();
  let submitting = $state(false);

  const sent = $derived(Boolean(form && 'sent' in form && form.sent));
  const message = $derived(form && 'message' in form ? form.message : '');
  const fields = $derived(form && 'fields' in form ? (form.fields as Record<string, string>) : {});
  // null, bukan '': string kosong menghapus isian yang diketik sebelum hidrasi.
  const emailValue = $derived(form && 'email' in form && form.email ? form.email : null);
</script>

<svelte:head>
  <title>Lupa kata sandi — KeepSafe</title>
  <meta name="robots" content="noindex, nofollow" />
</svelte:head>

<div class="card p-6 sm:p-8">
  {#if sent}
    <span class="grid h-12 w-12 place-items-center rounded-xl bg-brand-soft text-brand">
      <Icon name="check-circle" size={24} />
    </span>
    <h1 class="mt-4 text-3xl">Periksa email Anda</h1>
    <p class="mt-3 leading-relaxed text-ink-soft">{message}</p>
    <p class="mt-3 text-sm leading-relaxed text-ink-soft">
      Tautan atur ulang berlaku 30 menit dan hanya sekali pakai. Demi keamanan, pesan ini sama
      untuk semua alamat email — kami tidak memberi tahu apakah sebuah email terdaftar.
    </p>
    <a class="btn btn-secondary mt-6 w-full" href="/login">Kembali ke halaman masuk</a>
  {:else}
    <p class="eyebrow">Pemulihan akun</p>
    <h1 class="mt-2 text-3xl">Lupa kata sandi?</h1>
    <p class="mt-2 text-sm leading-relaxed text-ink-soft">
      Masukkan email akun Anda. Jika terdaftar dan terverifikasi, kami akan mengirim tautan untuk
      membuat kata sandi baru.
    </p>

    {#if message}
      <div class="alert alert-error mt-5" role="alert">{message}</div>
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
      <button class="btn btn-primary w-full" type="submit" disabled={submitting}>
        {#if submitting}
          <Icon name="loader" size={17} class="animate-spin" /> Mengirim…
        {:else}
          Kirim tautan atur ulang
        {/if}
      </button>
    </form>

    <p class="mt-6 text-center text-sm text-ink-soft">
      Email tidak datang? Pengelola juga bisa membuatkan tautannya.<br />
      Ingat kata sandi Anda? <a class="link font-semibold" href="/login">Masuk</a>
    </p>
  {/if}
</div>
