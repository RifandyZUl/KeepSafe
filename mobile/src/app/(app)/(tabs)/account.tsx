import { ScrollView, View } from 'react-native';
import { Button, Card, Tile, Txt } from '@/components/ui';
import { SERVER_URL } from '@/lib/api';
import { useSession } from '@/lib/session';
import { useTheme } from '@/lib/theme';

export default function Account() {
  const t = useTheme();
  const { session, signOut } = useSession();
  return (
    <ScrollView style={{ backgroundColor: t.canvas }} contentContainerStyle={{ padding: 18, gap: 18 }}>
      <Card style={{ gap: 14 }}>
        <View style={{ flexDirection: 'row', alignItems: 'center', gap: 14 }}>
          <Tile icon="user" />
          <Txt variant="strong" style={{ flex: 1 }}>{session?.user.email}</Txt>
        </View>
        <Txt variant="small" color={t.inkSoft}>Zona waktu: {session?.user.timezone}</Txt>
        <Txt variant="small" color={t.inkSoft}>Server: {SERVER_URL}</Txt>
      </Card>
      <Txt variant="small" color={t.inkFaint}>
        Ganti kata sandi, ekspor data, dan hapus akun tersedia di versi web.
      </Txt>
      <Button label="Keluar" icon="log-out" secondary onPress={() => signOut()} />
    </ScrollView>
  );
}
