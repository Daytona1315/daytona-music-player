import type { FontPreset } from '$lib/bindings';

export interface FontPresetDescriptor {
  id: FontPreset;
  family: string;
}

const SYSTEM_STACK =
  "'Segoe UI Variable Display', 'Segoe UI Variable Text', 'Segoe UI', system-ui, -apple-system, BlinkMacSystemFont, sans-serif";

export const FONT_PRESETS: readonly FontPresetDescriptor[] = [
  { id: 'system', family: SYSTEM_STACK },
  { id: 'inter', family: `'Inter Variable', ${SYSTEM_STACK}` },
  { id: 'manrope', family: `'Manrope Variable', ${SYSTEM_STACK}` },
  { id: 'rubik', family: `'Rubik Variable', ${SYSTEM_STACK}` },
  { id: 'lora', family: `'Lora Variable', Georgia, 'Times New Roman', serif` },
  { id: 'jetbrains_mono', family: `'JetBrains Mono Variable', Consolas, ui-monospace, monospace` },
];

const FONT_MAP: Record<FontPreset, string> = {
  system: SYSTEM_STACK,
  inter: `'Inter Variable', ${SYSTEM_STACK}`,
  manrope: `'Manrope Variable', ${SYSTEM_STACK}`,
  rubik: `'Rubik Variable', ${SYSTEM_STACK}`,
  lora: `'Lora Variable', Georgia, 'Times New Roman', serif`,
  jetbrains_mono: `'JetBrains Mono Variable', Consolas, ui-monospace, monospace`,
};

export function resolveFontFamily(preset: FontPreset): string {
  return FONT_MAP[preset];
}
