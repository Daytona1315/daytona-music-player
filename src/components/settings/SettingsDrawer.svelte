<script lang="ts">
  import type { CornerStyle, FontPreset, Language, PalettePreset } from '$lib/bindings';
  import { t } from '$lib/i18n/index.svelte';
  import { appState } from '$lib/state/app.svelte';
  import { FONT_PRESETS } from '$lib/theme/fonts';
  import { PALETTE_PRESETS } from '$lib/theme/palettes';
  import SelectField, { type SelectOption } from '../ui/SelectField.svelte';

  interface Props {
    open: boolean;
    onClose: () => void;
  }

  let { open, onClose }: Props = $props();

  let customExpanded = $state(false);
  let customBg = $state('#151419');
  let customAccent = $state('#F56E0F');
  let customText = $state('#FBFBFB');
  let customError = $state<string | null>(null);

  function safePickerHex(raw: string, fallback: string): string {
    return /^#[0-9a-fA-F]{6}$/.test(raw.trim()) ? raw.trim() : fallback;
  }

  $effect(() => {
    if (!open) {
      customExpanded = false;
      customError = null;
      return;
    }

    const current = appState.resolvedPalette;
    if (appState.settings.palette.kind === 'custom') {
      customExpanded = true;
      customBg = appState.settings.palette.background;
      customAccent = appState.settings.palette.accent;
      customText = appState.settings.palette.text;
    } else {
      customBg = current.background;
      customAccent = current.accent;
      customText = current.textPrimary;
    }
  });

  // Bubble-phase Escape so an open SelectField (capture-phase) closes first before the drawer itself
  $effect(() => {
    if (!open) return;

    const handleKeydown = (event: KeyboardEvent): void => {
      if (event.key === 'Escape' && !event.defaultPrevented) {
        event.preventDefault();
        onClose();
      }
    };

    window.addEventListener('keydown', handleKeydown);
    return () => window.removeEventListener('keydown', handleKeydown);
  });

  const fontLabelKey: Record<
    FontPreset,
    | 'settings.font.system'
    | 'settings.font.inter'
    | 'settings.font.manrope'
    | 'settings.font.rubik'
    | 'settings.font.lora'
    | 'settings.font.jetbrains_mono'
  > = {
    system: 'settings.font.system',
    inter: 'settings.font.inter',
    manrope: 'settings.font.manrope',
    rubik: 'settings.font.rubik',
    lora: 'settings.font.lora',
    jetbrains_mono: 'settings.font.jetbrains_mono',
  };

  const paletteLabelKey: Record<
    PalettePreset,
    | 'settings.palette.liquid_lava'
    | 'settings.palette.deep_forest'
    | 'settings.palette.thorn_crown'
    | 'settings.palette.deep_ocean'
    | 'settings.palette.espresso'
    | 'settings.palette.fairy'
    | 'settings.palette.cove'
  > = {
    liquid_lava: 'settings.palette.liquid_lava',
    deep_forest: 'settings.palette.deep_forest',
    thorn_crown: 'settings.palette.thorn_crown',
    deep_ocean: 'settings.palette.deep_ocean',
    espresso: 'settings.palette.espresso',
    fairy: 'settings.palette.fairy',
    cove: 'settings.palette.cove',
  };

  const languageOptions = $derived<SelectOption[]>([
    { value: 'en', label: t('settings.language.en') },
    { value: 'ru', label: t('settings.language.ru') },
  ]);

  const cornerOptions = $derived<SelectOption[]>([
    { value: 'rounded', label: t('settings.corners.rounded') },
    { value: 'sharp', label: t('settings.corners.sharp') },
  ]);

  const fontOptions = $derived<SelectOption[]>(
    FONT_PRESETS.map((item) => ({
      value: item.id,
      label: t(fontLabelKey[item.id]),
      fontFamily: item.family,
    })),
  );

  const paletteOptions = $derived<SelectOption[]>([
    ...PALETTE_PRESETS.map((item) => ({
      value: item.id,
      label: t(paletteLabelKey[item.id]),
    })),
    { value: 'custom', label: t('settings.palette.custom') },
  ]);

  const activePaletteValue = $derived(
    customExpanded || appState.settings.palette.kind === 'custom'
      ? 'custom'
      : appState.settings.palette.kind === 'preset'
        ? appState.settings.palette.preset
        : 'liquid_lava',
  );

  const platformSummary = $derived.by(() => {
    const caps = appState.capabilities;
    if (caps.os_build !== null) {
      return t('settings.platformInfo', {
        os: caps.os_name,
        build: caps.os_build,
        version: appState.appVersion,
      });
    }
    return t('settings.platformInfoNoBuild', {
      os: caps.os_name,
      version: appState.appVersion,
    });
  });

  async function handleLanguageChange(value: string): Promise<void> {
    if (value === 'en' || value === 'ru') {
      await appState.updateSettings({ language: value as Language });
    }
  }

  async function handleFontChange(value: string): Promise<void> {
    await appState.updateSettings({ font: value as FontPreset });
  }

  async function handleCornerChange(value: string): Promise<void> {
    if (value === 'rounded' || value === 'sharp') {
      await appState.updateSettings({ corner_style: value as CornerStyle });
    }
  }

  async function handlePaletteChange(value: string): Promise<void> {
    customError = null;
    if (value === 'custom') {
      customExpanded = true;
      return;
    }
    customExpanded = false;
    await appState.updateSettings({
      palette: { kind: 'preset', preset: value as PalettePreset },
    });
  }

  async function applyCustomPalette(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    const res = await appState.updateSettings({
      palette: {
        kind: 'custom',
        background: customBg,
        accent: customAccent,
        text: customText,
      },
    });
    if (res.ok) {
      customError = null;
    } else if (res.error.code === 'invalid_color') {
      customError = t('settings.palette.invalidHex');
    } else {
      customError = res.error.message;
    }
  }
