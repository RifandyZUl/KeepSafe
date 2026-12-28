import Feather from '@expo/vector-icons/Feather';
import { Link } from 'expo-router';
import { Pressable, View } from 'react-native';
import { formatBytes, formatDateOnly, formatDaysRemaining } from '#lib/format';
import { WARRANTY_STATUS } from '#lib/labels';
import type { DashboardView } from '#lib/types';
import { Badge, Card, Notice, Pending, Screen, Txt, type FeatherName } from '@/components/ui';
import { useTheme } from '@/lib/theme';
import { useApi } from '@/lib/use-api';

export default function Dashboard() {
  const t = useTheme();
  const { data, error, refreshing, refresh } = useApi<DashboardView>('/dashboard');
  const stats: { icon: FeatherName; value: number; label: string }[] = data
    ? [
        { icon: 'box', value: data.total_items, label: 'Barang tercatat' },
        { icon: 'file-text', value: data.available_documents, label: 'Dokumen tersedia' },
        { icon: 'shield', value: data.active_warranties, label: 'Garansi aktif' },
        { icon: 'clock', value: data.expiring_soon_warranties, label: 'Segera berakhir' }
      ]
    : [];

  return (
    <Screen refreshing={refreshing} onRefresh={refresh}>
      <Txt variant="title">Ringkasan arsip Anda</Txt>
      {!data ? (
        <Pending error={error} retry={refresh} busy={refreshing} />
      ) : (
        <>
          {!!error && <Notice tone="rust">{error}</Notice>}
          <View style={{ flexDirection: 'row', flexWrap: 'wrap', gap: 12 }}>
            {stats.map(({ icon, value, label }) => (
              <Card key={label} accessible style={{ flexGrow: 1, flexBasis: '45%' }}>
                <Feather name={icon} size={20} color={t.accent} />
                <Txt variant="title" accessibilityRole="text" style={{ marginTop: 8 }}>{value}</Txt>
                <Txt variant="small" color={t.inkSoft}>{label}</Txt>
              </Card>
            ))}
          </View>
          <View style={{ gap: 10 }}>
            <Txt variant="heading">Garansi mendatang</Txt>
            {data.upcoming.length === 0 && (
              <Txt color={t.inkSoft}>Belum ada garansi yang akan berakhir.</Txt>
            )}
            {data.upcoming.map((w) => (
              <Link key={w.warranty_id} href={{ pathname: '/items/[id]', params: { id: w.item_id } }} asChild>
                <Pressable accessibilityRole="link">
                  <Card style={{ gap: 6 }}>
                    <Txt variant="strong">{w.item_name}</Txt>
                    <Txt variant="small" color={t.inkSoft}>
                      {w.provider || 'Garansi'} · berakhir {formatDateOnly(w.end_date)}
                    </Txt>
                    <View style={{ flexDirection: 'row', alignItems: 'center', gap: 10 }}>
                      <Badge info={WARRANTY_STATUS[w.status]} />
                      <Txt variant="small" color={t.inkFaint}>{formatDaysRemaining(w.days_remaining)}</Txt>
                    </View>
                  </Card>
                </Pressable>
              </Link>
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
