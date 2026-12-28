import { Link } from 'expo-router';
import { Pressable } from 'react-native';
import { formatDateOnly, formatOffset } from '#lib/format';
import { reminderStatusInfo } from '#lib/labels';
import type { ReminderListResponse } from '#lib/types';
import { Badge, Card, Notice, Pending, Screen, Txt } from '@/components/ui';
import { useTheme } from '@/lib/theme';
import { useApi } from '@/lib/use-api';

export default function Reminders() {
  const t = useTheme();
  const { data, error, refreshing, refresh } = useApi<ReminderListResponse>('/reminders');

  return (
    <Screen refreshing={refreshing} onRefresh={refresh}>
      <Txt color={t.inkSoft}>
        Pengingat hanya tampil di sini, bukan notifikasi ponsel. Muncul 30, 14, dan 7 hari sebelum
        garansi berakhir.
      </Txt>
      {!data ? (
        <Pending error={error} retry={refresh} busy={refreshing} />
      ) : (
        <>
          {!!error && <Notice tone="rust">{error}</Notice>}
          {data.items.length === 0 && <Txt color={t.inkSoft}>Belum ada pengingat.</Txt>}
          {data.items.map((r) => (
            <Link key={r.id} href={{ pathname: '/items/[id]', params: { id: r.item_id } }} asChild>
              <Pressable accessibilityRole="link">
                <Card style={{ gap: 6 }}>
                  <Badge info={reminderStatusInfo(r.status)} />
                  <Txt variant="strong">{r.item_name}</Txt>
                  <Txt variant="small" color={t.inkSoft}>
                    {r.warranty_provider || 'Garansi'} · berakhir {formatDateOnly(r.warranty_end_date)}
                  </Txt>
                  <Txt variant="small" color={t.inkFaint}>{formatOffset(r.offset_days)}</Txt>
                </Card>
              </Pressable>
            </Link>
          ))}
        </>
      )}
    </Screen>
  );
}
