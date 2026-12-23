<script lang="ts">
  import type { WarrantyFormValues } from './warranty-form';

  interface Props {
    idPrefix: string;
    form: WarrantyFormValues;
    errors: Record<string, string>;
  }

  let { idPrefix, form = $bindable(), errors }: Props = $props();
</script>

<div class="grid gap-5 sm:grid-cols-2">
  <div class="sm:col-span-2">
    <label class="label" for="{idPrefix}-provider">Penyedia / jenis garansi <span class="font-normal text-ink-faint">(opsional)</span></label>
    <input class="input" id="{idPrefix}-provider" maxlength="160" placeholder="Contoh: Garansi resmi toko" bind:value={form.provider} />
    {#if errors.provider}<p class="field-error">{errors.provider}</p>{/if}
  </div>
  <div>
    <label class="label" for="{idPrefix}-start">Tanggal mulai <span class="font-normal text-ink-faint">(opsional)</span></label>
    <input class="input" id="{idPrefix}-start" type="date" bind:value={form.start_date} />
    {#if errors.start_date}<p class="field-error">{errors.start_date}</p>{/if}
  </div>
  <div>
    <label class="label" for="{idPrefix}-end">Tanggal berakhir <span class="font-normal text-ink-faint">(opsional)</span></label>
    <input
      class="input"
      id="{idPrefix}-end"
      type="date"
      bind:value={form.end_date}
      aria-invalid={errors.end_date ? 'true' : undefined}
    />
    {#if errors.end_date}<p class="field-error">{errors.end_date}</p>{/if}
  </div>
</div>
<div>
  <label class="label" for="{idPrefix}-terms">Catatan / ketentuan <span class="font-normal text-ink-faint">(opsional)</span></label>
  <textarea class="input" id="{idPrefix}-terms" rows="2" maxlength="2000" placeholder="Syarat klaim, nomor polis, atau kontak layanan." bind:value={form.terms}></textarea>
  {#if errors.terms}<p class="field-error">{errors.terms}</p>{/if}
</div>
