import { useState } from 'react';
import { Image, KeyboardAvoidingView, Pressable, ScrollView, StyleSheet, View } from 'react-native';
import { SafeAreaView } from 'react-native-safe-area-context';
import { Button, Field, Notice, Txt } from '@/components/ui';
import { DEMO_LOGIN, SERVER_URL } from '@/lib/api';
import { useSession } from '@/lib/session';
import { DISPLAY_FONT, useTheme } from '@/lib/theme';

export default function SignIn() {
  const t = useTheme();
  const { signIn, expired } = useSession();
  const [email, setEmail] = useState(DEMO_LOGIN?.email ?? '');
  const [password, setPassword] = useState(DEMO_LOGIN?.password ?? '');
  const [visible, setVisible] = useState(false);
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);

  async function submit() {
    if (!email.trim() || !password) {
      setError('Isi email dan kata sandi terlebih dahulu.');
      return;
    }
    setBusy(true);
    setError('');
    try {
      await signIn(email.trim(), password);
    } catch (cause) {
      setError((cause as Error).message);
      setBusy(false);
    }
  }

  return (
    <View style={{ flex: 1, backgroundColor: t.bar }}>
      <SafeAreaView edges={['top']} style={styles.bar}>
        <Image source={require('../../assets/icon-foreground.png')} style={styles.logo} accessible={false} />
        <Txt color="#ffffff" style={styles.brand}>KeepSafe</Txt>
      </SafeAreaView>
      <KeyboardAvoidingView behavior="padding" style={[styles.sheet, { backgroundColor: t.canvas }]}>
        <ScrollView keyboardShouldPersistTaps="handled" contentContainerStyle={styles.form}>
          <View>
            <Txt variant="eyebrow" color={t.accent}>Selamat datang kembali</Txt>
            <Txt variant="title">Masuk ke arsip Anda</Txt>
          </View>
          {expired && <Notice tone="amber">Sesi Anda sudah berakhir. Silakan masuk lagi.</Notice>}
          {DEMO_LOGIN && (
            <Notice>Ini demo dengan data contoh yang hanya bisa dilihat. Akun demo sudah terisi, tinggal tekan Masuk.</Notice>
          )}
          {!!error && <Notice tone="rust">{error}</Notice>}
          <Field
            label="Email"
            value={email}
            onChangeText={setEmail}
            autoCapitalize="none"
            autoCorrect={false}
            autoComplete="email"
            keyboardType="email-address"
          />
          <Field
            label="Kata sandi"
            value={password}
            onChangeText={setPassword}
            secureTextEntry={!visible}
            autoCapitalize="none"
            autoComplete="current-password"
            onSubmitEditing={submit}
          />
          <Pressable accessibilityRole="button" onPress={() => setVisible(!visible)} hitSlop={12} style={{ alignSelf: 'flex-start' }}>
            <Txt variant="small" color={t.accent} style={{ fontWeight: '600' }}>
              {visible ? 'Sembunyikan kata sandi' : 'Tampilkan kata sandi'}
            </Txt>
          </Pressable>
          <Button label={busy ? 'Menghubungi server…' : 'Masuk'} busy={busy} onPress={submit} />
          <Txt variant="small" color={t.inkFaint} style={{ textAlign: 'center' }}>
            Server: {SERVER_URL.replace(/^https?:\/\//, '')}
          </Txt>
        </ScrollView>
      </KeyboardAvoidingView>
    </View>
  );
}

const styles = StyleSheet.create({
  bar: { flexDirection: 'row', alignItems: 'center', justifyContent: 'center', gap: 4, paddingVertical: 20 },
  logo: { width: 76, height: 76 },
  brand: { fontFamily: DISPLAY_FONT, fontSize: 30, lineHeight: 38 },
  sheet: { flex: 1, borderTopLeftRadius: 24, borderTopRightRadius: 24, overflow: 'hidden' },
  form: { padding: 24, gap: 18 }
});
