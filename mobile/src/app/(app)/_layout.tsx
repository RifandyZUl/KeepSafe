import { Stack } from 'expo-router';
import { DISPLAY_FONT, useTheme } from '@/lib/theme';

export default function AppLayout() {
  const t = useTheme();
  return (
    <Stack
      screenOptions={{
        headerStyle: { backgroundColor: t.bar },
        headerTintColor: '#ffffff',
        headerTitleStyle: { fontFamily: DISPLAY_FONT },
        contentStyle: { backgroundColor: t.canvas }
      }}
    >
      <Stack.Screen name="(tabs)" options={{ headerShown: false }} />
      <Stack.Screen name="items/[id]" options={{ title: 'Barang', headerBackTitle: 'Kembali' }} />
      <Stack.Screen name="items/new" options={{ title: 'Tambah barang', headerBackTitle: 'Batal' }} />
      <Stack.Screen name="warranties/new" options={{ title: 'Tambah garansi', headerBackTitle: 'Batal' }} />
    </Stack>
  );
}
