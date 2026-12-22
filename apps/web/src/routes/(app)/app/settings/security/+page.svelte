<script lang="ts">
  import { goto, invalidateAll } from '$app/navigation';
  import Icon from '$lib/components/Icon.svelte';
  import { api, failureMessage, type ApiFailure } from '$lib/api';
  import { formatDateTime } from '$lib/format';
  import type { PageData } from './$types';

  let { data }: { data: PageData } = $props();

  const tz = $derived(data.user.timezone);
  let notice = $state('');
  let errorText = $state('');
  let busy = $state<string | null>(null);

  // --------------------------------------------------------- change password
  let currentPassword = $state('');
  let newPassword = $state('');
  let confirmPassword = $state('');
  let pwFailure = $state<ApiFailure | null>(null);
  let pwLocal = $state<Record<string, string>>({});

  function pwField(field: string): string | undefined {
    if (pwLocal[field]) return pwLocal[field];
    return pwFailure?.fields.find((f) => f.field === field)?.message;
  }

  async function changePassword(event: SubmitEvent) {
    event.preventDefault();
    if (busy === 'password') return;
    notice = '';
    errorText = '';
    pwFailure = null;
    pwLocal = {};

    const local: Record<string, string> = {};
    if (!currentPassword) local.current_password = 'Masukkan kata sandi saat ini.';
    if (newPassword.length < 15) {
      local.new_password = 'Kata sandi baru minimal 15 karakter. Gunakan frasa yang mudah Anda ingat.';
    }
    if (newPassword !== confirmPassword) {
      local.confirm_password = 'Konfirmasi kata sandi baru tidak sama.';
    }
    if (Object.keys(local).length > 0) {
      pwLocal = local;
      return;
    }

    busy = 'password';
    const result = await api('POST', '/auth/password/change', {
      body: { current_password: currentPassword, new_password: newPassword },
      redirectOn401: true
    });
    busy = null;
    if (result.ok) {
      currentPassword = '';
      newPassword = '';
      confirmPassword = '';
      notice = 'Kata sandi berhasil diubah. Semua sesi di perangkat lain telah dikeluarkan.';
      await invalidateAll();
    } else {
      pwFailure = result;
      errorText = failureMessage(result);
    }
  }

  // ---------------------------------------------------------------- sessions
  async function revokeSession(sessionId: string, isCurrent: boolean) {
    notice = '';
    errorText = '';
    busy = `session:${sessionId}`;
    const result = await api('POST', '/auth/sessions/revoke', {
      body: { session_id: sessionId },
      redirectOn401: true
    });
    busy = null;
    if (result.ok) {
      if (isCurrent) {
        await goto('/login', { invalidateAll: true });
      } else {
        notice = 'Sesi berhasil dikeluarkan.';
        await invalidateAll();
      }
    } else {
      errorText = failureMessage(result);
    }
  }

  let confirmRevokeAll = $state(false);

  async function revokeAll() {
    notice = '';
    errorText = '';
    busy = 'all';
    const result = await api('POST', '/auth/sessions/revoke', {
      body: { all: true },
      redirectOn401: true
    });
    busy = null;
    if (result.ok) {
      await goto('/login', { invalidateAll: true });
    } else {
      confirmRevokeAll = false;
      errorText = failureMessage(result);
    }
  }
</script>

<svelte:head>
  <title>Keamanan akun — KeepSafe</title>
</svelte:head>

<header>
  <p class="eyebrow">Pengaturan</p>
  <h1 class="mt-2 text-3xl sm:text-4xl">Keamanan akun</h1>
  <p class="mt-2 max-w-2xl text-ink-soft">
    Kelola kata sandi dan perangkat yang masih masuk ke akun Anda.
  </p>
</header>

