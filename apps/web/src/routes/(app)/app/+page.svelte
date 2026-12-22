<script lang="ts">
  import Icon from '$lib/components/Icon.svelte';
  import StatusBadge from '$lib/components/StatusBadge.svelte';
  import { formatBytes, formatDateOnly, formatDaysRemaining } from '$lib/format';
  import { WARRANTY_STATUS } from '$lib/labels';
  import type { PageData } from './$types';

  let { data }: { data: PageData } = $props();

  const d = $derived(data.dashboard);
  const usedPercent = $derived(
    d.storage_quota_bytes > 0
      ? Math.min(100, Math.round((d.storage_used_bytes / d.storage_quota_bytes) * 100))
      : 0
  );
  const isEmpty = $derived(d.total_items === 0 && d.available_documents === 0);
</script>

<svelte:head>
  <title>Dasbor — KeepSafe</title>
</svelte:head>

<header class="flex flex-col gap-4 sm:flex-row sm:items-end sm:justify-between">
  <div>
    <p class="eyebrow">Dasbor</p>
    <h1 class="mt-2 text-3xl sm:text-4xl">Ringkasan arsip Anda</h1>
    <p class="mt-2 text-ink-soft">
      Halo, <span class="font-semibold text-ink">{data.user.email}</span>. Berikut keadaan arsip
      Anda hari ini.
    </p>
  </div>
  <div class="flex flex-wrap gap-2">
    <a href="/app/items/new" class="btn btn-primary btn-sm">
      <Icon name="plus" size={16} /> Tambah barang
    </a>
    <a href="/app/documents#unggah" class="btn btn-secondary btn-sm">
      <Icon name="upload" size={16} /> Unggah dokumen
    </a>
  </div>
</header>

