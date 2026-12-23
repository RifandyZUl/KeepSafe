<script lang="ts">
  import { invalidateAll } from '$app/navigation';
  import Icon from '#lib/components/Icon.svelte';
  import StatusBadge from '#lib/components/StatusBadge.svelte';
  import { api, failureMessage, type Outcome } from '#lib/api';
  import { formatDateOnly } from '#lib/format';
  import { WARRANTY_STATUS } from '#lib/labels';
  import type { DocumentDetailView, WarrantyView } from '#lib/types';

  interface Props {
    doc: DocumentDetailView;
    warranties: WarrantyView[];
    report: (outcome?: Outcome) => void;
  }

  let { doc, warranties, report }: Props = $props();

  let busy = $state<string | null>(null);

  const linked = $derived(doc.linked_warranties);
  const linkedIds = $derived(new Set(linked.map((w) => w.id)));
  const linkable = $derived(warranties.filter((w) => !linkedIds.has(w.id)));
  const warrantyItemId = $derived(
    Object.fromEntries(warranties.map((w) => [w.id, w.item_id])) as Record<string, string>
  );

  let linkPick = $state('');

  async function linkWarranty(event: SubmitEvent) {
    event.preventDefault();
    if (!linkPick) return;
    report();
    busy = 'link';
    const result = await api('POST', `/warranties/${linkPick}/documents`, {
      body: { document_id: doc.id },
      redirectOn401: true
    });
    busy = null;
    if (result.ok) {
      linkPick = '';
      report({ notice: 'Dokumen ditautkan ke garansi.' });
      await invalidateAll();
    } else {
      report({ error: failureMessage(result) });
    }
  }

  async function unlinkWarranty(warrantyId: string, label: string) {
    report();
    busy = `unlink:${warrantyId}`;
    const result = await api('DELETE', `/warranties/${warrantyId}/documents`, {
      body: { document_id: doc.id },
      redirectOn401: true
    });
    busy = null;
    if (result.ok) {
      report({ notice: `Tautan ke garansi ${label} dilepas. Dokumen dan garansinya tetap tersimpan.` });
      await invalidateAll();
    } else {
      report({ error: failureMessage(result) });
    }
  }

  function warrantyTitle(w: { provider: string | null; end_date: string | null }): string {
    const provider = w.provider || 'Garansi tanpa nama';
    return w.end_date ? `${provider} (berakhir ${formatDateOnly(w.end_date)})` : provider;
  }
</script>

<section class="card mt-6 p-5 sm:p-6" aria-labelledby="tautan-garansi">
  <h2 id="tautan-garansi" class="text-xl">Garansi terkait</h2>
  <p class="mt-1 text-sm text-ink-soft">
    Hubungkan dokumen ini ke garansi barang agar mudah ditemukan saat klaim.
  </p>

  {#if linked.length === 0}
    <p class="mt-4 rounded-lg border border-dashed border-line-strong p-4 text-sm text-ink-soft">
      Dokumen ini belum ditautkan ke garansi mana pun.
    </p>
  {:else}
    <ul class="mt-4 grid gap-2.5">
      {#each linked as w (w.id)}
        {@const winfo = WARRANTY_STATUS[w.status]}
        <li class="flex flex-col gap-2.5 rounded-lg border border-line bg-canvas p-3.5 sm:flex-row sm:items-center sm:justify-between">
          <div class="min-w-0">
            {#if warrantyItemId[w.id]}
              <a class="font-semibold hover:text-brand hover:underline" href="/app/items/{warrantyItemId[w.id]}">
                {warrantyTitle(w)}
              </a>
            {:else}
              <span class="font-semibold">{warrantyTitle(w)}</span>
            {/if}
            <div class="mt-1.5"><StatusBadge info={winfo} size="sm" /></div>
          </div>
          <button
            class="btn btn-danger-outline btn-sm shrink-0 self-start sm:self-center"
            type="button"
            onclick={() => unlinkWarranty(w.id, warrantyTitle(w))}
            disabled={busy === `unlink:${w.id}`}
          >
            {#if busy === `unlink:${w.id}`}
              <Icon name="loader" size={14} class="animate-spin" /> Melepas…
            {:else}
              Lepas tautan
            {/if}
          </button>
        </li>
      {/each}
    </ul>
  {/if}

  {#if linkable.length > 0}
    <form class="mt-5 grid gap-2.5 sm:grid-cols-[1fr_auto] sm:items-end" onsubmit={linkWarranty}>
      <div>
        <label class="label" for="link-warranty">Tautkan ke garansi</label>
        <select class="input" id="link-warranty" bind:value={linkPick}>
          <option value="">Pilih garansi…</option>
          {#each linkable as w (w.id)}
            <option value={w.id}>{w.item_name} — {warrantyTitle(w)}</option>
          {/each}
        </select>
      </div>
      <button class="btn btn-secondary" type="submit" disabled={!linkPick || busy === 'link'}>
        {#if busy === 'link'}
          <Icon name="loader" size={16} class="animate-spin" /> Menautkan…
        {:else}
          Tautkan
        {/if}
      </button>
    </form>
  {:else if linked.length === 0 && warranties.length === 0}
    <p class="mt-4 text-sm text-ink-faint">
      Anda belum memiliki garansi. Tambahkan garansi di halaman
      <a class="link" href="/app/items">barang</a> terlebih dahulu.
    </p>
  {:else if linkable.length === 0 && warranties.length > 0}
    <p class="mt-4 text-sm text-ink-faint">
      Semua garansi Anda sudah ditautkan ke dokumen ini.
    </p>
  {/if}
</section>
