<script lang="ts">
  import Icon from '#lib/components/Icon.svelte';
  import { enhance } from '$app/forms';
  import { TIMEZONES } from '#lib/labels';
  import type { ActionData, PageData } from './$types';

  let { data, form }: { data: PageData; form: ActionData } = $props();
  let submitting = $state(false);

  const sent = $derived(Boolean(form && 'sent' in form && form.sent));
  const message = $derived(form && 'message' in form ? form.message : '');
  const fields = $derived(form && 'fields' in form ? (form.fields as Record<string, string>) : {});
  // null, bukan '': string kosong menghapus isian yang diketik sebelum hidrasi.
  const emailValue = $derived(form && 'email' in form && form.email ? form.email : null);
  const timezoneValue = $derived(
    form && 'timezone' in form && form.timezone ? form.timezone : 'Asia/Jakarta'
  );
</script>

<svelte:head>
  <title>Daftar — KeepSafe</title>
  <meta name="robots" content="noindex, nofollow" />
</svelte:head>

{#if sent}
  <div class="card p-6 sm:p-8">
    <span class="grid h-12 w-12 place-items-center rounded-xl bg-brand-soft text-brand">
      <Icon name="check-circle" size={24} />
    </span>
    <h1 class="mt-4 text-3xl">Periksa kotak masuk Anda</h1>
    <p class="mt-3 leading-relaxed text-ink-soft">
      Jika <strong>{emailValue}</strong> dapat digunakan untuk pendaftaran, kami telah mengirim
      tautan verifikasi. Tautan berlaku selama 24 jam dan hanya dapat dipakai sekali.
    </p>
    <div class="alert alert-info mt-5 text-sm">
      <p>
        Tidak menemukan emailnya? Periksa folder spam atau promosi. Jika akun dengan email ini
        sudah terverifikasi sebelumnya, tidak ada email baru yang dikirim — silakan langsung
        <a class="font-semibold underline" href="/login">masuk</a> atau gunakan fitur lupa kata
        sandi.
      </p>
    </div>
    <p class="mt-5 text-sm text-ink-soft">
      Belum menerima apa pun setelah beberapa menit? Anda dapat
      <a class="link font-semibold" href="/register">mendaftar ulang</a> dengan email yang
      sama untuk meminta tautan baru. Tautan dan kata sandi yang lama tidak berlaku lagi.
    </p>
    <a href="/login" class="btn btn-primary mt-6 w-full">Lanjut ke halaman masuk</a>
  </div>
{:else if !data.canRegister}
  <div class="card p-6 sm:p-8">
    <p class="eyebrow">Buat akun</p>
    <h1 class="mt-2 text-3xl">Akun dibuat lewat undangan</h1>
    <p class="mt-3 leading-relaxed text-ink-soft">
      KeepSafe ini dipakai oleh pengelola dan orang terdekatnya. Minta tautan undangan kepada
      pengelola, lalu buka tautan itu untuk membuat kata sandi.
    </p>
    <a href="/login" class="btn btn-primary mt-6 w-full">Ke halaman masuk</a>
  </div>
{:else}
  <div class="card p-6 sm:p-8">
    <p class="eyebrow">Buat akun</p>
    <h1 class="mt-2 text-3xl">Mulai arsip pribadi Anda</h1>
    <p class="mt-2 text-sm text-ink-soft">
      Dengan mendaftar, Anda menyetujui
      <a class="link" href="/legal/terms">Ketentuan Penggunaan</a> dan
      <a class="link" href="/legal/privacy">Kebijakan Privasi</a>.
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
          aria-describedby="email-hint email-error"
        />
        <p class="hint mt-1.5" id="email-hint">Dipakai untuk verifikasi dan atur ulang kata sandi.</p>
        {#if fields.email}
          <p class="field-error" id="email-error">{fields.email}</p>
        {/if}
      </div>

      <div>
        <label class="label" for="password">Kata sandi</label>
        <input
          class="input"
          id="password"
          name="password"
          type="password"
          autocomplete="new-password"
          required
          minlength="15"
          maxlength="256"
          aria-invalid={fields.password ? 'true' : undefined}
          aria-describedby="password-hint password-error"
        />
        <p class="hint mt-1.5" id="password-hint">
          Minimal 15 karakter. Frasa sandi beberapa kata lebih mudah diingat dan lebih kuat.
          Hindari kata sandi umum atau pola berulang.
        </p>
        {#if fields.password}
          <p class="field-error" id="password-error">{fields.password}</p>
        {/if}
      </div>

      <div>
        <label class="label" for="confirm_password">Ulangi kata sandi</label>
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

      <div>
        <label class="label" for="timezone">Zona waktu</label>
        <select
          class="input"
          id="timezone"
          name="timezone"
          aria-describedby="timezone-hint"
          aria-invalid={fields.timezone ? 'true' : undefined}
        >
          {#each TIMEZONES as zone}
            <option value={zone.value} selected={zone.value === timezoneValue}>{zone.label}</option>
          {/each}
        </select>
        <p class="hint mt-1.5" id="timezone-hint">
          Dipakai untuk menentukan “hari ini” saat menghitung status garansi. Tanggal garansi
          tidak digeser oleh zona waktu.
        </p>
        {#if fields.timezone}
          <p class="field-error">{fields.timezone}</p>
        {/if}
      </div>

      <button class="btn btn-primary mt-1 w-full" type="submit" disabled={submitting}>
        {#if submitting}
          <Icon name="loader" size={17} class="animate-spin" /> Membuat akun…
        {:else}
          Daftar <Icon name="arrow-right" size={17} />
        {/if}
      </button>
    </form>

    <p class="mt-6 text-center text-sm text-ink-soft">
      Sudah punya akun? <a class="link font-semibold" href="/login">Masuk</a>
    </p>
  </div>
{/if}
