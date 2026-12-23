<script lang="ts">
  import { untrack } from 'svelte';
  import { invalidateAll } from '$app/navigation';
  import Icon from '#lib/components/Icon.svelte';
  import { api, failureMessage, fieldErrors, type Outcome } from '#lib/api';
  import { CATEGORY_LABELS } from '#lib/labels';
  import type { DocumentView, ItemView } from '#lib/types';

  interface Props {
    doc: DocumentView;
    items: ItemView[];
    report: (outcome?: Outcome) => void;
    onclose: () => void;
  }

  let { doc, items, report, onclose }: Props = $props();

  const categories = Object.keys(CATEGORY_LABELS);

  // Nilai awal saja: penyegaran data tidak boleh menimpa isian pengguna.
  let form = $state(
    untrack(() => ({
      title: doc.title,
      category: categories.includes(doc.category) ? doc.category : 'receipt',
      notes: doc.notes ?? '',
      item_id: doc.item_id ?? ''
    }))
  );
  let errors = $state<Record<string, string>>({});
  let saving = $state(false);

  async function save(event: SubmitEvent) {
    event.preventDefault();
    report();
    errors = {};
    saving = true;
    const result = await api('PATCH', `/documents/${doc.id}`, {
      body: {
        title: form.title.trim(),
        category: form.category,
        notes: form.notes.trim() || null,
        item_id: form.item_id || null
      },
      redirectOn401: true
    });
    saving = false;
    if (result.ok) {
      report({ notice: 'Informasi dokumen diperbarui.' });
      await invalidateAll();
      onclose();
    } else {
      errors = fieldErrors(result);
      report({ error: failureMessage(result) });
    }
  }
</script>

<form class="card mt-6 grid gap-5 p-5 sm:p-7" novalidate onsubmit={save}>
  <h2 class="text-xl">Ubah informasi dokumen</h2>
  <div>
    <label class="label" for="edit-title">Judul dokumen <span class="text-rust" aria-hidden="true">*</span></label>
    <input
      class="input"
      id="edit-title"
      required
      maxlength="200"
      bind:value={form.title}
      aria-invalid={errors.title ? 'true' : undefined}
    />
    {#if errors.title}<p class="field-error">{errors.title}</p>{/if}
  </div>
  <div class="grid gap-5 sm:grid-cols-2">
    <div>
      <label class="label" for="edit-category">Kategori</label>
      <select class="input" id="edit-category" bind:value={form.category}>
        {#each categories as value}
          <option {value}>{CATEGORY_LABELS[value as keyof typeof CATEGORY_LABELS] ?? value}</option>
        {/each}
      </select>
      {#if errors.category}<p class="field-error">{errors.category}</p>{/if}
    </div>
    <div>
      <label class="label" for="edit-item">Terkait barang</label>
      <select class="input" id="edit-item" bind:value={form.item_id}>
        <option value="">Tidak terkait barang tertentu</option>
        {#each items as item (item.id)}
          <option value={item.id}>{item.name}</option>
        {/each}
      </select>
      {#if errors.item_id}<p class="field-error">{errors.item_id}</p>{/if}
    </div>
  </div>
  <div>
    <label class="label" for="edit-notes">Catatan</label>
    <textarea
      class="input"
      id="edit-notes"
      rows="3"
      maxlength="2000"
      bind:value={form.notes}
      aria-invalid={errors.notes ? 'true' : undefined}
    ></textarea>
    {#if errors.notes}<p class="field-error">{errors.notes}</p>{/if}
  </div>
  <div class="flex flex-col-reverse gap-2.5 border-t border-line pt-5 sm:flex-row sm:justify-end">
    <button class="btn btn-ghost" type="button" onclick={onclose}>Batal</button>
    <button class="btn btn-primary" type="submit" disabled={saving}>
      {#if saving}
        <Icon name="loader" size={17} class="animate-spin" /> Menyimpan…
      {:else}
        Simpan perubahan
      {/if}
    </button>
  </div>
</form>
