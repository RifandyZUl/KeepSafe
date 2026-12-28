import { Directory, File, Paths } from 'expo-file-system';
import { Link } from 'expo-router';
import * as Sharing from 'expo-sharing';
import { useState } from 'react';
import { Image } from 'react-native';
import { categoryLabel, documentStatusInfo } from '#lib/labels';
import type { DocumentView } from '#lib/types';
import { SERVER_URL } from '@/lib/api';
import { useToken } from '@/lib/session';
import { useTheme } from '@/lib/theme';
import { useSubmit } from '@/lib/use-api';
import { Badge, Button, Card, Notice, Txt } from './ui';

/** `inItem`: di halaman barangnya sendiri, jadi foto langsung tampil dan tautan barang tidak perlu. */
export function DocumentCard({ doc, inItem = false }: { doc: DocumentView; inItem?: boolean }) {
  const t = useTheme();
  const headers = { Authorization: `Bearer ${useToken()}` };
  const { busy, error, submit } = useSubmit();
  const [shown, setShown] = useState(inItem);
  const url = `${SERVER_URL}/api/v1/documents/${doc.id}/content`;
  const available = doc.status === 'available';
  const isImage = !!doc.content_type?.startsWith('image/');

  const openFile = () =>
    submit(async () => {
      // Salinan sebelumnya dihapus agar dokumen pribadi tidak menumpuk di ponsel.
      const folder = new Directory(Paths.cache, 'dokumen');
      if (folder.exists) folder.delete();
      folder.create();
      const name = (doc.original_filename ?? 'dokumen.pdf').replace(/[^\w.-]+/g, '_');
      const file = await File.downloadFileAsync(url, new File(folder, name), { headers }).catch(() => {
        throw new Error('Berkas gagal diunduh. Tarik layar ke bawah untuk memuat ulang, lalu coba lagi.');
      });
      await Sharing.shareAsync(file.uri, { mimeType: doc.content_type ?? undefined, dialogTitle: doc.title });
    });

  return (
    <Card style={{ gap: 6 }}>
      <Txt variant="strong">{doc.title}</Txt>
      <Badge info={documentStatusInfo(doc.status)} />
      <Txt variant="small" color={t.inkSoft}>
        {[categoryLabel(doc.category), doc.original_filename].filter(Boolean).join(' · ')}
      </Txt>
      {!inItem && doc.item_id && (
        <Link href={{ pathname: '/items/[id]', params: { id: doc.item_id } }}>
          <Txt variant="small" color={t.accent} style={{ fontWeight: '600' }}>Barang: {doc.item_name}</Txt>
        </Link>
      )}
      {!!error && <Notice tone="rust">{error}</Notice>}
      {available && isImage && shown && (
        <Image
          accessibilityLabel={`Foto ${doc.title}`}
          source={{ uri: url, headers }}
          resizeMode="contain"
          style={{ height: 420, borderRadius: 8, backgroundColor: t.muted }}
        />
      )}
      {available && isImage && !inItem && (
        <Button
          label={shown ? 'Tutup foto' : 'Lihat foto'}
          hint={doc.title}
          icon="image"
          secondary
          onPress={() => setShown(!shown)}
        />
      )}
      {available && !isImage && (
        <Button
          label={busy ? 'Mengunduh…' : 'Buka berkas'}
          hint={doc.title}
          icon="file-text"
          secondary
          busy={busy}
          onPress={openFile}
        />
      )}
    </Card>
  );
}
