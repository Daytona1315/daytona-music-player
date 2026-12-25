import { describe, expect, it } from 'vitest';
import { PALETTE_PRESETS, hexIsDark, resolvePalette } from './palettes';

describe('color palettes', () => {
  it('exposes all 7 curated palettes', () => {
    expect(PALETTE_PRESETS.map((p) => p.id)).toEqual([
      'liquid_lava',
      'deep_forest',
      'thorn_crown',
      'deep_ocean',
      'espresso',
      'fairy',
      'cove',
    ]);
  });

  it('resolves exact screenshot HEX codes for all curated palettes', () => {
    const lava = resolvePalette({ kind: 'preset', preset: 'liquid_lava' });
    expect(lava.background).toBe('#151419');
    expect(lava.accent).toBe('#F56E0F');
    expect(lava.textPrimary).toBe('#FBFBFB');

    const forest = resolvePalette({ kind: 'preset', preset: 'deep_forest' });
    expect(forest.background).toBe('#051F20');
    expect(forest.accent).toBe('#8EB69B');
    expect(forest.textPrimary).toBe('#DAF1DE');

    const thorn = resolvePalette({ kind: 'preset', preset: 'thorn_crown' });
    expect(thorn.background).toBe('#2D1036');
    expect(thorn.pill).toBe('#6B0733');
    expect(thorn.accent).toBe('#D97352');

    const ocean = resolvePalette({ kind: 'preset', preset: 'deep_ocean' });
    expect(ocean.background).toBe('#0D2B45');
    expect(ocean.pill).toBe('#1E5A6E');
    expect(ocean.accent).toBe('#DCC8AA');

    const espresso = resolvePalette({ kind: 'preset', preset: 'espresso' });
    expect(espresso.background).toBe('#211B1A');
    expect(espresso.surface).toBe('#382A28');
    expect(espresso.pill).toBe('#60433D');
    expect(espresso.accent).toBe('#C1A094');
    expect(espresso.textPrimary).toBe('#E8D8CE');
    expect(espresso.textMuted).toBe('#916B60');

    const fairy = resolvePalette({ kind: 'preset', preset: 'fairy' });
    expect(fairy.polarity).toBe('dark');
    expect(fairy.accent).toBe('#A163F7');

    const cove = resolvePalette({ kind: 'preset', preset: 'cove' });
    expect(cove.polarity).toBe('light');
    expect(cove.pill).toBe('#FFE3B3');
    expect(cove.accent).toBe('#006BBB');
  });

  it('derives polarity and foreground contrast for custom 3-color pairs', () => {
    expect(hexIsDark('#151419')).toBe(true);
    expect(hexIsDark('#FBFBFB')).toBe(false);

    const customLight = resolvePalette({
      kind: 'custom',
      background: '#F6F4EF',
      accent: '#2563EB',
      text: '#1F1D1A',
    });
    expect(customLight.polarity).toBe('light');
    expect(customLight.accentForeground).toBe('#FBFBFB');
  });
});
