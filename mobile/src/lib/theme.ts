import { useColorScheme } from 'react-native';
import type { Tone } from '#lib/labels';

// Warna yang sama dengan token di frontend/src/app.css.
const light = {
  canvas: '#ffffff', muted: '#f2f5f8', card: '#ffffff', field: '#ffffff',
  ink: '#16233a', inkSoft: '#465469', inkFaint: '#5b687c',
  brand: '#1c365d', brandSoft: '#e4f4f1', onBrand: '#ffffff', accent: '#0a7c72',
  amber: '#925314', amberStrong: '#6a3c0d', amberSoft: '#fdf1df',
  rust: '#a3301f', rustStrong: '#6f2116', rustSoft: '#fce9e5',
  sky: '#2d566b', skyStrong: '#1e3c4c', skySoft: '#e5f0f7',
  line: '#dde3ea', lineStrong: '#8794a7', bar: '#0b4f49'
};
const dark: typeof light = {
  canvas: '#0f1722', muted: '#1e2a3a', card: '#172130', field: '#111b28',
  ink: '#e8edf4', inkSoft: '#b8c3d1', inkFaint: '#98a6b8',
  brand: '#4fd1bf', brandSoft: '#15393a', onBrand: '#06231f', accent: '#4fd1bf',
  amber: '#f0b35e', amberStrong: '#f8d9a8', amberSoft: '#3a2b14',
  rust: '#f79a8b', rustStrong: '#fbcbc2', rustSoft: '#43201c',
  sky: '#8fc6e4', skyStrong: '#c8e4f3', skySoft: '#173345',
  line: '#2c3a4e', lineStrong: '#64748b', bar: '#123c3b'
};

export type Theme = typeof light;
export const DISPLAY_FONT = 'Fraunces_600SemiBold';

export function useTheme(): Theme {
  return useColorScheme() === 'dark' ? dark : light;
}

export function toneColors(t: Theme, tone: Tone) {
  return {
    brand: { text: t.brand, border: t.brand, soft: t.brandSoft },
    amber: { text: t.amberStrong, border: t.amber, soft: t.amberSoft },
    rust: { text: t.rustStrong, border: t.rust, soft: t.rustSoft },
    muted: { text: t.inkSoft, border: t.lineStrong, soft: t.muted },
    sky: { text: t.skyStrong, border: t.sky, soft: t.skySoft }
  }[tone];
}
