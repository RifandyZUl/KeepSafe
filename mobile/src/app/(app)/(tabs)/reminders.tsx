import { View } from 'react-native';
import { formatDateOnly, formatOffset } from '#lib/format';
import { reminderStatusInfo } from '#lib/labels';
import type { ReminderListResponse, ReminderView } from '#lib/types';
import { Badge, Button, Empty, LinkCard, Notice, Pending, Screen, Tile, Txt } from '@/components/ui';
import { useTheme } from '@/lib/theme';
import { useApi, useSend, useSubmit } from '@/lib/use-api';

export default function Reminders() {
  const t = useTheme();
  const { data, error, refreshing, refresh, reload } = useApi<ReminderListResponse>('/reminders');

  return (
    <Screen refreshing={refreshing} onRefresh={refresh}>
      <Txt color={t.inkSoft}>
        Pengingat muncul di sini 30, 14, dan 7 hari sebelum garansi berakhir, bukan sebagai notifikasi ponsel.
      </Txt>
      {!data ? (
        <Pending error={error} retry={refresh} busy={refreshing} />
      ) : (
        <>
          {!!error && <Notice tone="rust">{error}</Notice>}
          {data.items.length === 0 && (
            <Empty icon="bell" title="Belum ada pengingat">
              Pengingat dijadwalkan otomatis saat Anda mengisi tanggal berakhir garansi.
            </Empty>
          )}
          {data.items.map((item) => <Reminder key={item.id} reminder={item} onRead={reload} />)}
        </>
      )}
    </Screen>
  );
}

function Reminder({ reminder: r, onRead }: { reminder: ReminderView; onRead: () => Promise<void> }) {
  const t = useTheme();
  const send = useSend();
  const { busy, error, submit } = useSubmit();
  const unread = r.status === 'delivered' && !r.read_at;
  const info = reminderStatusInfo(r.status);

  return (
    <View style={{ gap: 8 }}>
      <LinkCard
        href={{ pathname: '/items/[id]', params: { id: r.item_id } }}
        tile={<Tile icon="bell" tone={info.tone} />}
      >
        <Txt variant="strong">{r.item_name}</Txt>
        <Txt variant="small" color={t.inkSoft}>
          {r.warranty_provider || 'Garansi'} · s.d. {formatDateOnly(r.warranty_end_date)}
        </Txt>
        <Txt variant="small" color={t.inkFaint}>{formatOffset(r.offset_days)}</Txt>
        <Badge info={info} />
      </LinkCard>
      {!!error && <Notice tone="rust">{error}</Notice>}
      {unread && (
        <Button
          label="Tandai sudah dibaca"
          hint={r.item_name}
          icon="check"
          secondary
          busy={busy}
          onPress={() =>
            submit(async () => {
              await send(`/reminders/${r.id}/read`, { json: {} });
              await onRead();
            })
          }
        />
      )}
    </View>
  );
}
