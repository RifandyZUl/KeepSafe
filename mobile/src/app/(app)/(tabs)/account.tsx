import { ScrollView } from 'react-native';
import { Button, Card, Txt } from '@/components/ui';
import { SERVER_URL } from '@/lib/api';
import { useSession } from '@/lib/session';
import { useTheme } from '@/lib/theme';

export default function Account() {
  const t = useTheme();
  const { session, signOut } = useSession();
  return (
    <ScrollView style={{ backgroundColor: t.canvas }} contentContainerStyle={{ padding: 18, gap: 18 }}>
      <Card style={{ gap: 4 }}>
        <Txt variant="strong">{session?.user.email}</Txt>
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