</script>

{#if open}
  <div
    class="fixed inset-0 z-35 flex items-start justify-end"
    style="padding-top: var(--titlebar-h); padding-bottom: var(--bar-h);"
    role="dialog"
    aria-modal="true"
    aria-label={t('settings.title')}
  >
    <!-- Backdrop click target -->
    <button
      type="button"
      class="absolute inset-0 cursor-default border-none"
      style="background: var(--scrim-library);"
      aria-label={t('settings.close')}
      onclick={onClose}
    ></button>

    <!-- Compact Dropdown Settings Panel -->
    <div
      class="relative z-10 m-3 flex w-full max-w-88 flex-col gap-4 rounded-[20px] p-5"
      style="background: var(--surface-sheet); border: 1px solid var(--border-glass-strong); box-shadow: var(--shadow-card);"
    >
      <div class="flex items-center justify-between gap-3">
        <h2 class="text-sm font-semibold tracking-tight" style="color: var(--text-primary);">
          {t('settings.title')}
        </h2>

        <button
          type="button"
          class="btn-pill flex h-7.5 w-7.5 shrink-0 cursor-pointer items-center justify-center rounded-full"
          aria-label={t('settings.close')}
          title={t('settings.close')}
          onclick={onClose}
        >
          <svg viewBox="0 0 12 12" class="h-3 w-3 stroke-current" stroke-width="1.5" fill="none">
            <line x1="2" y1="2" x2="10" y2="10" stroke-linecap="round" />
            <line x1="10" y1="2" x2="2" y2="10" stroke-linecap="round" />
          </svg>
        </button>
      </div>

      <div class="flex flex-col gap-3">
        <SelectField
          id="setting-language"
          label={t('settings.language')}
          value={appState.settings.language}
          options={languageOptions}
          onChange={(v) => void handleLanguageChange(v)}
        />

        <SelectField
          id="setting-font"
          label={t('settings.font')}
          value={appState.settings.font}
          options={fontOptions}
          onChange={(v) => void handleFontChange(v)}
        />

        <SelectField
          id="setting-corners"
          label={t('settings.corners')}
          value={appState.settings.corner_style}
          options={cornerOptions}
          onChange={(v) => void handleCornerChange(v)}
        />

        <SelectField
          id="setting-palette"
          label={t('settings.palette')}
          value={activePaletteValue}
          options={paletteOptions}
          onChange={(v) => void handlePaletteChange(v)}
        />
      </div>

      {#if activePaletteValue === 'custom'}
        <form
          class="flex flex-col gap-2.5 rounded-xl p-3"
          style="background: var(--surface-glass); border: 1px solid var(--border-glass);"
          onsubmit={(e) => void applyCustomPalette(e)}
        >
          <div class="grid grid-cols-3 gap-2">
            <label class="flex flex-col gap-1">
              <span class="text-[10.5px]" style="color: var(--text-muted);">
                {t('settings.palette.background')}
              </span>
              <div
                class="flex items-center gap-1 rounded-lg px-1.5 py-1"
                style="background: var(--surface-pill); border: 1px solid var(--border-glass);"
              >
                <input
                  type="color"
                  value={safePickerHex(customBg, appState.resolvedPalette.background)}
                  oninput={(e) => (customBg = e.currentTarget.value.toUpperCase())}
                  class="h-4 w-4 shrink-0 cursor-pointer border-none bg-transparent p-0"
                />
                <input
                  type="text"
                  bind:value={customBg}
                  class="min-w-0 flex-1 bg-transparent text-[10px] font-mono outline-none select-text"
                  style="color: var(--text-primary);"
                />
              </div>
            </label>

            <label class="flex flex-col gap-1">
              <span class="text-[10.5px]" style="color: var(--text-muted);">
                {t('settings.palette.accent')}
              </span>
              <div
                class="flex items-center gap-1 rounded-lg px-1.5 py-1"
                style="background: var(--surface-pill); border: 1px solid var(--border-glass);"
              >
                <input
                  type="color"
                  value={safePickerHex(customAccent, appState.resolvedPalette.accent)}
                  oninput={(e) => (customAccent = e.currentTarget.value.toUpperCase())}
                  class="h-4 w-4 shrink-0 cursor-pointer border-none bg-transparent p-0"
                />
                <input
                  type="text"
                  bind:value={customAccent}
                  class="min-w-0 flex-1 bg-transparent text-[10px] font-mono outline-none select-text"
                  style="color: var(--text-primary);"
                />
              </div>
            </label>

            <label class="flex flex-col gap-1">
              <span class="text-[10.5px]" style="color: var(--text-muted);">
                {t('settings.palette.font')}
              </span>
              <div
                class="flex items-center gap-1 rounded-lg px-1.5 py-1"
                style="background: var(--surface-pill); border: 1px solid var(--border-glass);"
              >
                <input
                  type="color"
                  value={safePickerHex(customText, appState.resolvedPalette.textPrimary)}
                  oninput={(e) => (customText = e.currentTarget.value.toUpperCase())}
                  class="h-4 w-4 shrink-0 cursor-pointer border-none bg-transparent p-0"
                />
                <input
                  type="text"
                  bind:value={customText}
                  class="min-w-0 flex-1 bg-transparent text-[10px] font-mono outline-none select-text"
                  style="color: var(--text-primary);"
                />
              </div>
            </label>
          </div>

          <button
            type="submit"
            class="btn-accent cursor-pointer rounded-lg py-1.5 text-xs font-medium"
          >
            {t('settings.palette.apply')}
          </button>

          {#if customError}
            <p class="text-xs font-medium text-rose-400">{customError}</p>
          {/if}
        </form>
      {/if}

      <div
        class="rounded-xl px-3 py-1.5 text-[11px]"
        style="background: var(--surface-pill); color: var(--text-muted);"
      >
        {platformSummary}
      </div>
    </div>
  </div>
{/if}
