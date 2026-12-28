<script lang="ts">
  import Icon from '#lib/components/Icon.svelte';
  import { formatDateOnly, formatDaysRemaining, formatPrice } from '#lib/format';
  import { WARRANTY_STATUS, type Tone } from '#lib/labels';
  import type { DocumentView, ItemView, WarrantyView } from '#lib/types';
  import { mainWarranty } from './archive-card';

  interface Props {
    item: ItemView;
    warranties: WarrantyView[];
    documents: DocumentView[];
  }

  let { item, warranties, documents }: Props = $props();

  const SHOWN_DOCUMENTS = 4;
  const STAGES = [
    { days: 30, label: '30 hari' },
    { days: 14, label: '14 hari' },
    { days: 7, label: '7 hari' },
    { days: 0, label: 'Berakhir' }
  ];
  const STAMP: Record<Tone, string> = {
    brand: 'border-brand/50 text-brand',
    amber: 'border-amber/60 text-amber-strong',
    rust: 'border-rust/50 text-rust-strong',
    muted: 'border-line-strong text-ink-soft',
    sky: 'border-sky-ink/50 text-sky-strong'
  };

  const warranty = $derived(mainWarranty(warranties));
  const status = $derived(warranty && WARRANTY_STATUS[warranty.status]);
  const daysLeft = $derived(warranty?.days_remaining ?? null);
</script>

<!-- Tampilannya sama dengan contoh kartu di beranda. -->
<section class="relative mx-auto w-full max-w-md" aria-label="Kartu arsip">
  <div
    class="absolute -right-2 bottom-8 left-1/3 top-4 hidden rotate-[5deg] rounded-2xl border border-line bg-muted shadow-card sm:block"
    aria-hidden="true"
  ></div>
  <div
    class="absolute -left-1 bottom-0 right-2/5 top-16 hidden -rotate-[4deg] rounded-2xl border border-line bg-muted shadow-card sm:block"
    aria-hidden="true"
  ></div>
  <article class="relative rotate-[-1.2deg] rounded-2xl border border-line bg-card p-5 shadow-lift sm:p-7">
    <div class="border-b border-dashed border-line-strong pb-4">
      <div class="flex items-center justify-between gap-4">
        <p class="font-sans text-[0.68rem] font-bold uppercase tracking-[0.16em] text-ink-faint">Kartu arsip</p>
        {#if status}
          <span
            class="inline-flex shrink-0 rotate-[2deg] items-center gap-1.5 rounded-md border-2 px-2.5 py-1 text-[0.7rem] font-bold uppercase tracking-wider {STAMP[
              status.tone
            ]}"
            title={status.description}
          >
            <Icon name={status.icon} size={14} strokeWidth={2.1} />
            {status.label}
          </span>
        {/if}
      </div>
      <h2 class="mt-1.5 break-words text-2xl">{item.name}</h2>
    </div>

    <dl class="mt-4 grid grid-cols-[auto_1fr] gap-x-5 gap-y-2.5 text-sm">
      <dt class="text-ink-faint">Dibeli</dt>
      <dd class="font-medium font-numeric">
        {item.purchased_on ? formatDateOnly(item.purchased_on) : 'Belum dicatat'}
      </dd>
      <dt class="text-ink-faint">Toko</dt>
      <dd class="min-w-0 break-words font-medium">{item.merchant || 'Belum dicatat'}</dd>
      <dt class="text-ink-faint">Harga</dt>
      <dd class="font-medium font-numeric">
        {item.price ? formatPrice(item.price, item.currency) : 'Belum dicatat'}
      </dd>
      <dt class="text-ink-faint">Garansi s.d.</dt>
      <dd class="font-medium font-numeric">
        {#if !warranty}
          Belum dicatat
        {:else if warranty.end_date}
          {formatDateOnly(warranty.end_date)} · {formatDaysRemaining(daysLeft).toLowerCase()}
        {:else}
          {formatDaysRemaining(null)}
        {/if}
        {#if warranties.length > 1}
          <a href="#garansi-judul" class="link ml-1">+{warranties.length - 1} garansi lain</a>
        {/if}
      </dd>
      <dt class="text-ink-faint">Dokumen</dt>
      <dd class="flex min-w-0 flex-wrap items-center gap-1.5 font-medium">
        {#each documents.slice(0, SHOWN_DOCUMENTS) as doc (doc.id)}
          <a
            href="/app/documents/{doc.id}"
            class="inline-flex min-h-6 max-w-full items-center gap-1 rounded-md border border-line bg-canvas px-2 py-0.5 text-xs hover:border-brand hover:text-brand"
          >
            <Icon name="file-text" size={13} /> <span class="truncate">{doc.title}</span>
          </a>
        {:else}
          Belum ada
        {/each}
        {#if documents.length > SHOWN_DOCUMENTS}
          <a href="#dokumen-barang" class="link text-xs">+{documents.length - SHOWN_DOCUMENTS} lainnya</a>
        {/if}
      </dd>
      {#if item.description}
        <dt class="text-ink-faint">Deskripsi</dt>
        <dd class="min-w-0 whitespace-pre-line break-words text-ink-soft">{item.description}</dd>
      {/if}
    </dl>

    {#if daysLeft !== null}
      <div class="rule-dashed mt-5 pt-4">
        <h3 class="font-sans text-[0.68rem] font-bold uppercase tracking-[0.16em] text-ink-faint">
          Jadwal pengingat
        </h3>
        <ol class="mt-3 flex justify-between text-center text-[0.72rem] text-ink-soft">
          {#each STAGES as stage, index (stage.days)}
            {@const reached = daysLeft <= stage.days}
            <li class="relative flex flex-1 flex-col items-center gap-1">
              {#if index < STAGES.length - 1}
                <span class="absolute left-[calc(50%+1.4rem)] top-[0.3rem] h-px w-[calc(100%-2.8rem)] bg-line-strong" aria-hidden="true"></span>
              {/if}
              <span
                class="relative h-2.5 w-2.5 rounded-full border-2 {stage.days === 0 ? 'border-rust' : 'border-amber'} {reached
                  ? stage.days === 0
                    ? 'bg-rust'
                    : 'bg-amber'
                  : 'bg-card'}"
                aria-hidden="true"
              ></span>
              <span class="font-semibold font-numeric">{stage.label}</span>
              {#if reached}<span>{stage.days === daysLeft ? 'hari ini' : 'lewat'}</span>{/if}
            </li>
          {/each}
        </ol>
      </div>
    {/if}
  </article>
</section>
