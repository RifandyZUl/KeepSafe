import { File } from 'expo-file-system';
import * as ImagePicker from 'expo-image-picker';
import { useState } from 'react';
import { Image, View } from 'react-native';
import type { DocumentView, ItemView } from '#lib/types';
import { ApiError } from '@/lib/api';
import { useSend, useSubmit } from '@/lib/use-api';
import { Button, Notice } from './ui';

interface Photo {
  uri: string;
  name: string;
  /** Membuat "Kirim ulang" melanjutkan dokumen yang sama, bukan membuat dokumen baru. */
  key: string;
}

const OPTIONS: ImagePicker.ImagePickerOptions = {
  mediaTypes: 'images',
  quality: 0.7,
  // API hanya menerima JPEG dan PNG, sedangkan iPhone menyimpan HEIC.
  preferredAssetRepresentationMode: ImagePicker.UIImagePickerPreferredAssetRepresentationMode.Compatible
};

export function ReceiptUpload({ item, onUploaded }: { item: ItemView; onUploaded: () => void }) {
  const send = useSend();
  const { busy, error, submit } = useSubmit();
  const [photo, setPhoto] = useState<Photo | null>(null);

  // shortcut: Android bisa menutup aplikasi saat kamera terbuka di ponsel dengan memori kecil,
  // lalu fotonya harus diulang; pakai `getPendingResultAsync` kalau ini sering terjadi.
  const pick = (source: 'camera' | 'library') =>
    submit(async () => {
      if (source === 'camera' && !(await ImagePicker.requestCameraPermissionsAsync()).granted) {
        throw new Error('KeepSafe belum diizinkan memakai kamera. Izinkan lewat pengaturan ponsel.');
      }
      const result = await (source === 'camera'
        ? ImagePicker.launchCameraAsync(OPTIONS)
        : ImagePicker.launchImageLibraryAsync(OPTIONS));
      const asset = result.assets?.[0];
      if (!asset) return;
      const picked = {
        uri: asset.uri,
        name: asset.fileName ?? 'nota.jpg',
        key: `mobile-${Date.now()}-${Math.random().toString(36).slice(2)}`
      };
      setPhoto(picked);
      await upload(picked);
    });

  async function upload({ uri, name, key }: Photo) {
    const bytes = await new File(uri).bytes();
    const document = await send<DocumentView>('/documents', {
      json: { title: `Nota ${item.name}`, category: 'receipt', item_id: item.id },
      headers: { 'Idempotency-Key': key }
    });
    try {
      await send(`/documents/${document.id}/content`, {
        bytes,
        headers: { 'X-File-Name': encodeURIComponent(name) }
      });
    } catch (cause) {
      const status = cause instanceof ApiError ? cause.status : 0;
      // 409: kiriman sebelumnya ternyata sudah sampai, hanya jawabannya yang hilang.
      if (status !== 409) {
        // Berkas yang ditolak tidak akan diterima walau dikirim ulang.
        if (status === 413 || status === 415) setPhoto(null);
        throw cause;
      }
    }
    setPhoto(null);
    onUploaded();
  }

  return (
    <View style={{ gap: 10 }}>
      {!!error && <Notice tone="rust">{error}</Notice>}
      {photo && (
        <>
          <Image
            accessibilityLabel="Foto yang akan dikirim"
            source={{ uri: photo.uri }}
            resizeMode="contain"
            style={{ height: 220 }}
          />
          <Button
            label={busy ? 'Mengirim foto…' : 'Kirim ulang'}
            icon="upload"
            busy={busy}
            onPress={() => submit(() => upload(photo))}
          />
        </>
      )}
      {!(photo && busy) && (
        <>
          <Button label="Potret nota" icon="camera" busy={busy} secondary={!!photo} onPress={() => pick('camera')} />
          <Button label="Pilih dari galeri" icon="image" busy={busy} secondary onPress={() => pick('library')} />
        </>
      )}
    </View>
  );
}
