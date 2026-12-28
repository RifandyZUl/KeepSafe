import Feather from '@expo/vector-icons/Feather';
import { Link, type Href } from 'expo-router';
import type { ComponentProps, ReactNode } from 'react';
import {
  ActivityIndicator, KeyboardAvoidingView, Pressable, RefreshControl, ScrollView, StyleSheet, Text, TextInput, View,
  type TextInputProps, type TextProps, type ViewProps
} from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import type { StatusInfo, Tone } from '#lib/labels';
import { DISPLAY_FONT, toneColors, useTheme } from '@/lib/theme';

export type FeatherName = ComponentProps<typeof Feather>['name'];

const VARIANTS = {
  title: { fontFamily: DISPLAY_FONT, fontSize: 28, lineHeight: 34 },
  heading: { fontFamily: DISPLAY_FONT, fontSize: 21, lineHeight: 27 },
  strong: { fontSize: 16, lineHeight: 22, fontWeight: '600' },
  body: { fontSize: 15, lineHeight: 22 },
  small: { fontSize: 13, lineHeight: 18 },
  eyebrow: { fontSize: 11, lineHeight: 16, fontWeight: '700', letterSpacing: 1.6, textTransform: 'uppercase' }
} as const;

export function Txt({
  variant = 'body', color, style, ...props
}: TextProps & { variant?: keyof typeof VARIANTS; color?: string }) {
  const t = useTheme();
  const heading = variant === 'title' || variant === 'heading';
  return (
    <Text
      accessibilityRole={heading ? 'header' : undefined}
      style={[VARIANTS[variant], { color: color ?? t.ink }, style]}
      {...props}
    />
  );
}

export function Card({ style, ...props }: ViewProps) {
  const t = useTheme();
  return <View style={[styles.card, { backgroundColor: t.card, borderColor: t.line }, style]} {...props} />;
}

/** Kotak kecil berwarna di awal baris: ikon, atau angka lewat `children`. */
export function Tile({
  icon, tone = 'brand', children
}: { icon?: FeatherName; tone?: Tone; children?: ReactNode }) {
  const c = toneColors(useTheme(), tone);
  return (
    <View style={[styles.tile, { backgroundColor: c.soft }]}>
      {icon ? <Feather name={icon} size={20} color={c.text} /> : children}
    </View>
  );
}

/** Kartu yang membuka halaman lain, dengan panah di ujungnya. */
export function LinkCard({ href, tile, children }: { href: Href; tile: ReactNode; children: ReactNode }) {
  const t = useTheme();
  return (
    <Link href={href} asChild>
      <Pressable accessibilityRole="link">
        {({ pressed }) => (
          <Card style={[styles.row, pressed && { backgroundColor: t.muted }]}>
            {tile}
            <View style={{ flex: 1, gap: 3 }}>{children}</View>
            <Feather name="chevron-right" size={20} color={t.inkFaint} />
          </Card>
        )}
      </Pressable>
    </Link>
  );
}

export function Empty({ icon, title, children }: { icon: FeatherName; title: string; children: ReactNode }) {
  const t = useTheme();
  return (
    <Card style={{ alignItems: 'center', gap: 10, paddingVertical: 32, borderStyle: 'dashed' }}>
      <Tile icon={icon} tone="muted" />
      <Txt variant="heading" style={{ textAlign: 'center' }}>{title}</Txt>
      <Txt color={t.inkSoft} style={{ textAlign: 'center' }}>{children}</Txt>
    </Card>
  );
}

export function Badge({ info }: { info: StatusInfo }) {
  const c = toneColors(useTheme(), info.tone);
  return (
    <View style={[styles.badge, { backgroundColor: c.soft, borderColor: c.border }]}>
      <Txt variant="small" color={c.text} style={{ fontWeight: '600' }}>{info.label}</Txt>
    </View>
  );
}

export function Button({
  label, hint, icon, busy, onPress, secondary
}: { label: string; hint?: string; icon?: FeatherName; busy?: boolean; onPress: () => void; secondary?: boolean }) {
  const t = useTheme();
  const color = secondary ? t.brand : t.onBrand;
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityHint={hint}
      accessibilityState={{ busy, disabled: busy }}
      disabled={busy}
      onPress={onPress}
      style={({ pressed }) => [
        styles.button,
        { borderColor: secondary ? t.lineStrong : t.brand, opacity: pressed || busy ? 0.7 : 1 },
        !secondary && { backgroundColor: t.brand }
      ]}
    >
      {busy ? <ActivityIndicator color={color} /> : icon && <Feather name={icon} size={18} color={color} />}
      <Txt variant="strong" color={color}>{label}</Txt>
    </Pressable>
  );
}

