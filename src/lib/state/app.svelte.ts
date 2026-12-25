import { isTauri } from '@tauri-apps/api/core';
import {
  commands,
  events,
  type AppError,
  type AppSettingsPatch_Deserialize,
  type AppSettings_Serialize,
  type PlatformCapabilities_Serialize,
} from '$lib/bindings';
import { setLocale } from '$lib/i18n/index.svelte';
import { resolveFontFamily } from '$lib/theme/fonts';
import { resolvePalette, type ResolvedPalette } from '$lib/theme/palettes';

const FALLBACK_SETTINGS: AppSettings_Serialize = {
  language: 'en',
  palette: { kind: 'preset', preset: 'liquid_lava' },
  font: 'system',
  corner_style: 'rounded',
};

const FALLBACK_CAPABILITIES: PlatformCapabilities_Serialize = {
  os_name: 'browser-preview',
  os_build: null,
  supports_rounded_corners: true,
};

class AppStore {
  settings = $state<AppSettings_Serialize>({ ...FALLBACK_SETTINGS });
  capabilities = $state<PlatformCapabilities_Serialize>({ ...FALLBACK_CAPABILITIES });
  appVersion = $state<string>('0.1.0');
  initialized = $state<boolean>(false);
  lastError = $state<AppError | null>(null);

  readonly resolvedPalette = $derived<ResolvedPalette>(resolvePalette(this.settings.palette));
  readonly resolvedFontFamily = $derived<string>(resolveFontFamily(this.settings.font));

  private unlistenSettings: (() => void) | null = null;
  private isDestroyed = false;

  async init(): Promise<void> {
    this.isDestroyed = false;
    if (!isTauri()) {
      setLocale(this.settings.language);
      this.initialized = true;
      return;
    }

    const unlisten = await events.settingsChangedEvent.listen((event) => {
      this.applyBackendSnapshot(event.payload.settings);
    });
    if (this.isDestroyed) {
      unlisten();
      return;
    }
    this.unlistenSettings = unlisten;

    const bootstrap = await commands.getAppBootstrap();
    if (this.isDestroyed) {
      return;
    }
    if (bootstrap.status === 'ok') {
      this.capabilities = bootstrap.data.capabilities;
      this.appVersion = bootstrap.data.app_version;
      this.applyBackendSnapshot(bootstrap.data.settings);
      this.lastError = null;
    } else {
      this.lastError = bootstrap.error;
    }

    this.initialized = true;
  }

  destroy(): void {
    this.isDestroyed = true;
    this.unlistenSettings?.();
    this.unlistenSettings = null;
  }

  async updateSettings(
    patch: AppSettingsPatch_Deserialize,
  ): Promise<{ ok: true } | { ok: false; error: AppError }> {
    if (!isTauri()) {
      const next: AppSettings_Serialize = {
        language: patch.language ?? this.settings.language,
        palette: patch.palette ?? this.settings.palette,
        font: patch.font ?? this.settings.font,
        corner_style: patch.corner_style ?? this.settings.corner_style,
      };
      this.applyBackendSnapshot(next);
      return { ok: true };
    }

    const result = await commands.updateSettings(patch);
    if (result.status === 'ok') {
      this.applyBackendSnapshot(result.data.settings);
      this.lastError = null;
      return { ok: true };
    }

    this.lastError = result.error;
    return { ok: false, error: result.error };
  }

  async revealMainWindow(): Promise<void> {
    if (!isTauri()) {
      return;
    }
    await commands.showMainWindow();
  }

  private applyBackendSnapshot(settings: AppSettings_Serialize): void {
    this.settings = settings;
    setLocale(settings.language);
  }
}

export const appState = new AppStore();
