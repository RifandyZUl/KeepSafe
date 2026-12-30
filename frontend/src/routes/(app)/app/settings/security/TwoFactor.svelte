<script lang="ts">
  import { renderSVG } from 'uqr';
  import { invalidateAll } from '$app/navigation';
  import Icon from '#lib/components/Icon.svelte';
  import { api, failureMessage, type ApiFailure, type Outcome } from '#lib/api';

  let { enabled, onoutcome }: { enabled: boolean; onoutcome: (outcome: Outcome) => void } = $props();

  let password = $state('');
  let code = $state('');
  let setup = $state<{ secret: string; uri: string } | null>(null);
  let failure = $state<ApiFailure | null>(null);
  let busy = $state(false);

  const needsPassword = $derived(enabled || !setup);
  const needsCode = $derived(enabled || Boolean(setup));
  const fieldError = (field: string) => failure?.fields.find((f) => f.field === field)?.message;

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (busy) return;
    busy = true;
    failure = null;
    onoutcome({});
    const [path, body] = enabled
      ? ['disable', { password, code }]
      : setup
        ? ['enable', { code }]
        : ['setup', { password }];
    const result = await api<{ secret: string; uri: string }>('POST', `/auth/two-factor/${path}`, {
      body,
      redirectOn401: true
    });
    busy = false;
    code = '';
    if (!result.ok) {
      failure = result;
      onoutcome({ error: failureMessage(result) });
      return;
    }
    password = '';
    if (path === 'setup') {
      setup = result.data;
      return;
    }
    setup = null;
    onoutcome({
      notice:
        path === 'enable'
          ? 'Verifikasi dua langkah aktif. Sesi di perangkat lain telah dikeluarkan.'
          : 'Verifikasi dua langkah sudah dimatikan.'
    });
    await invalidateAll();
  }
</script>

<section class="card mt-5 p-5 sm:p-6" aria-labelledby="dua-langkah">
  <div class="flex items-start gap-3">
    <span class="grid h-10 w-10 shrink-0 place-items-center rounded-xl bg-brand-soft text-brand">
      <Icon name="shield" size={19} />
    </span>
    <div>
      <h2 id="dua-langkah" class="text-xl">Verifikasi dua langkah</h2>
      <p class="mt-1 text-sm text-ink-soft">
        {#if enabled}
          Aktif. Setiap kali masuk, Anda juga diminta kode dari aplikasi autentikator.
        {:else}
          Belum aktif. Dengan ini, orang yang tahu kata sandi Anda tetap tidak bisa masuk tanpa ponsel Anda.
        {/if}
      </p>
    </div>
  </div>

  <form class="mt-5 grid gap-4" novalidate onsubmit={submit}>
    {#if setup}
      <div class="grid gap-4 sm:grid-cols-[11rem_1fr] sm:items-center">
        <!-- SVG buatan uqr dari alamat ini saja, bukan masukan pengguna. -->
        <div class="w-44 rounded-xl bg-white p-2" role="img" aria-label="Kode QR untuk aplikasi autentikator">
          {@html renderSVG(setup.uri)}
        </div>
        <div class="min-w-0 text-sm leading-relaxed text-ink-soft">
          <p>
            Pindai kode ini dengan aplikasi autentikator, misalnya Google Authenticator atau aplikasi
            Kata Sandi di iPhone. Di ponsel yang sama, buka
            <a class="link font-semibold" href={setup.uri}>tautan ini</a>.
          </p>
          <p class="mt-2">Atau ketik kunci ini:</p>
          <p class="mt-1 break-all font-mono font-semibold text-ink">{setup.secret}</p>
        </div>
      </div>
    {/if}
    <div class="grid gap-4 sm:grid-cols-2">
      {#if needsPassword}
        <div>
          <label class="label" for="two-factor-password">Kata sandi saat ini</label>
          <input
            class="input"
            id="two-factor-password"
            type="password"
            autocomplete="current-password"
            required
            bind:value={password}
            aria-invalid={fieldError('password') ? 'true' : undefined}
            aria-describedby={fieldError('password') ? 'two-factor-password-error' : undefined}
          />
          {#if fieldError('password')}
            <p class="field-error" id="two-factor-password-error">{fieldError('password')}</p>
          {/if}
        </div>
      {/if}
      {#if needsCode}
        <div>
          <label class="label" for="two-factor-code">Kode 6 angka</label>
          <input
            class="input"
            id="two-factor-code"
            inputmode="numeric"
            autocomplete="one-time-code"
            maxlength="7"
            required
            bind:value={code}
            aria-invalid={fieldError('code') ? 'true' : undefined}
            aria-describedby={fieldError('code') ? 'two-factor-code-error' : undefined}
          />
          {#if fieldError('code')}
            <p class="field-error" id="two-factor-code-error">{fieldError('code')}</p>
          {/if}
        </div>
      {/if}
    </div>
    <div class="flex justify-end border-t border-line pt-4">
      <button class={enabled ? 'btn btn-danger-outline' : 'btn btn-primary'} type="submit" disabled={busy}>
        {#if busy}
          <Icon name="loader" size={17} class="animate-spin" /> Memproses…
        {:else if enabled}
          Matikan verifikasi dua langkah
        {:else if setup}
          Aktifkan
        {:else}
          Siapkan verifikasi dua langkah
        {/if}
      </button>
    </div>
  </form>
  <p class="mt-4 text-xs leading-relaxed text-ink-faint">
    Ponsel hilang? Pengelola KeepSafe bisa mematikan langkah kedua untuk akun Anda.
  </p>
</section>