{#if isEmpty}
  <section class="card mt-8 p-6 sm:p-8">
    <span class="grid h-12 w-12 place-items-center rounded-xl bg-forest-soft text-forest">
      <Icon name="archive" size={24} />
    </span>
    <h2 class="mt-4 text-2xl">Arsip Anda masih kosong</h2>
    <p class="mt-2 max-w-xl text-ink-soft">
      Mulai dari satu barang yang garansinya paling dekat berakhir. Setelah mencatat barang, Anda
      bisa menambahkan garansi dan mengunggah nota atau kartu garantinya.
    </p>
    <ol class="mt-6 grid gap-3 sm:grid-cols-3">
      <li class="card-flat p-4">
        <p class="font-display text-2xl italic text-line-strong">01</p>
        <p class="mt-1 font-semibold">Catat barang</p>
        <p class="mt-1 text-sm text-ink-soft">Nama, tanggal beli, harga, dan toko.</p>
        <a href="/app/items/new" class="link mt-3 inline-block text-sm font-semibold">Tambah barang</a>
      </li>
      <li class="card-flat p-4">
        <p class="font-display text-2xl italic text-line-strong">02</p>
        <p class="mt-1 font-semibold">Unggah bukti</p>
        <p class="mt-1 text-sm text-ink-soft">Nota atau kartu garansi dalam PDF/JPEG/PNG.</p>
        <a href="/app/documents#unggah" class="link mt-3 inline-block text-sm font-semibold">Unggah dokumen</a>
      </li>
      <li class="card-flat p-4">
        <p class="font-display text-2xl italic text-line-strong">03</p>
        <p class="mt-1 font-semibold">Atur garansi</p>
        <p class="mt-1 text-sm text-ink-soft">Isi tanggal berakhir agar status dan pengingat dihitung.</p>
        <span class="mt-3 inline-block text-sm text-ink-faint">Lewat halaman barang</span>
      </li>
    </ol>
  </section>
{:else}
  <section aria-label="Statistik arsip" class="mt-8 grid grid-cols-2 gap-3 sm:gap-4 lg:grid-cols-4">
    <a href="/app/items" class="card group p-4 transition hover:-translate-y-0.5 hover:shadow-lift sm:p-5">
      <div class="flex items-center justify-between">
        <span class="grid h-9 w-9 place-items-center rounded-lg bg-paper-deep text-ink-soft">
          <Icon name="box" size={18} />
        </span>
        <Icon name="chevron-right" size={16} class="text-ink-faint transition group-hover:translate-x-0.5" />
      </div>
      <p class="mt-4 font-display text-4xl font-numeric">{d.total_items}</p>
      <p class="mt-1 text-sm font-medium text-ink-soft">Barang tercatat</p>
    </a>
    <a href="/app/documents" class="card group p-4 transition hover:-translate-y-0.5 hover:shadow-lift sm:p-5">
      <div class="flex items-center justify-between">
        <span class="grid h-9 w-9 place-items-center rounded-lg bg-forest-soft text-forest">
          <Icon name="file-text" size={18} />
        </span>
        <Icon name="chevron-right" size={16} class="text-ink-faint transition group-hover:translate-x-0.5" />
      </div>
      <p class="mt-4 font-display text-4xl font-numeric">{d.available_documents}</p>
      <p class="mt-1 text-sm font-medium text-ink-soft">Dokumen tersedia</p>
    </a>
    <div class="card p-4 sm:p-5">
      <div class="flex items-center justify-between">
        <span class="grid h-9 w-9 place-items-center rounded-lg bg-forest-soft text-forest">
          <Icon name="shield-check" size={18} />
        </span>
      </div>
      <p class="mt-4 font-display text-4xl font-numeric">{d.active_warranties}</p>
      <p class="mt-1 text-sm font-medium text-ink-soft">Garansi aktif</p>
    </div>
    <div class="card p-4 sm:p-5">
      <div class="flex items-center justify-between">
        <span class="grid h-9 w-9 place-items-center rounded-lg bg-amber-soft text-amber">
          <Icon name="clock" size={18} />
        </span>
      </div>
      <p class="mt-4 font-display text-4xl font-numeric">{d.expiring_soon_warranties}</p>
      <p class="mt-1 text-sm font-medium text-ink-soft">
        Segera berakhir <span class="block text-xs font-normal text-ink-faint">≤ 30 hari · {d.expired_warranties} kedaluwarsa</span>
      </p>
    </div>
  </section>

  <div class="mt-5 grid gap-5 lg:grid-cols-[1.45fr_1fr]">
    <section class="card p-5 sm:p-6" aria-labelledby="mendatang">
      <div class="flex items-start justify-between gap-3">
        <div>
          <h2 id="mendatang" class="text-xl">Garansi mendatang</h2>
          <p class="mt-1 text-sm text-ink-soft">Diurutkan dari tanggal berakhir terdekat.</p>
        </div>
        <a href="/app/items" class="link text-sm font-semibold whitespace-nowrap">Semua barang</a>
      </div>

      {#if d.upcoming.length === 0}
        <div class="mt-5 rounded-lg border border-dashed border-line-strong p-5 text-sm text-ink-soft">
          Belum ada garansi dengan tanggal berakhir. Buka halaman barang lalu tambahkan garansi
          beserta tanggal berakhirnya agar status dan pengingat bisa dihitung.
        </div>
      {:else}
        <ul class="mt-4 divide-y divide-line">
          {#each d.upcoming as w (w.warranty_id)}
            {@const info = WARRANTY_STATUS[w.status]}
            <li class="flex flex-col gap-2 py-3.5 sm:flex-row sm:items-center sm:justify-between">
              <div class="min-w-0">
                <a href="/app/items/{w.item_id}" class="font-semibold hover:text-forest hover:underline">
                  {w.item_name}
                </a>
                <p class="text-sm text-ink-soft">
                  {w.provider || 'Penyedia garansi tidak dicatat'} · berakhir {formatDateOnly(w.end_date)}
                </p>
              </div>
              <div class="flex items-center gap-2 sm:flex-col sm:items-end sm:gap-1">
                <StatusBadge info={info} size="sm" />
                <span class="text-xs text-ink-faint">{formatDaysRemaining(w.days_remaining)}</span>
              </div>
            </li>
          {/each}
        </ul>
      {/if}
    </section>

    <div class="grid content-start gap-5">
      <section class="card p-5 sm:p-6" aria-labelledby="penyimpanan">
        <div class="flex items-center justify-between">
          <h2 id="penyimpanan" class="text-xl">Penyimpanan</h2>
          <span class="text-sm font-semibold font-numeric text-ink-soft">{usedPercent}%</span>
        </div>
        <div
          class="mt-4 h-2.5 w-full overflow-hidden rounded-full bg-paper-deep"
          role="progressbar"
          aria-label="Pemakaian kuota penyimpanan"
          aria-valuemin="0"
          aria-valuemax="100"
          aria-valuenow={usedPercent}
        >
          <div class="h-full rounded-full bg-forest" style:width="{usedPercent}%"></div>
        </div>
        <p class="mt-2.5 text-sm text-ink-soft">
          <span class="font-semibold text-ink">{formatBytes(d.storage_used_bytes)}</span> terpakai dari
          kuota {formatBytes(d.storage_quota_bytes)}
        </p>
        <p class="mt-2 text-xs leading-relaxed text-ink-faint">
          Kuota menghitung berkas yang sedang dipindai dan tersedia. Berkas yang ditolak tidak
          memakai kuota.
        </p>
      </section>

      <section class="card p-5 sm:p-6" aria-labelledby="pengingat-ringkas">
        <div class="flex items-center justify-between gap-3">
          <div>
            <h2 id="pengingat-ringkas" class="text-xl">Pengingat</h2>
            <p class="mt-1 text-sm text-ink-soft">Pengingat garansi di kotak masuk aplikasi.</p>
          </div>
          <span
            class="grid h-11 min-w-11 place-items-center rounded-xl px-2 font-display text-2xl font-numeric {d.unread_reminders >
            0
              ? 'bg-amber-soft text-[#6a3c0d]'
              : 'bg-paper-deep text-ink-soft'}"
          >
            {d.unread_reminders}
          </span>
        </div>
        <p class="mt-3 text-sm text-ink-soft">
          {#if d.unread_reminders > 0}
            pengingat belum dibaca.
          {:else}
            Tidak ada pengingat yang belum dibaca.
          {/if}
        </p>
        <a href="/app/reminders" class="btn btn-secondary btn-sm mt-4 w-full">
          Buka kotak masuk <Icon name="arrow-right" size={15} />
        </a>
        <p class="mt-3 text-xs leading-relaxed text-ink-faint">
          Pengingat bukan notifikasi yang dijamin terkirim ke perangkat Anda.
        </p>
      </section>
    </div>
  </div>
{/if}
