import { View } from 'react-native';
import { formatBytes, formatDateOnly } from '#lib/format';
import { WARRANTY_STATUS, type Tone } from '#lib/labels';
import type { DashboardView } from '#lib/types';
import { Card, Empty, LinkCard, Notice, Pending, Screen, Tile, Txt, type FeatherName } from '@/components/ui';
import { useTheme } from '@/lib/theme';
import { useApi } from '@/lib/use-api';

export default function Dashboard() {
  const t = useTheme();
  const { data, error, refreshing, refresh } = useApi<DashboardView>('/dashboard');
  const stats: { icon: FeatherName; tone: Tone; value: number; label: string }[] = data
    ? [
        { icon: 'box', tone: 'sky', value: data.total_items, label: 'Barang tercatat' },
        { icon: 'file-text', tone: 'sky', value: data.available_documents, label: 'Dokumen tersedia' },
        { icon: 'shield', tone: 'brand', value: data.active_warranties, label: 'Garansi aktif' },
        { icon: 'clock', tone: 'amber', value: data.expiring_soon_warranties, label: 'Segera berakhir' }
      ]
    : [];

  return (
    <Screen refreshing={refreshing} onRefresh={refresh}>
      <View style={{ gap: 4 }}>
        <Txt variant="title">Ringkasan arsip Anda</Txt>
        {data && (
          <Txt color={t.inkSoft}>
            {data.expiring_soon_warranties > 0
              ? `${data.expiring_soon_warranties} garansi berakhir dalam 30 hari ke depan.`
              : 'Tidak ada garansi yang segera berakhir.'}
          </Txt>
        )}
      </View>
      {!data ? (
        <Pending error={error} retry={refresh} busy={refreshing} />
      ) : (
        <>
          {!!error && <Notice tone="rust">{error}</Notice>}
          <View style={{ flexDirection: 'row', flexWrap: 'wrap', gap: 12 }}>
            {stats.map(({ icon, tone, value, label }) => (
              <Card key={label} accessible style={{ flexGrow: 1, flexBasis: '45%' }}>
                <Tile icon={icon} tone={tone} />
                <Txt variant="title" accessibilityRole="text" style={{ marginTop: 8 }}>{value}</Txt>
                <Txt variant="small" color={t.inkSoft}>{label}</Txt>
              </Card>
            ))}
          </View>
          <View style={{ gap: 10 }}>
            <Txt variant="heading">Garansi mendatang</Txt>
            {data.upcoming.length === 0 && (
              <Empty icon="shield" title="Belum ada garansi">
                Tambahkan garansi pada barang Anda, lalu tanggal berakhirnya muncul di sini.
              </Empty>
            )}
            {data.upcoming.map((w) => (
              <LinkCard
                key={w.warranty_id}
                href={{ pathname: '/items/[id]', params: { id: w.item_id } }}
                tile={
                  <Tile tone={WARRANTY_STATUS[w.status].tone}>
                    <Txt variant="strong" style={{ lineHeight: 19 }}>{w.days_remaining}</Txt>
                    <Txt variant="small" style={{ fontSize: 11, lineHeight: 13 }}>hari</Txt>
                  </Tile>
                }
              >
                <Txt variant="strong">{w.item_name}</Txt>
                <Txt variant="small" color={t.inkSoft}>
                  {w.provider || 'Garansi'} · s.d. {formatDateOnly(w.end_date)}
                </Txt>
              </LinkCard>
            ))}
          </View>
          <Txt variant="small" color={t.inkFaint}>
            Penyimpanan: {formatBytes(data.storage_used_bytes)} dari {formatBytes(data.storage_quota_bytes)}
          </Txt>
        </>
      )}
    </Screen>
  );
}
