import Feather from '@expo/vector-icons/Feather';
import { Tabs } from 'expo-router';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import type { FeatherName } from '@/components/ui';
import { DISPLAY_FONT, useTheme } from '@/lib/theme';

const TABS: { name: string; title: string; icon: FeatherName }[] = [
  { name: 'index', title: 'Dasbor', icon: 'archive' },
  { name: 'items', title: 'Barang', icon: 'box' },
  { name: 'reminders', title: 'Pengingat', icon: 'bell' },
  { name: 'account', title: 'Akun', icon: 'user' }
];

export default function TabsLayout() {
  const t = useTheme();
  const { bottom } = useSafeAreaInsets();
  return (
    <Tabs
      screenOptions={{
        headerStyle: { backgroundColor: t.bar },
        headerTintColor: '#ffffff',
        headerTitleStyle: { fontFamily: DISPLAY_FONT, fontSize: 20 },
        tabBarActiveTintColor: t.brand,
        tabBarInactiveTintColor: t.inkFaint,
        tabBarLabelStyle: { fontSize: 11 },
        // Tinggi bawaan (49) memotong label di bawah ikon.
        tabBarStyle: { height: 60 + bottom, backgroundColor: t.card, borderTopColor: t.line },
        sceneStyle: { backgroundColor: t.canvas }
      }}
    >
      {TABS.map(({ name, title, icon }) => (
        <Tabs.Screen
          key={name}
          name={name}
          options={{ title, tabBarIcon: ({ focused, size }) => <Feather name={icon} color={focused ? t.brand : t.inkFaint} size={size} /> }}
        />
      ))}
    </Tabs>
  );
}
