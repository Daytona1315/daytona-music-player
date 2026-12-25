<script lang="ts">
  import TitleBar from './components/chrome/TitleBar.svelte';
  import TwoTileShell from './components/shell/TwoTileShell.svelte';
  import { appState } from '$lib/state/app.svelte';

  $effect(() => {
    const root = document.documentElement;
    const palette = appState.resolvedPalette;

    root.dataset.theme = palette.polarity;
    root.dataset.corners = appState.settings.corner_style;
    root.lang = appState.settings.language;

    root.style.setProperty('--font-sans', appState.resolvedFontFamily);
    root.style.setProperty('--accent', palette.accent);
    root.style.setProperty('--accent-foreground', palette.accentForeground);
    root.style.setProperty('--palette-bg', palette.background);
    root.style.setProperty('--palette-surface', palette.surface);
    root.style.setProperty('--palette-pill', palette.pill);
    root.style.setProperty('--palette-text', palette.textPrimary);
    root.style.setProperty('--palette-text-secondary', palette.textSecondary);
    root.style.setProperty('--palette-text-muted', palette.textMuted);
  });

  $effect(() => {
    let active = true;

    void appState.init().then(() => {
      if (!active) return;
      requestAnimationFrame(() => {
        void appState.revealMainWindow();
      });
    });

    return () => {
      active = false;
      appState.destroy();
    };
  });
</script>

<div class="relative h-full w-full overflow-hidden">
  <TitleBar />
  <TwoTileShell />
</div>
