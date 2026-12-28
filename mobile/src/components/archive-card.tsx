import { StyleSheet, View } from 'react-native';
import { formatDateOnly, formatDaysRemaining } from '#lib/format';
import { WARRANTY_STATUS } from '#lib/labels';
import type { DocumentView, ItemView, WarrantyView } from '#lib/types';
import { mainWarranty } from '#lib/warranty';
import { shortPrice } from '@/lib/price';
import { toneColors, useTheme } from '@/lib/theme';
import { Txt } from './ui';

const STAGES = [
  { days: 30, label: '30 hari' },
  { days: 14, label: '14 hari' },
  { days: 7, label: '7 hari' },
  { days: 0, label: 'Berakhir' }
];

/** Kartu yang sama dengan ArchiveCard.svelte di web. */
export function ArchiveCard({
  item, warranties, documents
}: { item: ItemView; warranties: WarrantyView[]; documents: DocumentView[] }) {
  const t = useTheme();
  const warranty = mainWarranty(warranties);
  const status = warranty && WARRANTY_STATUS[warranty.status];
  const stamp = status && toneColors(t, status.tone);
  const daysLeft = warranty?.days_remaining ?? null;
  const rows: [string, string][] = [
    ['Dibeli', item.purchased_on ? formatDateOnly(item.purchased_on) : 'Belum dicatat'],
    ['Toko', item.merchant || 'Belum dicatat'],
    ['Harga', item.price ? shortPrice(item.price, item.currency) : 'Belum dicatat'],
    [
      'Garansi s.d.',
      !warranty
        ? 'Belum dicatat'
        : warranty.end_date
          ? `${formatDateOnly(warranty.end_date)} · ${formatDaysRemaining(daysLeft).toLowerCase()}`
          : formatDaysRemaining(null)
    ],
    ['Dokumen', documents.map((doc) => doc.title).join(', ') || 'Belum ada']
  ];
  if (item.description) rows.push(['Deskripsi', item.description]);
  const sheet = [styles.sheet, { backgroundColor: t.muted, borderColor: t.line }];
  const rule = { borderColor: t.lineStrong };

  return (
    <View style={{ margin: 6 }}>
      <View style={[sheet, { top: 14, right: -4, bottom: 26, left: '35%', transform: [{ rotate: '4deg' }] }]} />
      <View style={[sheet, { top: 60, right: '40%', bottom: 0, left: -4, transform: [{ rotate: '-3deg' }] }]} />
      <View style={[styles.paper, { backgroundColor: t.card, borderColor: t.line }]}>
        <View style={styles.top}>
          <Txt variant="eyebrow" color={t.inkFaint}>Kartu arsip</Txt>
          {status && stamp && (
            <View style={[styles.stamp, { borderColor: stamp.border }]}>
              <Txt variant="eyebrow" color={stamp.text} style={{ letterSpacing: 0.8 }}>{status.label}</Txt>
            </View>
          )}
        </View>
        <Txt variant="heading" style={{ marginTop: 6 }}>{item.name}</Txt>
        <View style={[styles.rule, rule]} />
        {rows.map(([label, value]) => (
          <View key={label} style={styles.row}>
            <Txt variant="small" color={t.inkFaint} style={{ width: 86 }}>{label}</Txt>
            <Txt variant="small" style={{ flex: 1, fontWeight: '500' }}>{value}</Txt>
          </View>
        ))}
        {daysLeft !== null && (
          <>
            <View style={[styles.rule, rule]} />
            <Txt variant="eyebrow" color={t.inkFaint}>Jadwal pengingat</Txt>
            <View style={{ flexDirection: 'row', marginTop: 10 }}>
              {STAGES.map(({ days, label }, index) => {
                const reached = daysLeft <= days;
                const color = days === 0 ? t.rust : t.amber;
                return (
                  <View key={days} accessible style={styles.stage}>
                    {index < STAGES.length - 1 && <View style={[styles.link, { backgroundColor: t.lineStrong }]} />}
                    <View style={[styles.dot, { borderColor: color, backgroundColor: reached ? color : t.card }]} />
                    <Txt variant="small" color={t.inkSoft} style={{ fontWeight: '600' }}>{label}</Txt>
                    {reached && (
                      <Txt variant="small" color={t.inkSoft}>{days === daysLeft ? 'hari ini' : 'lewat'}</Txt>
                    )}
                  </View>
                );
              })}
            </View>
          </>
        )}
      </View>
    </View>
  );
}

const styles = StyleSheet.create({
  sheet: { position: 'absolute', borderWidth: 1, borderRadius: 16 },
  paper: {
    borderWidth: 1, borderRadius: 16, padding: 20, transform: [{ rotate: '-1deg' }],
    boxShadow: '0 12px 28px -14px rgba(16, 28, 48, 0.35)'
  },
  top: { flexDirection: 'row', alignItems: 'center', justifyContent: 'space-between', gap: 12 },
  stamp: { borderWidth: 2, borderRadius: 6, paddingHorizontal: 9, paddingVertical: 2, transform: [{ rotate: '2deg' }] },
  rule: { borderTopWidth: 1, borderStyle: 'dashed', marginVertical: 14 },
  row: { flexDirection: 'row', gap: 12, marginBottom: 8 },
  stage: { flex: 1, alignItems: 'center', gap: 3 },
  dot: { width: 11, height: 11, borderRadius: 6, borderWidth: 2 },
  link: { position: 'absolute', top: 5, left: '72%', width: '56%', height: 1 }
});
