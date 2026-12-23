<script lang="ts">
  import { invalidateAll } from '$app/navigation';
  import Icon from '#lib/components/Icon.svelte';
  import { api, failureMessage, fieldErrors, type Outcome } from '#lib/api';
  import type { WarrantyView } from '#lib/types';
  import WarrantyFields from './WarrantyFields.svelte';
  import { rangeErrors, warrantyBody, warrantyFormValues } from './warranty-form';

  interface Props {
    itemId: string;
    report: (outcome?: Outcome) => void;
  }

  let { itemId, report }: Props = $props();

  let form = $state(warrantyFormValues());
  let errors = $state<Record<string, string>>({});
  let saving = $state(false);

  async function create(event: SubmitEvent) {
    event.preventDefault();
    report();
    const invalid = rangeErrors(form);
    errors = invalid ?? {};
    if (invalid) return;
    saving = true;
    const result = await api<WarrantyView>('POST', '/warranties', {
      body: { item_id: itemId, ...warrantyBody(form) },
      redirectOn401: true
    });
    saving = false;
    if (result.ok) {
      form = warrantyFormValues();
      report({
        notice:
          result.data.status === 'unknown'
            ? 'Garansi ditambahkan. Isi tanggal berakhir agar status dan pengingat dapat dihitung.'
            : 'Garansi ditambahkan dan jadwal pengingat disiapkan.'
      });
      await invalidateAll();
    } else {
      errors = fieldErrors(result);
      report({ error: failureMessage(result) });
    }
  }
</script>

<form class="card mt-5 grid gap-5 p-5 sm:p-6" novalidate onsubmit={create}>
  <div>
    <h3 class="text-xl">Tambah garansi</h3>
    <p class="mt-1 text-sm text-ink-soft">
      Isi minimal tanggal berakhir bila sudah tahu. Pengingat dijadwalkan otomatis untuk 30, 14,
      dan 7 hari sebelum tanggal berakhir yang belum lewat.
    </p>
  </div>
  <WarrantyFields idPrefix="new" bind:form {errors} />
  {#if errors.item_id || errors.body}
    <p class="field-error">{errors.item_id ?? errors.body}</p>
  {/if}
  <div class="flex justify-end">
    <button class="btn btn-primary" type="submit" disabled={saving}>
      {#if saving}
        <Icon name="loader" size={17} class="animate-spin" /> Menyimpan…
      {:else}
        <Icon name="plus" size={16} /> Tambah garansi
      {/if}
    </button>
  </div>
</form>