export function Field({
  label, error, optional, children, ...input
}: TextInputProps & { label: string; error?: string; optional?: boolean; children?: ReactNode }) {
  const t = useTheme();
  return (
    <View style={{ gap: 6 }}>
      <Txt variant="small" style={{ fontWeight: '600' }}>
        {label}
        {optional && <Txt variant="small" color={t.inkFaint}> (opsional)</Txt>}
      </Txt>
      {children ?? (
        <TextInput
          accessibilityLabel={label}
          accessibilityHint={error}
          style={[
            styles.input,
            input.multiline && { minHeight: 96, paddingVertical: 12, textAlignVertical: 'top' },
            { borderColor: error ? t.rust : t.lineStrong, backgroundColor: t.field, color: t.ink }
          ]}
          {...input}
        />
      )}
      {!!error && <Txt variant="small" color={t.rust}>{error}</Txt>}
    </View>
  );
}

/** Layar formulir di bawah bilah judul; tombol simpan tetap terjangkau saat papan ketik terbuka. */
export function FormScreen({ children }: { children: ReactNode }) {
  const t = useTheme();
  const { top } = useSafeAreaInsets();
  return (
    <KeyboardAvoidingView behavior="padding" keyboardVerticalOffset={top + 56} style={{ flex: 1, backgroundColor: t.canvas }}>
      <ScrollView keyboardShouldPersistTaps="handled" contentContainerStyle={styles.screen}>
        {children}
      </ScrollView>
    </KeyboardAvoidingView>
  );
}

export function Notice({ children, tone = 'sky' }: { children: ReactNode; tone?: 'sky' | 'amber' | 'rust' }) {
  const c = toneColors(useTheme(), tone);
  return (
    <View accessibilityLiveRegion="polite" style={[styles.notice, { backgroundColor: c.soft, borderColor: c.border }]}>
      <Txt variant="small" color={c.text}>{children}</Txt>
    </View>
  );
}

/** Isi layar saat data belum ada: memuat, atau pesan gagal dengan tombol ulang. */
export function Pending({ error, retry, busy }: { error: string; retry: () => void; busy: boolean }) {
  const t = useTheme();
  if (!error) return <ActivityIndicator accessibilityLabel="Memuat" color={t.brand} style={{ marginTop: 48 }} />;
  return (
    <View style={{ gap: 14 }}>
      <Notice tone="rust">{error}</Notice>
      <Button label="Coba lagi" icon="refresh-cw" secondary busy={busy} onPress={retry} />
    </View>
  );
}

export function Screen({
  children, refreshing, onRefresh
}: { children: ReactNode; refreshing: boolean; onRefresh: () => void }) {
  const t = useTheme();
  return (
    <ScrollView
      style={{ backgroundColor: t.canvas }}
      contentContainerStyle={styles.screen}
      contentInsetAdjustmentBehavior="automatic"
      refreshControl={
        <RefreshControl refreshing={refreshing} onRefresh={onRefresh} tintColor={t.brand} colors={[t.brand]} />
      }
    >
      {children}
    </ScrollView>
  );
}

const styles = StyleSheet.create({
  screen: { padding: 18, paddingBottom: 40, gap: 18 },
  card: { borderWidth: 1, borderRadius: 16, padding: 16 },
  row: { flexDirection: 'row', alignItems: 'center', gap: 14 },
  tile: { width: 46, height: 46, borderRadius: 12, alignItems: 'center', justifyContent: 'center' },
  badge: { alignSelf: 'flex-start', borderWidth: 1, borderRadius: 99, paddingHorizontal: 10, paddingVertical: 2 },
  button: {
    minHeight: 48, borderWidth: 1, borderRadius: 12, paddingHorizontal: 18,
    flexDirection: 'row', alignItems: 'center', justifyContent: 'center', gap: 8
  },
  input: { minHeight: 50, borderWidth: 1, borderRadius: 12, paddingHorizontal: 14, fontSize: 16 },
  notice: { borderWidth: 1, borderRadius: 10, padding: 12 }
});