{#if notice}
  <div class="alert alert-success mt-5" role="status">{notice}</div>
{/if}
{#if errorText}
  <div class="alert alert-error mt-5" role="alert">{errorText}</div>
{/if}

<section class="card mt-6 p-5 sm:p-6" aria-labelledby="info-akun">
  <h2 id="info-akun" class="text-xl">Informasi akun</h2>
  <dl class="mt-4 grid gap-x-8 gap-y-3.5 text-sm sm:grid-cols-2">
    <div>
      <dt class="text-xs font-semibold uppercase tracking-wide text-ink-faint">Email</dt>
      <dd class="mt-1 break-all font-medium">{data.user.email}</dd>
    </div>
    <div>
      <dt class="text-xs font-semibold uppercase tracking-wide text-ink-faint">Status verifikasi</dt>
      <dd class="mt-1 font-medium">
        {#if data.user.email_verified_at}
          Terverifikasi {formatDateTime(data.user.email_verified_at, tz)}
        {:else}
          Belum terverifikasi
        {/if}
      </dd>
    </div>
    <div>
      <dt class="text-xs font-semibold uppercase tracking-wide text-ink-faint">Login terakhir</dt>
      <dd class="mt-1 font-medium">
        {data.user.last_login_at ? formatDateTime(data.user.last_login_at, tz) : 'Belum tercatat'}
      </dd>
    </div>
    <div>
      <dt class="text-xs font-semibold uppercase tracking-wide text-ink-faint">Zona waktu</dt>
      <dd class="mt-1 font-medium">{tz}</dd>
    </div>
  </dl>
  <p class="mt-3 text-xs leading-relaxed text-ink-faint">
    Zona waktu dipilih saat pendaftaran dan dipakai untuk menghitung “hari ini” pada status
    garansi. Tanggal garansi tidak pernah digeser oleh zona waktu.
  </p>
</section>

<!-- Change password -->
<section class="card mt-5 p-5 sm:p-6" aria-labelledby="ubah-sandi">
  <div class="flex items-start gap-3">
    <span class="grid h-10 w-10 shrink-0 place-items-center rounded-xl bg-forest-soft text-forest">
      <Icon name="key" size={19} />
    </span>
    <div>
      <h2 id="ubah-sandi" class="text-xl">Ubah kata sandi</h2>
      <p class="mt-1 text-sm text-ink-soft">
        Setelah kata sandi diubah, semua sesi di perangkat lain langsung dikeluarkan. Sesi di
        perangkat ini tetap aktif.
      </p>
    </div>
  </div>

  <form class="mt-5 grid gap-4" novalidate onsubmit={changePassword}>
    <div>
      <label class="label" for="current-password">Kata sandi saat ini</label>
      <input
        class="input"
        id="current-password"
        type="password"
        autocomplete="current-password"
        required
        bind:value={currentPassword}
        aria-invalid={pwField('current_password') ? 'true' : undefined}
        aria-describedby={pwField('current_password') ? 'current-password-error' : undefined}
      />
      {#if pwField('current_password')}
        <p class="field-error" id="current-password-error">{pwField('current_password')}</p>
      {/if}
    </div>
    <div class="grid gap-4 sm:grid-cols-2">
      <div>
        <label class="label" for="new-password">Kata sandi baru</label>
        <input
          class="input"
          id="new-password"
          type="password"
          autocomplete="new-password"
          required
          minlength="15"
          maxlength="256"
          bind:value={newPassword}
          aria-invalid={pwField('new_password') ? 'true' : undefined}
          aria-describedby="new-password-hint new-password-error"
        />
        <p class="hint mt-1.5" id="new-password-hint">
          Minimal 15 karakter. Frasa sandi beberapa kata lebih kuat dan mudah diingat.
        </p>
        {#if pwField('new_password')}
          <p class="field-error" id="new-password-error">{pwField('new_password')}</p>
        {/if}
      </div>
      <div>
        <label class="label" for="confirm-password">Ulangi kata sandi baru</label>
        <input
          class="input"
          id="confirm-password"
          type="password"
          autocomplete="new-password"
          required
          bind:value={confirmPassword}
          aria-invalid={pwField('confirm_password') ? 'true' : undefined}
          aria-describedby={pwField('confirm_password') ? 'confirm-password-error' : undefined}
        />
        {#if pwField('confirm_password')}
          <p class="field-error" id="confirm-password-error">{pwField('confirm_password')}</p>
        {/if}
      </div>
    </div>
    <div class="flex justify-end border-t border-line pt-4">
      <button class="btn btn-primary" type="submit" disabled={busy === 'password'}>
        {#if busy === 'password'}
          <Icon name="loader" size={17} class="animate-spin" /> Menyimpan…
        {:else}
          Simpan kata sandi baru
        {/if}
      </button>
    </div>
  </form>
</section>

<!-- Sessions -->
<section class="card mt-5 p-5 sm:p-6" aria-labelledby="sesi-aktif">
  <div class="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
    <div>
      <h2 id="sesi-aktif" class="text-xl">Sesi aktif</h2>
      <p class="mt-1 text-sm text-ink-soft">
        Perangkat yang saat ini masih masuk ke akun Anda. Cabut sesi yang tidak Anda kenali.
      </p>
    </div>
    {#if data.sessions.length > 0}
      <button
        class="btn btn-danger-outline btn-sm shrink-0 self-start"
        type="button"
        onclick={() => (confirmRevokeAll = true)}
        disabled={busy === 'all'}
      >
        Keluarkan semua sesi
      </button>
    {/if}
  </div>

  {#if confirmRevokeAll}
    <div class="alert alert-warn mt-4 text-sm" role="alertdialog" aria-labelledby="cabut-semua-judul">
      <h3 id="cabut-semua-judul" class="font-sans text-base font-bold">Keluarkan semua sesi?</h3>
      <p class="mt-1.5">
        Anda akan keluar dari semua perangkat, termasuk perangkat yang sedang Anda pakai sekarang.
        Anda perlu masuk kembali dengan email dan kata sandi.
      </p>
      <div class="mt-3 flex flex-wrap gap-2">
        <button class="btn btn-danger btn-sm" type="button" onclick={revokeAll} disabled={busy === 'all'}>
          {#if busy === 'all'}
            <Icon name="loader" size={14} class="animate-spin" /> Mengeluarkan…
          {:else}
            Ya, keluarkan semua
          {/if}
        </button>
        <button class="btn btn-secondary btn-sm" type="button" onclick={() => (confirmRevokeAll = false)}>
          Batal
        </button>
      </div>
    </div>
  {/if}

  <ul class="mt-4 grid gap-3">
    {#each data.sessions as session (session.id)}
      <li class="flex flex-col gap-3 rounded-xl border border-line bg-paper p-4 sm:flex-row sm:items-center sm:justify-between">
        <div class="min-w-0">
          <div class="flex flex-wrap items-center gap-2">
            <p class="font-semibold">
              {#if session.current}
                Perangkat ini
              {:else}
                Sesi lain
              {/if}
            </p>
            {#if session.current}
              <span
                class="inline-flex items-center gap-1 rounded-full border border-forest/25 bg-forest-soft px-2 py-0.5 text-[0.7rem] font-bold uppercase tracking-wide text-forest"
              >
                <Icon name="check" size={12} strokeWidth={2.4} /> Sesi saat ini
              </span>
            {/if}
          </div>
          <dl class="mt-1.5 flex flex-wrap gap-x-5 gap-y-1 text-xs text-ink-faint">
            <div class="flex gap-1">
              <dt>Masuk</dt>
              <dd class="font-medium text-ink-soft">{formatDateTime(session.created_at, tz)}</dd>
            </div>
            <div class="flex gap-1">
              <dt>Terakhir aktif</dt>
              <dd class="font-medium text-ink-soft">{formatDateTime(session.last_seen_at, tz)}</dd>
            </div>
            <div class="flex gap-1">
              <dt>Berlaku sampai</dt>
              <dd class="font-medium text-ink-soft">{formatDateTime(session.expires_at, tz)}</dd>
            </div>
          </dl>
        </div>
        <button
          class="btn btn-secondary btn-sm shrink-0 self-start sm:self-center"
          type="button"
          onclick={() => revokeSession(session.id, session.current)}
          disabled={busy === `session:${session.id}`}
          aria-label={session.current ? 'Keluarkan sesi saat ini' : 'Cabut sesi ini'}
        >
          {#if busy === `session:${session.id}`}
            <Icon name="loader" size={14} class="animate-spin" /> Memproses…
          {:else if session.current}
            Keluar dari perangkat ini
          {:else}
            Cabut sesi
          {/if}
        </button>
      </li>
    {/each}
  </ul>

  <p class="mt-4 text-xs leading-relaxed text-ink-faint">
    Sesi disimpan sebagai hash token di server dan berlaku terbatas. Tidak ada token sesi mentah
    yang ditampilkan di halaman ini atau disimpan di penyimpanan lokal peramban.
  </p>
</section>

<section class="card mt-5 border-dashed p-5 text-sm leading-relaxed text-ink-soft sm:p-6">
  <p class="flex items-start gap-2">
    <Icon name="info" size={17} class="mt-0.5 shrink-0 text-ink-faint" />
    <span>
      Butuh mengunduh seluruh data atau menghapus akun? Buka
      <a class="link font-semibold" href="/app/settings/privacy">Privasi &amp; data</a>. Keduanya
      meminta kata sandi ulang sebagai lapisan perlindungan tambahan.
    </span>
  </p>
</section>
