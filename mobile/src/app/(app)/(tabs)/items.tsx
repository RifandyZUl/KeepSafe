import Feather from '@expo/vector-icons/Feather';
import { router } from 'expo-router';
import { useDeferredValue, useState } from 'react';
import { TextInput, View } from 'react-native';
import { formatDateOnly } from '#lib/format';
import type { ItemView, Page } from '#lib/types';
import { Button, Empty, LinkCard, Notice, Pending, Screen, Tile, Txt } from '@/components/ui';
import { shortPrice } from '@/lib/price';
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
    <View style={{ flex: 1 }}>
      <Screen refreshing={refreshing} onRefresh={refresh}>
        <View>
          <TextInput
            accessibilityLabel="Cari barang"
            placeholder="Cari nama barang"
            placeholderTextColor={t.inkFaint}
            value={search}
            onChangeText={setSearch}
            autoCorrect={false}
            clearButtonMode="while-editing"
            style={{
              minHeight: 50, borderWidth: 1, borderRadius: 12, paddingLeft: 44, paddingRight: 14, fontSize: 16,
              borderColor: t.lineStrong, backgroundColor: t.field, color: t.ink
            }}
          />
          <Feather name="search" size={18} color={t.inkFaint} style={{ position: 'absolute', left: 15, top: 16 }} />
        </View>
        {!data ? (
          <Pending error={error} retry={refresh} busy={refreshing} />
        ) : (
          <View style={{ gap: 10, paddingBottom: 64 }}>
            {!!error && <Notice tone="rust">{error}</Notice>}
            {data.items.length === 0 &&
              (query ? (
                <Empty icon="search" title="Tidak ditemukan">Tidak ada barang bernama “{query}”.</Empty>
              ) : (
                <Empty icon="box" title="Belum ada barang">
                  Tekan Tambah barang untuk mencatat yang pertama, lalu potret notanya.
                </Empty>
              ))}
            {data.items.map((item) => (
              <LinkCard
                key={item.id}
                href={{ pathname: '/items/[id]', params: { id: item.id } }}
                tile={<Tile icon="box" />}
              >
                <Txt variant="strong">{item.name}</Txt>
                <Txt variant="small" color={t.inkSoft}>
                  {[item.merchant, item.purchased_on && formatDateOnly(item.purchased_on)]
                    .filter(Boolean)
                    .join(' · ') || 'Belum ada rincian'}
                </Txt>
                {item.price && (
                  <Txt variant="small" color={t.accent} style={{ fontWeight: '600' }}>
                    {shortPrice(item.price, item.currency)}
                  </Txt>
                )}
              </LinkCard>
            ))}
            {data.next_cursor && (
              <Txt variant="small" color={t.inkFaint}>
                Menampilkan {LIMIT} barang terbaru. Gunakan pencarian untuk yang lain.
              </Txt>
            )}
          </View>
        )}
      </Screen>
      <View style={{ position: 'absolute', right: 18, bottom: 18, borderRadius: 12, boxShadow: '0 8px 20px -6px rgba(16, 28, 48, 0.45)' }}>
        <Button label="Tambah barang" icon="plus" onPress={() => router.push('/items/new')} />
      </View>
    </View>
  );
}
