<script lang="ts">
  import { goto } from '$app/navigation';
  import Icon from '$lib/components/Icon.svelte';
  import { api, fieldMessage, failureMessage, type ApiFailure } from '$lib/api';
  import type { ItemView } from '$lib/types';

  let name = $state('');
  let description = $state('');
  let purchasedOn = $state('');
  let price = $state('');
  let currency = $state('IDR');
  let merchant = $state('');
  let submitting = $state(false);
  let failure = $state<ApiFailure | null>(null);

  function hasField(field: string): boolean {
    return Boolean(failure && fieldMessage(failure, field));
  }

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (submitting) return;
    failure = null;

    const body: Record<string, unknown> = { name: name.trim(), currency };
    if (description.trim()) body.description = description.trim();
    if (purchasedOn) body.purchased_on = purchasedOn;
    if (price.trim()) body.price = price.trim();
    if (merchant.trim()) body.merchant = merchant.trim();

    submitting = true;
    const result = await api<ItemView>('POST', '/items', { body, redirectOn401: true });
    submitting = false;
    if (result.ok) {
      await goto(`/app/items/${result.data.id}`);
    } else {
      failure = result;
    }
  }
</script>

<svelte:head>
  <title>Tambah barang — KeepSafe</title>
</svelte:head>

<div class="mx-auto max-w-2xl">
  <a href="/app/items" class="link inline-flex items-center gap-1.5 text-sm font-semibold">
    <Icon name="arrow-left" size={15} /> Kembali ke daftar barang
  </a>
  <h1 class="mt-4 text-3xl sm:text-4xl">Tambah barang</h1>
  <p class="mt-2 text-ink-soft">
    Isi informasi dasar barang. Anda bisa menambahkan garansi dan dokumen setelah barang tersimpan.
  </p>

  {#if failure}
    <div class="alert alert-error mt-5" role="alert">{failureMessage(failure)}</div>
  {/if}

  <form class="card mt-6 grid gap-5 p-5 sm:p-7" novalidate onsubmit={submit}>
    <div>
      <label class="label" for="name">Nama barang <span class="text-rust" aria-hidden="true">*</span></label>
      <input
        class="input"
        id="name"
        name="name"
        required
        maxlength="120"
        autocomplete="off"
        placeholder="Contoh: Laptop kerja 14 inci"
        bind:value={name}
        aria-invalid={hasField('name') ? 'true' : undefined}
        aria-describedby={hasField('name') ? 'name-error' : undefined}
      />
      {#if failure && fieldMessage(failure, 'name')}
        <p class="field-error" id="name-error">{fieldMessage(failure, 'name')}</p>
      {/if}
    </div>

    <div>
      <label class="label" for="description">Deskripsi <span class="font-normal text-ink-faint">(opsional)</span></label>
      <textarea
        class="input"
        id="description"
        name="description"
        rows="3"
        maxlength="2000"
        placeholder="Nomor seri, warna, atau catatan singkat lain yang membantu Anda mengenali barang ini."
        bind:value={description}
        aria-invalid={hasField('description') ? 'true' : undefined}
      ></textarea>
      {#if failure && fieldMessage(failure, 'description')}
        <p class="field-error">{fieldMessage(failure, 'description')}</p>
      {/if}
    </div>

    <div class="grid gap-5 sm:grid-cols-2">
      <div>
        <label class="label" for="purchased_on">Tanggal pembelian <span class="font-normal text-ink-faint">(opsional)</span></label>
        <input
          class="input"
          id="purchased_on"
          name="purchased_on"
          type="date"
          bind:value={purchasedOn}
          aria-invalid={hasField('purchased_on') ? 'true' : undefined}
        />
        {#if failure && fieldMessage(failure, 'purchased_on')}
          <p class="field-error">{fieldMessage(failure, 'purchased_on')}</p>
        {/if}
      </div>
      <div>
        <label class="label" for="merchant">Toko / penjual <span class="font-normal text-ink-faint">(opsional)</span></label>
        <input
          class="input"
          id="merchant"
          name="merchant"
          maxlength="160"
          autocomplete="off"
          placeholder="Contoh: Toko Resmi Elektronik"
          bind:value={merchant}
          aria-invalid={hasField('merchant') ? 'true' : undefined}
        />
        {#if failure && fieldMessage(failure, 'merchant')}
          <p class="field-error">{fieldMessage(failure, 'merchant')}</p>
        {/if}
      </div>
    </div>

    <div class="grid gap-5 sm:grid-cols-[1fr_9rem]">
      <div>
        <label class="label" for="price">Harga <span class="font-normal text-ink-faint">(opsional)</span></label>
        <input
          class="input font-numeric"
          id="price"
          name="price"
          inputmode="decimal"
          autocomplete="off"
          placeholder="Contoh: 12500000 atau 12500000.50"
          bind:value={price}
          aria-invalid={hasField('price') ? 'true' : undefined}
          aria-describedby="price-hint price-error"
        />
        <p class="hint mt-1.5" id="price-hint">Gunakan angka tanpa titik pemisah ribuan. Maksimal dua angka desimal.</p>
        {#if failure && fieldMessage(failure, 'price')}
          <p class="field-error" id="price-error">{fieldMessage(failure, 'price')}</p>
        {/if}
      </div>
      <div>
        <label class="label" for="currency">Mata uang</label>
        <select class="input" id="currency" name="currency" bind:value={currency}>
          <option value="IDR">IDR</option>
          <option value="USD">USD</option>
          <option value="SGD">SGD</option>
          <option value="MYR">MYR</option>
          <option value="EUR">EUR</option>
          <option value="AUD">AUD</option>
          <option value="JPY">JPY</option>
        </select>
      </div>
    </div>

    <div class="flex flex-col-reverse gap-2.5 border-t border-line pt-5 sm:flex-row sm:justify-end">
      <a href="/app/items" class="btn btn-ghost">Batal</a>
      <button class="btn btn-primary" type="submit" disabled={submitting}>
        {#if submitting}
          <Icon name="loader" size={17} class="animate-spin" /> Menyimpan…
        {:else}
          Simpan barang
        {/if}
      </button>
    </div>
  </form>
</div>
