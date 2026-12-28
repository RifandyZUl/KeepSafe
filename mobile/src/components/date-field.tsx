import Feather from '@expo/vector-icons/Feather';
import DateTimePicker from '@react-native-community/datetimepicker';
import { useState } from 'react';
import { Platform, Pressable, View } from 'react-native';
import { formatDateOnly, localDateOnly } from '#lib/format';
import { useTheme } from '@/lib/theme';
import { Field, Txt } from './ui';

/** `value` adalah tanggal `YYYY-MM-DD`, atau kosong. */
export function DateField({
  label, value, onChange, error
}: { label: string; value: string; onChange: (value: string) => void; error?: string }) {
  const t = useTheme();
  const [open, setOpen] = useState(false);
  return (
    <Field label={label} error={error} optional>
      <View
        style={{
          flexDirection: 'row', alignItems: 'center', minHeight: 50, borderWidth: 1, borderRadius: 12,
          borderColor: error ? t.rust : open ? t.accent : t.lineStrong, backgroundColor: t.field
        }}
      >
        <Pressable
          accessibilityRole="button"
          accessibilityLabel={`${label}: ${value ? formatDateOnly(value) : 'belum diisi'}`}
          onPress={() => setOpen(!open)}
          style={{ flex: 1, flexDirection: 'row', alignItems: 'center', gap: 10, padding: 14 }}
        >
          <Feather name="calendar" size={18} color={t.inkSoft} />
          <Txt style={{ fontSize: 16 }} color={value ? t.ink : t.inkFaint}>
            {value ? formatDateOnly(value) : 'Pilih tanggal'}
          </Txt>
        </Pressable>
        {!!value && (
          <Pressable
            accessibilityRole="button"
            accessibilityLabel={`Kosongkan ${label.toLowerCase()}`}
            onPress={() => onChange('')}
            style={{ padding: 14 }}
          >
            <Feather name="x" size={18} color={t.inkSoft} />
          </Pressable>
        )}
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
