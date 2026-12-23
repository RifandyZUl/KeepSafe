<script lang="ts">
  import { untrack } from 'svelte';
  import { invalidateAll } from '$app/navigation';
  import Icon from '#lib/components/Icon.svelte';
  import { api, failureMessage, fieldErrors, type Outcome } from '#lib/api';
  import { dateInputValue } from '#lib/format';
  import type { ItemView } from '#lib/types';

  interface Props {
    item: ItemView;
    report: (outcome?: Outcome) => void;
    onclose: () => void;
  }

  let { item, report, onclose }: Props = $props();

  // Nilai awal saja: penyegaran data tidak boleh menimpa isian pengguna.
  let form = $state(
    untrack(() => ({
      name: item.name,
      description: item.description ?? '',
      purchased_on: dateInputValue(item.purchased_on),
      price: item.price ?? '',
      currency: item.currency,
      merchant: item.merchant ?? ''
    }))
  );
  let errors = $state<Record<string, string>>({});
  let saving = $state(false);

  // Mata uang yang sudah tersimpan tetap bisa dipilih walau di luar daftar umum.
  const currencies = [
    ...new Set(['IDR', 'USD', 'SGD', 'MYR', 'EUR', 'AUD', 'JPY', untrack(() => item.currency)])
  ];

  async function save(event: SubmitEvent) {
    event.preventDefault();
    report();
    errors = {};
    const body = {
      name: form.name.trim(),
      currency: form.currency,
      description: form.description.trim() || null,
      purchased_on: form.purchased_on || null,
      price: form.price.trim() || null,
      merchant: form.merchant.trim() || null
    };
    saving = true;
    const result = await api<ItemView>('PATCH', `/items/${item.id}`, {
      body,
      redirectOn401: true
    });
    saving = false;
    if (result.ok) {
      report({ notice: 'Perubahan barang disimpan.' });
      await invalidateAll();
      onclose();
    } else {
      errors = fieldErrors(result);
      report({ error: failureMessage(result) });
    }
  }
</script>

<form class="card mt-6 grid gap-5 p-5 sm:p-7" novalidate onsubmit={save}>
  <h2 class="text-xl">Ubah informasi barang</h2>
  <div>
    <label class="label" for="edit-name">Nama barang <span class="text-rust" aria-hidden="true">*</span></label>
    <input
      class="input"
      id="edit-name"
      required
      maxlength="120"
      bind:value={form.name}
      aria-invalid={errors.name ? 'true' : undefined}
    />
    {#if errors.name}<p class="field-error">{errors.name}</p>{/if}
  </div>
  <div>
    <label class="label" for="edit-description">Deskripsi</label>
    <textarea class="input" id="edit-description" rows="3" maxlength="2000" bind:value={form.description}></textarea>
    {#if errors.description}<p class="field-error">{errors.description}</p>{/if}
  </div>
  <div class="grid gap-5 sm:grid-cols-2">
    <div>
      <label class="label" for="edit-purchased">Tanggal pembelian</label>
      <input class="input" id="edit-purchased" type="date" bind:value={form.purchased_on} />
      {#if errors.purchased_on}<p class="field-error">{errors.purchased_on}</p>{/if}
    </div>
    <div>
      <label class="label" for="edit-merchant">Toko / penjual</label>
      <input class="input" id="edit-merchant" maxlength="160" bind:value={form.merchant} />
      {#if errors.merchant}<p class="field-error">{errors.merchant}</p>{/if}
    </div>
  </div>
  <div class="grid gap-5 sm:grid-cols-[1fr_9rem]">
    <div>
      <label class="label" for="edit-price">Harga</label>
      <input
        class="input font-numeric"
        id="edit-price"
        inputmode="decimal"
        placeholder="Contoh: 12500000.50"
        bind:value={form.price}
        aria-invalid={errors.price ? 'true' : undefined}
        aria-describedby="edit-price-hint"
      />
      <p class="hint mt-1.5" id="edit-price-hint">Kosongkan untuk menghapus harga. Tanpa titik ribuan, maksimal dua desimal.</p>
      {#if errors.price}<p class="field-error">{errors.price}</p>{/if}
    </div>
    <div>
      <label class="label" for="edit-currency">Mata uang</label>
      <select class="input" id="edit-currency" bind:value={form.currency}>
        {#each currencies as code}
          <option value={code}>{code}</option>
        {/each}
      </select>
      {#if errors.currency}<p class="field-error">{errors.currency}</p>{/if}
    </div>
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
