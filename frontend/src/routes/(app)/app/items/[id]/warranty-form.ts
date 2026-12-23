import { dateInputValue } from '#lib/format';
import type { WarrantyView } from '#lib/types';

export type WarrantyFormValues = {
  provider: string;
  start_date: string;
  end_date: string;
  terms: string;
};

export function warrantyFormValues(warranty?: WarrantyView): WarrantyFormValues {
  return {
    provider: warranty?.provider ?? '',
    start_date: dateInputValue(warranty?.start_date ?? null),
    end_date: dateInputValue(warranty?.end_date ?? null),
    terms: warranty?.terms ?? ''
  };
}

/** Kolom kosong dikirim sebagai `null` agar API menghapus nilainya. */
export function warrantyBody(form: WarrantyFormValues) {
  return {
    provider: form.provider.trim() || null,
    start_date: form.start_date || null,
    end_date: form.end_date || null,
    terms: form.terms.trim() || null
  };
}

export function rangeErrors(form: WarrantyFormValues): Record<string, string> | null {
  if (form.start_date && form.end_date && form.end_date < form.start_date) {
    return { end_date: 'Tanggal berakhir tidak boleh lebih awal dari tanggal mulai.' };
  }
  return null;
}
