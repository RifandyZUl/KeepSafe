<script lang="ts">
  import Icon from '#lib/components/Icon.svelte';
  import { enhance } from '$app/forms';
  import type { ActionData, PageData } from './$types';

  let { data, form }: { data: PageData; form: ActionData } = $props();
  let submitting = $state(false);

  const done = $derived(Boolean(form && 'done' in form && form.done));
  const message = $derived(form && 'message' in form ? form.message : '');
  const fields = $derived(form && 'fields' in form ? (form.fields as Record<string, string>) : {});
  const hasToken = $derived(Boolean(data.token));
</script>

<svelte:head>
  <title>Atur ulang kata sandi — KeepSafe</title>
  <meta name="robots" content="noindex, nofollow" />
</svelte:head>

<div class="card p-6 sm:p-8">
  {#if done}
    <span class="grid h-12 w-12 place-items-center rounded-xl bg-brand-soft text-brand">
      <Icon name="check-circle" size={24} />
    </span>
    <h1 class="mt-4 text-3xl">Kata sandi tersimpan</h1>
    <p class="mt-3 leading-relaxed text-ink-soft">
      Semua sesi lama telah dicabut untuk melindungi akun Anda. Silakan masuk dengan kata sandi
      baru.
    </p>
    <a class="btn btn-primary mt-6 w-full" href="/login">Masuk dengan kata sandi baru</a>
  {:else if !hasToken}
    <span class="grid h-12 w-12 place-items-center rounded-xl bg-amber-soft text-amber">
      <Icon name="alert-triangle" size={24} />
    </span>
    <h1 class="mt-4 text-3xl">Tautan atur ulang tidak lengkap</h1>
    <p class="mt-3 leading-relaxed text-ink-soft">
      Alamat halaman ini tidak memuat token atur ulang. Buka tautan terbaru dari email Anda, atau
      minta tautan baru.
    </p>
    <a class="btn btn-primary mt-6 w-full" href="/forgot-password">Minta tautan baru</a>
  {:else}
    <p class="eyebrow">Keamanan akun</p>
    <h1 class="mt-2 text-3xl">Buat kata sandi</h1>
    <p class="mt-2 text-sm leading-relaxed text-ink-soft">
      Setelah tersimpan, masuk dengan email Anda dan kata sandi ini. Jika sebelumnya sudah masuk,
      semua perangkat akan dikeluarkan.
    </p>

    {#if message}
      <div class="alert alert-error mt-5 space-y-1" role="alert">
        <p>{message}</p>
        {#if form && 'fields' in form && Object.keys(fields).length === 0}
          <p>
            <a class="font-semibold underline" href="/forgot-password">Minta tautan atur ulang baru</a>
          </p>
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
      <input type="hidden" name="token" value={data.token} />
      <div>
        <label class="label" for="new_password">Kata sandi baru</label>
        <input
          class="input"
          id="new_password"
          name="new_password"
          type="password"
          autocomplete="new-password"
          required
          minlength="15"
          maxlength="256"
          aria-invalid={fields.new_password ? 'true' : undefined}
          aria-describedby="new-password-hint new-password-error"
        />
        <p class="hint mt-1.5" id="new-password-hint">
          Minimal 15 karakter. Frasa sandi beberapa kata lebih mudah diingat dan lebih kuat.
        </p>
        {#if fields.new_password}
          <p class="field-error" id="new-password-error">{fields.new_password}</p>
        {/if}
      </div>
      <div>
        <label class="label" for="confirm_password">Ulangi kata sandi baru</label>
        <input
          class="input"
          id="confirm_password"
          name="confirm_password"
          type="password"
          autocomplete="new-password"
          required
          aria-invalid={fields.confirm_password ? 'true' : undefined}
          aria-describedby={fields.confirm_password ? 'confirm-error' : undefined}
        />
        {#if fields.confirm_password}
          <p class="field-error" id="confirm-error">{fields.confirm_password}</p>
        {/if}
      </div>
      <button class="btn btn-primary mt-1 w-full" type="submit" disabled={submitting}>
        {#if submitting}
          <Icon name="loader" size={17} class="animate-spin" /> Menyimpan…
        {:else}
          Simpan kata sandi baru
        {/if}
      </button>
    </form>
  {/if}
</div>
