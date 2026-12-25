<script lang="ts">
  import { isTauri } from '@tauri-apps/api/core';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import { t } from '$lib/i18n/index.svelte';

  let isMaximized = $state(false);

  $effect(() => {
    if (!isTauri()) {
      return;
    }

    const appWindow = getCurrentWindow();
    let active = true;
    let resizeTimer: ReturnType<typeof setTimeout> | null = null;

    const syncMaximized = async () => {
      try {
        const maximized = await appWindow.isMaximized();
        if (active) {
          isMaximized = maximized;
        }
      } catch {
        // Ignore transient window query errors during teardown.
      }
    };

    void syncMaximized();
    const unlistenPromise = appWindow.onResized(() => {
      if (resizeTimer !== null) clearTimeout(resizeTimer);
      resizeTimer = setTimeout(() => {
        resizeTimer = null;
        void syncMaximized();
      }, 90);
    });

    return () => {
      active = false;
      if (resizeTimer !== null) clearTimeout(resizeTimer);
      void unlistenPromise.then((unlisten) => unlisten());
    };
  });

  async function minimizeWindow(): Promise<void> {
    if (!isTauri()) return;
    await getCurrentWindow().minimize();
  }

  async function toggleMaximizeWindow(): Promise<void> {
    if (!isTauri()) return;
    const appWindow = getCurrentWindow();
    await appWindow.toggleMaximize();
    isMaximized = await appWindow.isMaximized();
  }

  async function closeWindow(): Promise<void> {
    if (!isTauri()) return;
    await getCurrentWindow().close();
  }
</script>

<header
  class="fixed inset-x-0 top-0 z-40 flex items-center justify-between select-none"
  style="height: var(--titlebar-h);"
>
  <div
    data-tauri-drag-region
    class="flex h-full flex-1 items-center gap-2.5 pl-3.5 pr-4"
    ondblclick={() => void toggleMaximizeWindow()}
    role="presentation"
  >
    <div
      data-tauri-drag-region
      class="flex h-4.5 w-4.5 shrink-0 items-center justify-center rounded-[5px]"
      style="background: linear-gradient(135deg, var(--accent), color-mix(in srgb, var(--accent) 55%, #8b5cf6));"
    >
      <svg viewBox="0 0 12 12" class="h-2.5 w-2.5 fill-white" aria-hidden="true">
        <path d="M3.2 2.2 9.6 6 3.2 9.8V2.2Z" />
      </svg>
    </div>

    <span
      data-tauri-drag-region
      class="text-[12px] font-medium tracking-tight"
      style="color: var(--text-primary);"
    >
      {t('app.name')}
    </span>

    <span
      data-tauri-drag-region
      class="rounded-full px-2 py-0.5 text-[10.5px] font-medium"
      style="background: var(--surface-pill); color: var(--text-secondary); border: 1px solid var(--border-glass);"
    >
      {t('app.stageBadge')}
    </span>
  </div>

  <div class="flex h-full shrink-0 items-stretch">
    <button
      type="button"
      class="titlebar-btn flex h-full w-11.5 items-center justify-center"
      aria-label={t('window.minimize')}
      title={t('window.minimize')}
      onclick={() => void minimizeWindow()}
    >
      <svg viewBox="0 0 10 10" class="h-2.5 w-2.5 stroke-current" stroke-width="1" fill="none">
        <line x1="0" y1="5" x2="10" y2="5" />
      </svg>
    </button>

    <button
      type="button"
      class="titlebar-btn flex h-full w-11.5 items-center justify-center"
      aria-label={isMaximized ? t('window.restore') : t('window.maximize')}
      title={isMaximized ? t('window.restore') : t('window.maximize')}
      onclick={() => void toggleMaximizeWindow()}
    >
      {#if isMaximized}
        <svg viewBox="0 0 10 10" class="h-2.5 w-2.5 stroke-current" stroke-width="1" fill="none">
          <rect x="0.5" y="2.5" width="7" height="7" />
          <path d="M2.5 2.5V0.5H9.5V7.5H7.5" />
        </svg>
      {:else}
        <svg viewBox="0 0 10 10" class="h-2.5 w-2.5 stroke-current" stroke-width="1" fill="none">
          <rect x="0.5" y="0.5" width="9" height="9" />
        </svg>
      {/if}
    </button>

    <button
      type="button"
      class="titlebar-btn titlebar-btn-close flex h-full w-11.5 items-center justify-center"
      aria-label={t('window.close')}
      title={t('window.close')}
      onclick={() => void closeWindow()}
    >
      <svg viewBox="0 0 10 10" class="h-2.5 w-2.5 stroke-current" stroke-width="1.1" fill="none">
        <line x1="0.8" y1="0.8" x2="9.2" y2="9.2" />
        <line x1="9.2" y1="0.8" x2="0.8" y2="9.2" />
      </svg>
    </button>
  </div>
</header>

<style>
  .titlebar-btn {
    color: var(--text-secondary);
    background-color: transparent;
    border: none;
    cursor: default;
    transition:
      background-color 180ms cubic-bezier(0.22, 1, 0.36, 1),
      color 180ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .titlebar-btn:hover {
    background-color: var(--surface-glass-hover);
    color: var(--text-primary);
  }

  .titlebar-btn-close:hover {
    background-color: var(--window-close-hover);
    color: #ffffff;
  }
</style>
