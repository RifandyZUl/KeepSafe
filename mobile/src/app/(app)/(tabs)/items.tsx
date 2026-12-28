import { Link, router } from 'expo-router';
import { useDeferredValue, useState } from 'react';
import { Pressable, TextInput, View } from 'react-native';
import { formatDateOnly, formatPrice } from '#lib/format';
import type { ItemView, Page } from '#lib/types';
import { Button, Card, Notice, Pending, Screen, Txt } from '@/components/ui';
import { useTheme } from '@/lib/theme';
import { useApi } from '@/lib/use-api';

// shortcut: hanya 100 barang terbaru yang tampil, sisanya lewat pencarian; tambahkan halaman
// berikutnya (`next_cursor`) begitu ada arsip yang lebih besar.
const LIMIT = 100;

export default function Items() {
  const t = useTheme();
  const [search, setSearch] = useState('');
  const query = useDeferredValue(search.trim());
  const { data, error, refreshing, refresh } = useApi<Page<ItemView>>(
    `/items?limit=${LIMIT}${query ? `&search=${encodeURIComponent(query)}` : ''}`
  );

  return (
    <Screen refreshing={refreshing} onRefresh={refresh}>
      <Button label="Tambah barang" icon="plus" onPress={() => router.push('/items/new')} />
      <TextInput
        accessibilityLabel="Cari barang"
        placeholder="Cari nama barang"
        placeholderTextColor={t.inkFaint}
        value={search}
        onChangeText={setSearch}
        autoCorrect={false}
        clearButtonMode="while-editing"
        style={{
          minHeight: 48, borderWidth: 1, borderRadius: 10, paddingHorizontal: 14, fontSize: 16,
          borderColor: t.lineStrong, backgroundColor: t.field, color: t.ink
        }}
      />
      {!data ? (
        <Pending error={error} retry={refresh} busy={refreshing} />
      ) : (
        <View style={{ gap: 10 }}>
          {!!error && <Notice tone="rust">{error}</Notice>}
          {data.items.length === 0 && (
            <Txt color={t.inkSoft}>{query ? 'Tidak ada barang yang cocok.' : 'Belum ada barang.'}</Txt>
          )}
          {data.items.map((item) => (
            <Link key={item.id} href={{ pathname: '/items/[id]', params: { id: item.id } }} asChild>
              <Pressable accessibilityRole="link">
                <Card style={{ gap: 4 }}>
                  <Txt variant="strong">{item.name}</Txt>
                  <Txt variant="small" color={t.inkSoft}>
                    {[
                      item.merchant,
                      item.purchased_on && formatDateOnly(item.purchased_on),
                      item.price && formatPrice(item.price, item.currency)
                    ].filter(Boolean).join(' · ') || 'Belum ada rincian'}
                  </Txt>
                </Card>
              </Pressable>
            </Link>
          ))}
          {data.next_cursor && (
            <Txt variant="small" color={t.inkFaint}>
              Menampilkan {LIMIT} barang terbaru. Gunakan pencarian untuk yang lain.
            </Txt>
          )}
        </View>
      )}
    </Screen>
  );
}
