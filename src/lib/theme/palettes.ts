import type { PalettePreset, PaletteSetting } from '$lib/bindings';

export interface ResolvedPalette {
  polarity: 'dark' | 'light';
  background: string;
  surface: string;
  pill: string;
  accent: string;
  accentForeground: string;
  textPrimary: string;
  textSecondary: string;
  textMuted: string;
}

export interface PalettePresetDescriptor {
  id: PalettePreset;
  swatches: readonly [string, string, string, string];
}

export const PALETTE_PRESETS: readonly PalettePresetDescriptor[] = [
  { id: 'liquid_lava', swatches: ['#151419', '#262626', '#F56E0F', '#FBFBFB'] },
  { id: 'deep_forest', swatches: ['#051F20', '#163B32', '#8EB69B', '#DAF1DE'] },
  { id: 'thorn_crown', swatches: ['#2D1036', '#6B0733', '#D97352', '#6850AD'] },
  { id: 'deep_ocean', swatches: ['#0D2B45', '#1E5A6E', '#DCC8AA', '#B7D4E6'] },
  { id: 'espresso', swatches: ['#211B1A', '#382A28', '#C1A094', '#E8D8CE'] },
  { id: 'fairy', swatches: ['#242E42', '#A163F7', '#6F88FC', '#45E3FF'] },
  { id: 'cove', swatches: ['#FFFBF4', '#FFE3B3', '#006BBB', '#30A0E0'] },
];

const FIXED_PRESETS: Record<PalettePreset, ResolvedPalette> = {
  liquid_lava: {
    polarity: 'dark',
    background: '#151419', // Dark Void
    surface: '#1B1B1E', // Gluon Grey
    pill: '#262626', // Slate Grey
    accent: '#F56E0F', // Liquid Lava
    accentForeground: '#FBFBFB', // Snow
    textPrimary: '#FBFBFB', // Snow
    textSecondary: '#878787', // Dusty Grey
    textMuted: '#6A6A6E',
  },
  deep_forest: {
    polarity: 'dark',
    background: '#051F20',
    surface: '#0B2B26',
    pill: '#163B32',
    accent: '#8EB69B',
    accentForeground: '#051F20',
    textPrimary: '#DAF1DE',
    textSecondary: '#8EB69B',
    textMuted: '#4C7A69',
  },
  thorn_crown: {
    polarity: 'dark',
    background: '#2D1036', // Thorn Crown
    surface: '#3D1036',
    pill: '#6B0733', // Blood Bargain
    accent: '#D97352', // Fae Fruit
    accentForeground: '#2D1036',
    textPrimary: '#FAF0EC',
    textSecondary: '#C0B0E6', // Readable Opal (#6850AD)
    textMuted: '#8B74B8',
  },
  deep_ocean: {
    polarity: 'dark',
    background: '#0D2B45', // Deep ocean
    surface: '#143E59',
    pill: '#1E5A6E', // Ocean teal
    accent: '#DCC8AA', // Sandy beige
    accentForeground: '#0D2B45',
    textPrimary: '#EBF4FA',
    textSecondary: '#B7D4E6', // Light sky
    textMuted: '#6BA7A0', // Seafoam
  },
  espresso: {
    polarity: 'dark',
    background: '#211B1A',
    surface: '#382A28',
    pill: '#60433D',
    accent: '#C1A094',
    accentForeground: '#211B1A',
    textPrimary: '#E8D8CE',
    textSecondary: '#C1A094',
    textMuted: '#916B60',
  },
  fairy: {
    polarity: 'dark',
    background: '#242E42',
    surface: '#2D3A52',
    pill: '#384866',
    accent: '#A163F7',
    accentForeground: '#FFFDF2',
    textPrimary: '#FFFDF2',
    textSecondary: '#9CB2FF', // Luminous readable tint of #6F88FC
    textMuted: '#6BCFE6', // Softened tint of #45E3FF
  },
  cove: {
    polarity: 'light',
    background: '#FFFBF4',
    surface: '#FFF3DC',
    pill: '#FFE3B3',
    accent: '#006BBB',
    accentForeground: '#FFFFFF',
    textPrimary: '#14273D',
    textSecondary: '#2D587A',
    textMuted: '#5D84A1',
  },
};

export function hexIsDark(hex: string): boolean {
  const digits = hex.trim().replace(/^#/, '');
  if (digits.length !== 6) {
    return true;
  }
  const r = Number.parseInt(digits.slice(0, 2), 16);
  const g = Number.parseInt(digits.slice(2, 4), 16);
  const b = Number.parseInt(digits.slice(4, 6), 16);
  if (Number.isNaN(r) || Number.isNaN(g) || Number.isNaN(b)) {
    return true;
  }
  const luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
  return luma < 140;
}

export function resolvePalette(setting: PaletteSetting): ResolvedPalette {
  if (setting.kind === 'preset') {
    return FIXED_PRESETS[setting.preset];
  }

  if (setting.kind === 'custom') {
    const isDarkBg = hexIsDark(setting.background);
    const isDarkAccent = hexIsDark(setting.accent);
    const mixBase = isDarkBg ? '#FFFFFF' : '#000000';

    return {
      polarity: isDarkBg ? 'dark' : 'light',
      background: setting.background,
      surface: `color-mix(in srgb, ${setting.background} 86%, ${mixBase})`,
      pill: `color-mix(in srgb, ${setting.background} 76%, ${mixBase})`,
      accent: setting.accent,
      accentForeground: isDarkAccent ? '#FBFBFB' : '#151419',
      textPrimary: setting.text,
      textSecondary: `color-mix(in srgb, ${setting.text} 68%, ${setting.background})`,
      textMuted: `color-mix(in srgb, ${setting.text} 46%, ${setting.background})`,
    };
  }

  return FIXED_PRESETS.liquid_lava;
}
