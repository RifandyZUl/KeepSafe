import type { DocumentView, Page } from '#lib/types';
import { DocumentCard } from '@/components/document-card';
import { Empty, Notice, Pending, Screen, Txt } from '@/components/ui';
import { useTheme } from '@/lib/theme';
import { useApi } from '@/lib/use-api';

// shortcut: hanya 100 dokumen terbaru; tambahkan `next_cursor` begitu ada arsip yang lebih besar.
const LIMIT = 100;

export default function Documents() {
  const t = useTheme();
  const { data, error, refreshing, refresh } = useApi<Page<DocumentView>>(`/documents?limit=${LIMIT}`);

  return (
    <Screen refreshing={refreshing} onRefresh={refresh}>
      <Txt color={t.inkSoft}>Untuk menambah nota, buka barangnya lalu tekan Potret nota.</Txt>
      {!data ? (
        <Pending error={error} retry={refresh} busy={refreshing} />
      ) : (
        <>
          {!!error && <Notice tone="rust">{error}</Notice>}
          {data.items.length === 0 && (
            <Empty icon="file-text" title="Belum ada dokumen">Foto nota yang Anda kirim akan terkumpul di sini.</Empty>
          )}
          {data.items.map((doc) => <DocumentCard key={doc.id} doc={doc} />)}
          {data.next_cursor && (
            <Txt variant="small" color={t.inkFaint}>
              Menampilkan {LIMIT} dokumen terbaru. Yang lebih lama ada di web.
            </Txt>
          )}
        </>
      )}
    </Screen>
  );
}
