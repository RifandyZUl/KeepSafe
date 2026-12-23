<script lang="ts">
  import { invalidateAll } from '$app/navigation';
  import Icon from '#lib/components/Icon.svelte';
  import StatusBadge from '#lib/components/StatusBadge.svelte';
  import { api, failureMessage } from '#lib/api';
  import { formatDateOnly, formatDateTime, formatOffset } from '#lib/format';
  import { WARRANTY_STATUS, reminderStatusInfo } from '#lib/labels';
  import type { PageData } from './$types';

  let { data }: { data: PageData } = $props();

  let notice = $state('');
  let errorText = $state('');
  let busy = $state<string | null>(null);

  const reminders = $derived(data.reminders);
  const markAllTargets = $derived(
    reminders.filter((r) => r.status === 'delivered' && !r.read_at)
  );

  async function markRead(id: string) {
    errorText = '';
    notice = '';
    busy = id;
    const result = await api('POST', `/reminders/${id}/read`, {
      body: {},
      redirectOn401: true
    });
    busy = null;
    if (result.ok) {
      notice = 'Pengingat ditandai sudah dibaca.';
      await invalidateAll();
    } else {
      errorText = failureMessage(result);
    }
  }

  async function markAllRead() {
    if (markAllTargets.length === 0) return;
    errorText = '';
    notice = '';
    busy = 'all';
    let failed = 0;
    for (const reminder of markAllTargets) {
      const result = await api('POST', `/reminders/${reminder.id}/read`, {
        body: {},
        redirectOn401: true
      });
      if (!result.ok) failed += 1;
    }
    busy = null;
    if (failed > 0) {
      errorText = `${failed} pengingat gagal ditandai. Coba lagi beberapa saat lagi.`;
    } else {
      notice = 'Semua pengingat di daftar ini ditandai sudah dibaca.';
    }
    await invalidateAll();
  }
</script>

<svelte:head>
  <title>Pengingat — KeepSafe</title>
</svelte:head>

