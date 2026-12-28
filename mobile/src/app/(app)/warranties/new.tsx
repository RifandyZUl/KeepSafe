import { router, useLocalSearchParams } from 'expo-router';
import { useState } from 'react';
import { DateField } from '@/components/date-field';
import { Button, Field, FormScreen, Notice } from '@/components/ui';
import { useSend, useSubmit } from '@/lib/use-api';

export default function NewWarranty() {
  const { item_id } = useLocalSearchParams<{ item_id: string }>();
  const send = useSend();
  const { busy, error, fields, submit } = useSubmit();
  const [provider, setProvider] = useState('');
  const [startDate, setStartDate] = useState('');
  const [endDate, setEndDate] = useState('');
  const [terms, setTerms] = useState('');

  const save = () =>
    submit(async () => {
      await send('/warranties', {
        json: {
          item_id,
          provider: provider.trim() || null,
          start_date: startDate || null,
          end_date: endDate || null,
          terms: terms.trim() || null
        }
      });
      router.back();
    });

  return (
    <FormScreen>
      {!!error && <Notice tone="rust">{error}</Notice>}
      <Field label="Penyedia garansi" optional value={provider} onChangeText={setProvider} error={fields.provider} maxLength={160} />
      <DateField label="Tanggal mulai" value={startDate} onChange={setStartDate} error={fields.start_date} />
      <DateField label="Tanggal berakhir" value={endDate} onChange={setEndDate} error={fields.end_date} />
      <Notice>Pengingat 30, 14, dan 7 hari dibuat otomatis kalau tanggal berakhir diisi.</Notice>
      <Field label="Ketentuan" optional multiline value={terms} onChangeText={setTerms} error={fields.terms} maxLength={4000} />
      <Button label={busy ? 'Menyimpan…' : 'Simpan garansi'} busy={busy} onPress={save} />
    </FormScreen>
  );
}
