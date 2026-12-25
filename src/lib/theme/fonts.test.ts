import { describe, expect, it } from 'vitest';
import { FONT_PRESETS, resolveFontFamily } from './fonts';

describe('font presets', () => {
  it('exposes all 6 curated offline fonts', () => {
    expect(FONT_PRESETS.map((f) => f.id)).toEqual([
      'system',
      'inter',
      'manrope',
      'rubik',
      'lora',
      'jetbrains_mono',
    ]);
  });

  it('resolves exact @fontsource-variable family names with fallbacks', () => {
    expect(resolveFontFamily('system')).toContain('Segoe UI Variable');
    expect(resolveFontFamily('inter')).toContain("'Inter Variable'");
    expect(resolveFontFamily('manrope')).toContain("'Manrope Variable'");
    expect(resolveFontFamily('rubik')).toContain("'Rubik Variable'");
    expect(resolveFontFamily('lora')).toContain("'Lora Variable'");
    expect(resolveFontFamily('jetbrains_mono')).toContain("'JetBrains Mono Variable'");
  });
});
