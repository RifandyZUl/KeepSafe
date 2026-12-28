import { router } from 'expo-router';
import { useState } from 'react';
import type { ItemView } from '#lib/types';
import { DateField } from '@/components/date-field';
import { Button, Field, FormScreen, Notice } from '@/components/ui';
import { useSend, useSubmit } from '@/lib/use-api';

export default function NewItem() {
  const send = useSend();
  const { busy, error, fields, submit } = useSubmit();
  const [name, setName] = useState('');
  const [merchant, setMerchant] = useState('');
  // shortcut: hanya rupiah bulat; tambahkan pilihan mata uang seperti di web kalau dibutuhkan.
  const [price, setPrice] = useState('');
  const [purchasedOn, setPurchasedOn] = useState('');
  const [description, setDescription] = useState('');

  const save = () =>
    submit(async () => {
      const item = await send<ItemView>('/items', {
        json: {
          name: name.trim(),
          merchant: merchant.trim() || null,
          price: price || null,
          purchased_on: purchasedOn || null,
          description: description.trim() || null
        }
      });
      router.replace({ pathname: '/items/[id]', params: { id: item.id } });
    });

  return (
    <FormScreen>
      {!!error && <Notice tone="rust">{error}</Notice>}
      <Field label="Nama barang" value={name} onChangeText={setName} error={fields.name} maxLength={120} />
      <Field label="Toko" optional value={merchant} onChangeText={setMerchant} error={fields.merchant} maxLength={160} />
      <Field
        label="Harga (Rp)"
        optional
        value={price && Number(price).toLocaleString('id-ID')}
        onChangeText={(text) => setPrice(text.replace(/\D/g, '').replace(/^0+(?=\d)/, '').slice(0, 13))}
        error={fields.price}
        keyboardType="number-pad"
      />
      <DateField label="Tanggal pembelian" value={purchasedOn} onChange={setPurchasedOn} error={fields.purchased_on} />
      <Field
        label="Deskripsi"
        optional
        multiline
        value={description}
        onChangeText={setDescription}
        error={fields.description}
        maxLength={2000}
      />
      <Button label={busy ? 'Menyimpan…' : 'Simpan barang'} busy={busy} onPress={save} />
    </FormScreen>
  );
}
