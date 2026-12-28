import DateTimePicker from '@react-native-community/datetimepicker';
import { useState } from 'react';
import { Platform, View } from 'react-native';
import { formatDateOnly, localDateOnly } from '#lib/format';
import { Button, Field } from './ui';

/** `value` adalah tanggal `YYYY-MM-DD`, atau kosong. */
export function DateField({
  label, value, onChange, error
}: { label: string; value: string; onChange: (value: string) => void; error?: string }) {
  const [open, setOpen] = useState(false);
  return (
    <Field label={label} error={error} optional>
      <View style={{ flexDirection: 'row', gap: 10 }}>
        <View style={{ flex: 1 }}>
          <Button
            secondary
            icon="calendar"
            label={value ? formatDateOnly(value) : 'Pilih tanggal'}
            hint={label}
            onPress={() => setOpen(!open)}
          />
        </View>
        {!!value && <Button secondary label="Hapus" hint={label} onPress={() => onChange('')} />}
      </View>
      {open && (
        <DateTimePicker
          mode="date"
          // Tengah hari, agar pergantian jam tidak menggeser tanggal.
          value={value ? new Date(`${value}T12:00:00`) : new Date()}
          display={Platform.OS === 'ios' ? 'inline' : 'default'}
          onValueChange={(_event, date) => {
            if (Platform.OS === 'android') setOpen(false);
            onChange(localDateOnly(date));
          }}
          onDismiss={() => setOpen(false)}
        />
      )}
    </Field>
  );
}
