import { router, useLocalSearchParams } from 'expo-router';
import { useEffect } from 'react';
import { Image, View } from 'react-native';
import { formatDateOnly, formatDaysRemaining } from '#lib/format';
import { documentStatusInfo, WARRANTY_STATUS } from '#lib/labels';
import type { DocumentView, ItemView, Page, WarrantyView } from '#lib/types';
import { ArchiveCard } from '@/components/archive-card';
import { ReceiptUpload } from '@/components/receipt-upload';
import { Badge, Button, Card, Notice, Pending, Screen, Txt } from '@/components/ui';
import { SERVER_URL } from '@/lib/api';
import { useToken } from '@/lib/session';
import { useTheme } from '@/lib/theme';
import { useApi } from '@/lib/use-api';

export default function ItemDetail() {
  const t = useTheme();
  const id = encodeURIComponent(useLocalSearchParams<{ id: string }>().id);
  const item = useApi<ItemView>(`/items/${id}`);
  const warranties = useApi<Page<WarrantyView>>(`/warranties?item_id=${id}&limit=100`);
  const documents = useApi<Page<DocumentView>>(`/documents?item_id=${id}&limit=100`);
  const all = [item, warranties, documents];
  const error = all.find((part) => part.error)?.error ?? '';
  const refreshing = all.some((part) => part.refreshing);
  const token = useToken();
  const scanning = documents.data?.items.some((doc) => doc.status === 'scanning');
  const { reload } = documents;

  // Pemindaian virus biasanya selesai dalam beberapa detik.
  useEffect(() => {
    if (!scanning) return;
    const timer = setInterval(reload, 4000);
    return () => clearInterval(timer);
  }, [scanning, reload]);

  const refresh = () => all.forEach((part) => part.refresh());

  return (
    <Screen refreshing={refreshing} onRefresh={refresh}>
      {!item.data || !warranties.data || !documents.data ? (
        <Pending error={error} retry={refresh} busy={refreshing} />
      ) : (
        <>
          {!!error && <Notice tone="rust">{error}</Notice>}
          <ArchiveCard item={item.data} warranties={warranties.data.items} documents={documents.data.items} />
          <View style={{ gap: 10 }}>
            <Txt variant="heading">Garansi</Txt>
            {warranties.data.items.length === 0 && <Txt color={t.inkSoft}>Belum ada garansi.</Txt>}
            {warranties.data.items.map((w) => (
              <Card key={w.id} style={{ gap: 6 }}>
                <Txt variant="strong">{w.provider || 'Garansi tanpa nama penyedia'}</Txt>
                <Badge info={WARRANTY_STATUS[w.status]} />
                <Txt variant="small" color={t.inkSoft}>
                  {w.end_date ? `Berakhir ${formatDateOnly(w.end_date)} · ` : ''}
                  {formatDaysRemaining(w.days_remaining)}
                </Txt>
                {w.terms && <Txt variant="small" color={t.inkSoft}>{w.terms}</Txt>}
              </Card>
            ))}
            <Button
              label="Tambah garansi"
              icon="shield"
              secondary
              onPress={() => router.push({ pathname: '/warranties/new', params: { item_id: id } })}
            />
          </View>
          <View style={{ gap: 10 }}>
            <Txt variant="heading">Dokumen</Txt>
            {documents.data.items.length === 0 && <Txt color={t.inkSoft}>Belum ada dokumen.</Txt>}
            {documents.data.items.map((doc) => (
              <Card key={doc.id} style={{ gap: 6 }}>
                <Txt variant="strong">{doc.title}</Txt>
                <Badge info={documentStatusInfo(doc.status)} />
                {doc.original_filename && (
                  <Txt variant="small" color={t.inkSoft}>{doc.original_filename}</Txt>
                )}
                {doc.status === 'available' && doc.content_type?.startsWith('image/') && (
                  <Image
                    accessibilityLabel={`Foto ${doc.title}`}
                    source={{
                      uri: `${SERVER_URL}/api/v1/documents/${doc.id}/content`,
                      headers: { Authorization: `Bearer ${token}` }
                    }}
                    resizeMode="contain"
                    style={{ height: 420, borderRadius: 8, backgroundColor: t.muted }}
                  />
                )}
              </Card>
            ))}
            <ReceiptUpload item={item.data} onUploaded={reload} />
          </View>
        </>
      )}
    </Screen>
  );
}