<header class="flex flex-col gap-4 sm:flex-row sm:items-end sm:justify-between">
  <div>
    <p class="eyebrow">Pengingat</p>
    <h1 class="mt-2 text-3xl sm:text-4xl">Kotak masuk pengingat</h1>
    <p class="mt-2 text-ink-soft">
      Pengingat garansi muncul di sini saat tanggalnya tiba: 30, 14, dan 7 hari sebelum masa
      garansi berakhir.
    </p>
  </div>
  {#if markAllTargets.length > 0}
    <button
      class="btn btn-secondary btn-sm shrink-0"
      type="button"
      onclick={markAllRead}
      disabled={busy === 'all'}
    >
      {#if busy === 'all'}
        <Icon name="loader" size={15} class="animate-spin" /> Menandai…
      {:else}
        <Icon name="check" size={15} /> Tandai semua sudah dibaca
      {/if}
    </button>
  {/if}
</header>

<div class="alert alert-warn mt-6 flex items-start gap-2.5 text-sm">
  <Icon name="info" size={18} class="mt-0.5 shrink-0" />
  <p>
    Pengingat KeepSafe hanya berupa notifikasi di dalam aplikasi ini — bukan email, SMS, atau
    push notification — dan tidak dijamin terkirim atau terbaca tepat waktu. Jangan
    mengandalkan KeepSafe sebagai satu-satunya pengingat untuk tenggat penting.
  </p>
</div>

{#if notice}
  <div class="alert alert-success mt-5" role="status">{notice}</div>
{/if}
{#if errorText}
  <div class="alert alert-error mt-5" role="alert">{errorText}</div>
{/if}

<nav class="mt-6 flex gap-2" aria-label="Filter pengingat">
  <a
    href="/app/reminders"
    class="btn btn-sm {data.filter === 'all' ? 'btn-primary' : 'btn-secondary'}"
    aria-current={data.filter === 'all' ? 'page' : undefined}
  >
    Semua
  </a>
  <a
    href="/app/reminders?filter=unread"
    class="btn btn-sm {data.filter === 'unread' ? 'btn-primary' : 'btn-secondary'}"
    aria-current={data.filter === 'unread' ? 'page' : undefined}
  >
    Belum dibaca
    {#if data.unreadCount > 0}
      <span
        class="grid min-w-5 place-items-center rounded-full px-1 text-[0.7rem] font-bold font-numeric {data.filter ===
        'unread'
          ? 'bg-canvas text-brand'
          : 'bg-amber-soft text-amber-strong'}"
      >
        {data.unreadCount}
      </span>
    {/if}
  </a>
</nav>

{#if reminders.length === 0}
  <div class="card mt-5 border-dashed p-8 text-center">
    <span class="mx-auto grid h-12 w-12 place-items-center rounded-xl bg-muted text-ink-soft">
      <Icon name="bell" size={23} />
    </span>
    {#if data.filter === 'unread'}
      <h2 class="mt-3 text-xl">Tidak ada pengingat yang belum dibaca</h2>
      <p class="mt-1.5 text-sm text-ink-soft">
        Semua pengingat yang sudah masuk ke kotak masuk telah ditandai selesai dibaca.
      </p>
      <a class="btn btn-secondary btn-sm mt-4" href="/app/reminders">Lihat semua pengingat</a>
    {:else}
      <h2 class="mt-3 text-xl">Belum ada pengingat</h2>
      <p class="mx-auto mt-1.5 max-w-md text-sm text-ink-soft">
        Pengingat dijadwalkan otomatis saat Anda menambahkan tanggal berakhir pada garansi.
        Jika tanggal berakhir tinggal 30 hari atau kurang, pengingat akan muncul di sini dalam
        hitungan menit setelah worker memprosesnya.
      </p>
      <a class="btn btn-primary btn-sm mt-4" href="/app/items">Buka daftar barang</a>
    {/if}
  </div>
{:else}
  <ul class="mt-5 grid gap-3">
    {#each reminders as reminder (reminder.id)}
      {@const rinfo = reminderStatusInfo(reminder.status)}
      {@const winfo = WARRANTY_STATUS[reminder.warranty_status]}
      {@const unread = reminder.status === 'delivered' && !reminder.read_at}
      <li
        class="card p-4 sm:p-5 {unread ? 'border-amber/50 bg-amber-soft/40' : ''}"
        aria-label={unread ? 'Pengingat belum dibaca' : undefined}
      >
        <div class="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
          <div class="min-w-0">
            <div class="flex flex-wrap items-center gap-2">
              <StatusBadge info={rinfo} size="sm" />
              {#if unread}
                <span class="text-xs font-bold uppercase tracking-wide text-amber">Baru</span>
              {/if}
            </div>
            <h2 class="mt-2 text-lg">
              <a class="hover:text-brand hover:underline" href="/app/items/{reminder.item_id}">
                {reminder.item_name}
              </a>
            </h2>
            <p class="mt-1 text-sm text-ink-soft">
              {reminder.warranty_provider || 'Garansi tanpa nama penyedia'}
              {#if reminder.warranty_end_date}
                · berakhir {formatDateOnly(reminder.warranty_end_date)}
              {/if}
            </p>
            <p class="mt-2 text-sm text-ink">
              {#if reminder.offset_days === 0}
                Masa garansi berakhir hari ini.
              {:else}
                Masa garansi berakhir dalam <strong class="font-numeric">{reminder.offset_days} hari</strong>
                lagi ({formatOffset(reminder.offset_days)}).
              {/if}
            </p>
            <dl class="mt-2.5 flex flex-wrap gap-x-5 gap-y-1 text-xs text-ink-faint">
              <div class="flex gap-1">
                <dt>Jadwal</dt>
                <dd class="font-medium text-ink-soft">{formatDateOnly(reminder.scheduled_for)}</dd>
              </div>
              {#if reminder.delivered_at}
                <div class="flex gap-1">
                  <dt>Masuk kotak masuk</dt>
                  <dd class="font-medium text-ink-soft">
                    {formatDateTime(reminder.delivered_at, data.user.timezone)}
                  </dd>
                </div>
              {/if}
              {#if reminder.read_at}
                <div class="flex gap-1">
                  <dt>Dibaca</dt>
                  <dd class="font-medium text-ink-soft">
                    {formatDateTime(reminder.read_at, data.user.timezone)}
                  </dd>
                </div>
              {/if}
            </dl>
            <div class="mt-2.5 flex flex-wrap items-center gap-2 text-xs text-ink-soft">
              <span>Status garansi saat ini:</span>
              <StatusBadge info={winfo} size="sm" />
            </div>
            {#if reminder.status === 'cancelled'}
              <p class="mt-2 text-xs text-ink-faint">
                Dibatalkan karena tanggal berakhir garansi berubah, garansi dihapus, atau tanggal
                berakhir dikosongkan.
              </p>
            {/if}
          </div>
          <div class="flex shrink-0 flex-wrap gap-2">
            {#if unread}
              <button
                class="btn btn-primary btn-sm"
                type="button"
                onclick={() => markRead(reminder.id)}
                disabled={busy === reminder.id}
                aria-label="Tandai sudah dibaca: pengingat untuk {reminder.item_name}"
              >
                {#if busy === reminder.id}
                  <Icon name="loader" size={14} class="animate-spin" /> Menandai…
                {:else}
                  <Icon name="check" size={14} /> Tandai sudah dibaca
                {/if}
              </button>
            {/if}
            <a class="btn btn-secondary btn-sm" href="/app/items/{reminder.item_id}">
              Buka barang
            </a>
          </div>
        </div>
      </li>
    {/each}
  </ul>
{/if}
